use std::{
    io,
    sync::Arc,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    sync::{Notify, watch},
    time::{sleep, timeout},
};

use crate::player::Activity;

#[cfg(test)]
mod tests;
#[cfg(windows)]
mod windows_peer;

const CLIENT_ID: &str = "1258131430928547880";
const MAX_FRAME: usize = 64 * 1024;
const DEADLINE: Duration = Duration::from_secs(3);
const MAX_AGE: Duration = Duration::from_secs(6);
const INTERVAL: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Off,
    Connecting,
    Connected,
    Retrying,
}

#[derive(Clone)]
enum Target {
    Off,
    Share(Option<Activity>, Instant),
}

impl Target {
    fn current(&self, now: Instant) -> Option<&Activity> {
        match self {
            Self::Share(activity, at) if now.duration_since(*at) < MAX_AGE => activity.as_ref(),
            _ => None,
        }
    }
}

pub struct Client {
    tx: watch::Sender<Target>,
    retry: Arc<Notify>,
    worker: JoinHandle<()>,
}

impl Client {
    pub fn spawn(report: impl Fn(Status) + Send + 'static) -> io::Result<Self> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let (tx, mut rx) = watch::channel(Target::Off);
        let retry = Arc::new(Notify::new());
        let wake = retry.clone();
        let worker = thread::Builder::new()
            .name("discord-ipc".into())
            .spawn(move || runtime.block_on(supervise(&mut rx, &wake, report)))?;
        Ok(Self { tx, retry, worker })
    }

    pub fn update(&self, enabled: bool, activity: Option<Activity>) {
        self.tx.send_replace(if enabled {
            Target::Share(activity, Instant::now())
        } else {
            Target::Off
        });
    }

    pub fn retry(&self) {
        self.retry.notify_one();
    }

    pub fn shutdown(self) {
        self.update(false, None);
        drop(self.tx);
        let start = Instant::now();
        while !self.worker.is_finished() && start.elapsed() < Duration::from_millis(900) {
            thread::sleep(Duration::from_millis(10));
        }
        if self.worker.is_finished() {
            let _ = self.worker.join();
        }
    }
}

#[cfg(windows)]
async fn connect() -> io::Result<tokio::net::windows::named_pipe::NamedPipeClient> {
    use tokio::net::windows::named_pipe::ClientOptions;
    use windows::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION;
    for index in 0..10 {
        if let Ok(pipe) = ClientOptions::new()
            .security_qos_flags(SECURITY_IDENTIFICATION.0)
            .open(format!(r"\\.\pipe\discord-ipc-{index}"))
            && windows_peer::accepted(&pipe)
        {
            return Ok(pipe);
        }
    }
    Err(io::ErrorKind::NotConnected.into())
}

#[cfg(unix)]
async fn connect() -> io::Result<tokio::net::UnixStream> {
    use std::{env, os::unix::fs::MetadataExt, path::PathBuf};
    use tokio::net::UnixStream;
    let home = env::home_dir().ok_or(io::ErrorKind::NotFound)?;
    let owner = home.metadata()?.uid();
    let mut roots: Vec<PathBuf> = env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .into_iter()
        .collect();
    roots.push(env::temp_dir());
    roots.push(PathBuf::from("/tmp"));
    for root in roots.into_iter().filter(|dir| dir.is_absolute()) {
        for sub in [
            "",
            "snap.discord",
            "app/com.discordapp.Discord",
            "app/dev.vencord.Vesktop",
        ] {
            for index in 0..10 {
                let path = root.join(sub).join(format!("discord-ipc-{index}"));
                if let Ok(socket) = UnixStream::connect(path).await
                    && socket.peer_cred()?.uid() == owner
                {
                    return Ok(socket);
                }
            }
        }
    }
    Err(io::ErrorKind::NotConnected.into())
}

