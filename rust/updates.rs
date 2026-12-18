use crate::{Result, app::Action};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tao::event_loop::EventLoopProxy;

const API: &str = "https://api.github.com/repos/Neogeekmo/deezer-discord-rpc-rust/releases/latest";
const INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_SIZE: u64 = 64 * 1024 * 1024;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
    size: u64,
    digest: Option<String>,
}

struct Package {
    version: Version,
    tag: String,
    size: u64,
    sha256: [u8; 32],
}

fn filename(version: &Version) -> String {
    format!("Deezer-Discord-RPC-{version}-x64-Setup.exe")
}

fn candidate(raw: &[u8], current: &str) -> Result<Option<Package>> {
    let release: Release = serde_json::from_slice(raw)?;
    if release.draft || release.prerelease {
        return Ok(None);
    }
    let tag = release.tag_name;
    let version = Version::parse(tag.strip_prefix('v').unwrap_or(&tag))?;
    if !version.pre.is_empty() || !version.build.is_empty() || version <= Version::parse(current)? {
        return Ok(None);
    }
    let expected = filename(&version);
    let asset = release
        .assets
        .into_iter()
        .find(|a| a.state == "uploaded" && a.name == expected)
        .ok_or("missing installer")?;
    let hash = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("missing SHA-256")?;
    let mut sha256 = [0; 32];
    for (i, byte) in sha256.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hash[2 * i..2 * i + 2], 16)?;
    }
    if !(1..=MAX_SIZE).contains(&asset.size) {
        return Err("invalid size".into());
    }
    Ok(Some(Package {
        version,
        tag,
        size: asset.size,
        sha256,
    }))
}

fn check(current: &str) -> Result<Option<Package>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(12)))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    let mut response = agent
        .get(API)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "Deezer-Discord-RPC")
        .call()?;
    match response.status().as_u16() {
        404 => Ok(None), // no public stable release yet
        200 => {
            let bytes = response
                .body_mut()
                .with_config()
                .limit(512 * 1024)
                .read_to_vec()?;
            candidate(&bytes, current)
        }
        _ => Err("unexpected status".into()),
    }
}

// Keep the verified file open without write or delete sharing until CreateProcess.
pub struct Installer {
    path: PathBuf,
    _lock: File,
}

impl Installer {
    #[cfg(windows)]
    pub fn launch(self) -> Result<()> {
        std::process::Command::new(&self.path)
            .args([
                "/SP-",
                "/VERYSILENT",
                "/NORESTART",
                "/NOCLOSEAPPLICATIONS",
                "/NORESTARTAPPLICATIONS",
                "/UPDATE=1",
            ])
            .spawn()?;
        Ok(())
    }
}

impl Package {
    // Neither the release metadata nor a WebView can supply an executable URL.
    fn url(&self) -> String {
        format!(
            "{}/releases/download/{}/{}",
            env!("CARGO_PKG_REPOSITORY"),
            self.tag,
            filename(&self.version)
        )
    }

    fn verify(&self, bytes: &[u8]) -> Result<()> {
        if bytes.len() as u64 != self.size || Sha256::digest(bytes).as_slice() != self.sha256 {
            return Err("invalid installer".into());
        }
        Ok(())
    }

    fn open(&self, path: &Path) -> Result<Installer> {
        let mut options = File::options();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            use windows::Win32::Storage::FileSystem::{
                FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
            };
            options
                .share_mode(FILE_SHARE_READ.0)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0);
        }
        let mut file = options.open(path)?;
        let metadata = file.metadata()?;
        if !metadata.is_file() || metadata.len() != self.size {
            return Err("invalid cache entry".into());
        }
        let mut bytes = Vec::with_capacity(self.size as usize);
        (&mut file).take(self.size + 1).read_to_end(&mut bytes)?;
        self.verify(&bytes)?;
        Ok(Installer {
            path: path.to_owned(),
            _lock: file,
        })
    }

    fn stage(
        &self,
        path: &Path,
        mut source: impl Read,
        mut progress: impl FnMut(u8),
    ) -> Result<Installer> {
        let mut bytes = Vec::with_capacity(self.size as usize);
        let mut chunk = [0; 32 * 1024];
        let mut last = 0;
        loop {
            let count = source.read(&mut chunk)?;
            if count == 0 {
                break;
            }
            if (bytes.len() + count) as u64 > self.size {
                return Err("oversized installer".into());
            }
            bytes.extend_from_slice(&chunk[..count]);
            let percent = (bytes.len() as u64 * 100 / self.size) as u8;
            if percent != last {
                progress(percent);
                last = percent;
            }
        }
        self.verify(&bytes)?;
        let mut file = File::create_new(path)?;
        let written = file.write_all(&bytes);
        drop(file);
        drop(bytes);
        let result = written.map_err(Into::into).and_then(|_| self.open(path));
        if result.is_err() {
            let _ = fs::remove_file(path);
        }
        result
    }

    fn prepare(&self, path: &Path, progress: impl FnMut(u8)) -> Result<Installer> {
        // Reuse a previous download only after checking it against fresh release metadata.
        if let Ok(installer) = self.open(path) {
            return Ok(installer);
        }
        let _ = fs::remove_file(path);
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(true)
            .timeout_global(Some(Duration::from_secs(180)))
            .max_redirects(4)
            .build()
            .into();
        let mut response = agent
            .get(self.url())
            .header("User-Agent", "Deezer-Discord-RPC")
            .call()?;
        if response.status().as_u16() != 200 {
            return Err("unexpected download status".into());
        }
        self.stage(path, response.body_mut().as_reader(), progress)
    }
}

pub enum UpdateEvent {
    Downloading(Version),
    Progress(u8),
    Finished(std::result::Result<Option<Installer>, ()>),
}

fn prepare(path: &Path, events: &EventLoopProxy<Action>) -> Result<Option<Installer>> {
    let Some(package) = check(env!("CARGO_PKG_VERSION"))? else {
        let _ = fs::remove_file(path);
        return Ok(None);
    };
    let send = |event| {
        let _ = events.send_event(Action::Update(event));
    };
    send(UpdateEvent::Downloading(package.version.clone()));
    package
        .prepare(path, |n| send(UpdateEvent::Progress(n)))
        .map(Some)
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Checking,
    Downloading(u8),
    Ready(Installer),
    Current,
    CheckFailed,
    UpdateFailed,
}

#[derive(Default)]
pub struct Updates {
    next: Option<Instant>,
    state: State,
    pub available: Option<Version>,
}

impl Updates {
    pub fn deadline(&self, auto: bool) -> Option<Instant> {
        if auto { self.next } else { None }
    }

    pub fn start(&mut self, events: EventLoopProxy<Action>, path: PathBuf) {
        if matches!(self.state, State::Checking | State::Downloading(_)) {
            return;
        }
        self.next = None;
        self.state = State::Checking;
        if std::thread::Builder::new()
            .name("release-check".into())
            .spawn(move || {
                let result = prepare(&path, &events).map_err(|_| ());
                let _ = events.send_event(Action::Update(UpdateEvent::Finished(result)));
            })
            .is_err()
        {
            self.receive(UpdateEvent::Finished(Err(())));
        }
    }

    pub fn receive(&mut self, event: UpdateEvent) {
        match event {
            UpdateEvent::Downloading(version) => {
                self.available = Some(version);
                self.state = State::Downloading(0);
            }
            UpdateEvent::Progress(n) => self.state = State::Downloading(n),
            UpdateEvent::Finished(result) => {
                self.next = Some(Instant::now() + INTERVAL);
                self.state = match result {
                    Ok(Some(installer)) => State::Ready(installer),
                    Ok(None) => {
                        self.available = None;
                        State::Current
                    }
                    Err(()) if matches!(self.state, State::Downloading(_)) => State::UpdateFailed,
                    Err(()) => State::CheckFailed,
                };
            }
        }
    }

    pub fn data(&self) -> serde_json::Value {
        let status = match self.state {
            State::Idle => "",
            State::Checking => "checking",
            State::Downloading(_) => "downloading",
            State::Ready(_) => "ready",
            State::Current => "current",
            State::CheckFailed => "checkFailed",
            State::UpdateFailed => "updateFailed",
        };
        let progress = if let State::Downloading(n) = self.state {
            Some(n)
        } else {
            None
        };
        serde_json::json!({"status":status,"version":self.available.as_ref().map(Version::to_string),"progress":progress})
    }