// A failed clear survives a disconnect. Only a matching acknowledgment can
// confirm that this process no longer has a presence to remove.
async fn supervise(rx: &mut watch::Receiver<Target>, retry: &Notify, report: impl Fn(Status)) {
    let mut dirty = false;
    let mut delay = 1;
    loop {
        if rx.has_changed().is_err() {
            break;
        }
        if matches!(*rx.borrow_and_update(), Target::Off) && !dirty {
            report(Status::Off);
            if rx.changed().await.is_err() {
                break;
            }
            continue;
        }
        report(Status::Connecting);
        let result = match timeout(DEADLINE, connect()).await {
            Ok(Ok(stream)) => {
                session(stream, rx, &mut dirty, || {
                    delay = 1;
                    report(Status::Connected);
                })
                .await
            }
            _ => Err(io::ErrorKind::NotConnected.into()),
        };
        if result.is_err() {
            report(Status::Retrying);
            // A new sample must not reset the reconnect delay.
            let wait = sleep(Duration::from_secs(delay));
            tokio::pin!(wait);
            loop {
                tokio::select! {
                    _ = &mut wait => break,
                    _ = retry.notified() => break,
                    changed = rx.changed() => {
                        if changed.is_err() || matches!(*rx.borrow(), Target::Off) { break; }
                    }
                }
            }
            delay = (delay * 2).min(30);
        }
    }
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

async fn read_frame(reader: &mut (impl AsyncRead + Unpin)) -> io::Result<(u32, Vec<u8>)> {
    let code = reader.read_u32_le().await?;
    let len = reader.read_u32_le().await? as usize;
    if len > MAX_FRAME || !matches!(code, 1..=4) {
        return Err(invalid());
    }
    let mut data = vec![0; len];
    reader.read_exact(&mut data).await?;
    Ok((code, data))
}

async fn write_frame(
    writer: &mut (impl AsyncWrite + Unpin),
    code: u32,
    data: &[u8],
) -> io::Result<()> {
    if data.len() > MAX_FRAME {
        return Err(invalid());
    }
    let mut bytes = Vec::with_capacity(data.len() + 8);
    bytes.extend_from_slice(&code.to_le_bytes());
    bytes.extend_from_slice(&(data.len() as u32).to_le_bytes());
    bytes.extend_from_slice(data);
    timeout(DEADLINE, writer.write_all(&bytes)).await?
}

fn request(nonce: &str, activity: Option<&Activity>) -> Value {
    json!({
        "cmd": "SET_ACTIVITY",
        "args": { "pid": std::process::id(), "activity": activity.map(Activity::payload) },
        "nonce": nonce,
    })
}

#[derive(Default)]
struct State {
    published: Option<Activity>,
    pending: Option<(String, Option<Activity>)>,
    next_update: Option<Instant>,
    sequence: u64,
}

impl State {
    fn prepare(&mut self, goal: Option<&Activity>, dirty: bool, now: Instant) -> Option<Value> {
        // A withdrawal supersedes an unacknowledged publication on the same
        // ordered stream. Its own nonce is now the only one that can clear dirty.
        if let Some((_, in_flight)) = &self.pending
            && (goal.is_some() || in_flight.is_none())
        {
            return None;
        }
        match goal {
            None if !dirty => return None,
            Some(activity)
                if self
                    .published
                    .as_ref()
                    .is_some_and(|a| a.equivalent(activity)) =>
            {
                return None;
            }
            Some(_) if self.next_update.is_some_and(|next| now < next) => return None,
            Some(_) => self.next_update = Some(now + INTERVAL),
            None => (),
        }
        self.sequence += 1;
        let nonce = self.sequence.to_string();
        let message = request(&nonce, goal);
        self.pending = Some((nonce, goal.cloned()));
        Some(message)
    }

    fn acknowledge(&mut self, message: &Value, dirty: &mut bool) -> io::Result<()> {
        if message["evt"] == "ERROR" {
            return Err(invalid());
        }
        if let Some((nonce, _)) = &self.pending
            && message["nonce"] == *nonce
            && message["cmd"] == "SET_ACTIVITY"
            && message["evt"].is_null()
        {
            self.published = self.pending.take().and_then(|(_, activity)| activity);
            *dirty = self.published.is_some();
        }
        Ok(())
    }
}

async fn session(
    stream: impl AsyncRead + AsyncWrite + Unpin,
    rx: &mut watch::Receiver<Target>,
    dirty: &mut bool,
    connected: impl FnOnce(),
) -> io::Result<()> {
    let (mut reader, mut writer) = tokio::io::split(stream);
    let handshake = json!({"v":1, "client_id": CLIENT_ID});
    write_frame(&mut writer, 0, &serde_json::to_vec(&handshake)?).await?;
    let mut ready = Some(connected);
    let mut state = State::default();
    let mut deadline = Instant::now() + DEADLINE;
    loop {
        // Keep a partially read frame alive across changes to the desired activity.
        let frame = read_frame(&mut reader);
        tokio::pin!(frame);
        let (code, data) = loop {
            let now = Instant::now();
            let closed = rx.has_changed().is_err();
            let target = if closed {
                Target::Off
            } else {
                rx.borrow_and_update().clone()
            };
            if matches!(target, Target::Off) && !*dirty {
                return Ok(());
            }
            if (ready.is_some() || state.pending.is_some()) && now >= deadline {
                return Err(io::ErrorKind::TimedOut.into());
            }
            if ready.is_none()
                && let Some(message) = state.prepare(target.current(now), *dirty, now)
            {
                *dirty = true;
                write_frame(&mut writer, 1, &serde_json::to_vec(&message)?).await?;
                deadline = Instant::now() + DEADLINE;
            }
            // With a healthy idle connection, only a new sample or a frame can
            // change our state. Wake on the nearest real deadline otherwise.
            let mut wake = (ready.is_some() || state.pending.is_some()).then_some(deadline);
            if let Target::Share(Some(_), at) = &target {
                for due in [Some(*at + MAX_AGE), state.next_update]
                    .into_iter()
                    .flatten()
                    .filter(|due| *due > now)
                {
                    wake = Some(wake.map_or(due, |current| current.min(due)));
                }
            }
            tokio::select! {
                packet = &mut frame => break packet?,
                _ = rx.changed(), if !closed => (),
                _ = tokio::time::sleep_until(wake.unwrap_or(now).into()), if wake.is_some() => (),
            }
        };
        match code {
            1 => {
                let msg: Value = serde_json::from_slice(&data)?;
                if let Some(on_ready) = ready.take() {
                    if msg["evt"] != "READY" || msg["cmd"] != "DISPATCH" {
                        return Err(invalid());
                    }
                    on_ready();
                } else {
                    state.acknowledge(&msg, dirty)?;
                }
            }
            3 => write_frame(&mut writer, 4, &data).await?,
            4 => (),
            _ => return Err(io::ErrorKind::ConnectionAborted.into()),
        }
    }
}