    pub fn take_ready(&mut self) -> Option<Installer> {
        if matches!(self.state, State::Ready(_))
            && let State::Ready(installer) = std::mem::take(&mut self.state)
        {
            return Some(installer);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    #[ignore = "Checks the public release endpoint without downloading any asset"]
    fn public_release() -> Result<()> {
        check(env!("CARGO_PKG_VERSION"))?;
        Ok(())
    }

    #[test]
    #[ignore = "Downloads and verifies the latest public installer without executing it"]
    fn public_installer() -> Result<()> {
        let package = check("0.0.0")?.ok_or("no stable release")?;
        let path = test_path()?;
        drop(package.prepare(&path, |_| {})?);
        fs::remove_file(path)?;
        eprintln!("Verified v{} ({} bytes)", package.version, package.size);
        Ok(())
    }

    #[test]
    fn disabled_schedule_and_transient_errors() {
        let mut updates = Updates {
            next: Some(Instant::now() + INTERVAL),
            ..Default::default()
        };
        assert!(updates.deadline(false).is_none());
        assert!(updates.deadline(true).unwrap() > Instant::now());
        updates.receive(UpdateEvent::Downloading(Version::new(0, 10, 0)));
        assert_eq!(updates.data()["status"], "downloading");
        updates.receive(UpdateEvent::Progress(75));
        assert_eq!(updates.data()["progress"], 75);
        assert!(updates.take_ready().is_none());
        updates.receive(UpdateEvent::Finished(Err(())));
        assert_eq!(updates.data()["status"], "updateFailed");
        assert!(updates.take_ready().is_none());
        updates.state = State::Checking;
        updates.receive(UpdateEvent::Finished(Err(())));
        assert_eq!(updates.data()["status"], "checkFailed");
        assert_eq!(updates.data()["version"], "0.10.0");
        updates.receive(UpdateEvent::Finished(Ok(None)));
        assert!(updates.available.is_none());
    }

    fn release() -> serde_json::Value {
        json!({"tag_name":"v0.10.0","draft":false,"prerelease":false,
            "assets":[{"name":"Deezer-Discord-RPC-0.10.0-x64-Setup.exe","state":"uploaded",
            "size": 3,"digest":"sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            "browser_download_url":"https://invalid.example/"}]})
    }

    #[test]
    fn unprefixed_release_uses_the_original_tag_for_downloads() {
        let mut release = release();
        release["tag_name"] = json!("0.10.0");
        let package = candidate(release.to_string().as_bytes(), "0.9.9")
            .unwrap()
            .unwrap();
        assert_eq!(package.version.to_string(), "0.10.0");
        assert_eq!(
            package.url(),
            "https://github.com/Neogeekmo/deezer-discord-rpc-rust/releases/download/0.10.0/Deezer-Discord-RPC-0.10.0-x64-Setup.exe"
        );
    }

    #[test]
    fn stable_tags_and_matching_windows_asset_only() {
        let mut release = release();
        let parse = |r: &serde_json::Value, v| candidate(r.to_string().as_bytes(), v);
        let package = parse(&release, "0.9.9").unwrap().unwrap();
        assert_eq!(package.version.to_string(), "0.10.0");
        assert_eq!(
            package.url(),
            "https://github.com/Neogeekmo/deezer-discord-rpc-rust/releases/download/v0.10.0/Deezer-Discord-RPC-0.10.0-x64-Setup.exe"
        );
        for v in ["0.10.0", "1.0.0"] {
            assert!(parse(&release, v).unwrap().is_none());
        }
        for key in ["draft", "prerelease"] {
            release[key] = json!(true);
            assert!(parse(&release, "0.1.0").unwrap().is_none());
            release[key] = json!(false);
        }
        for (field, invalid) in [
            ("digest", json!(null)),
            ("digest", json!("sha256:abc")),
            ("digest", json!(format!("sha256:{}", "x".repeat(64)))),
            ("size", json!(0)),
            ("size", json!(MAX_SIZE + 1)),
            ("state", json!("open")),
            ("name", json!("other.exe")),
        ] {
            let mut bad = release.clone();
            bad["assets"][0][field] = invalid;
            assert!(parse(&bad, "0.1.0").is_err());
        }
        let mut missing = release.clone();
        missing["assets"] = json!([]);
        assert!(parse(&missing, "0.1.0").is_err());
        for tag in ["v2.0.0-rc.1", "v2.0.0+build", "2.0.0-rc.1", "2.0.0+build"] {
            release["tag_name"] = json!(tag);
            assert!(parse(&release, "0.1.0").unwrap().is_none());
        }
        for tag in ["v1.0.0/../../external", "1.0.0/../../external", "vv0.10.0"] {
            release["tag_name"] = json!(tag);
            assert!(parse(&release, "0.1.0").is_err());
        }
    }

    fn test_path() -> Result<PathBuf> {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        Ok(std::env::temp_dir().join(format!("deezer-update-{stamp}.test")))
    }

    #[test]
    fn only_a_verified_installer_can_be_launched_once() -> Result<()> {
        let package = candidate(release().to_string().as_bytes(), "0.3.0")?.unwrap();
        let path = test_path()?;
        for data in [b"ab".as_slice(), b"abd", b"abcd"] {
            assert!(package.stage(&path, data, |_| {}).is_err());
            assert!(!path.exists());
        }
        let mut progress = Vec::new();
        let installer = package.stage(&path, b"abc".as_slice(), |n| progress.push(n))?;
        assert_eq!(progress, [100]);
        let mut updates = Updates::default();
        updates.receive(UpdateEvent::Downloading(package.version.clone()));
        updates.receive(UpdateEvent::Finished(Ok(Some(installer))));
        assert_eq!(updates.data()["status"], "ready");
        let ready = updates.take_ready().unwrap();
        assert_eq!(ready.path, path);
        assert!(updates.take_ready().is_none());
        #[cfg(windows)]
        assert!(File::options().write(true).open(&path).is_err());
        drop(ready);
        drop(package.prepare(&path, |_| panic!("cached file was downloaded again"))?);
        fs::write(&path, b"xyz")?;
        assert!(package.open(&path).is_err());
        fs::remove_file(path)?;
        Ok(())
    }
}
