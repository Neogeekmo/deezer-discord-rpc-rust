use super::*;
use crate::player::Display;
use tokio::io::{DuplexStream, duplex};

fn example(title: &str) -> Activity {
    let value = json!({
        "kind":"song", "title":title, "artist":"Alice", "album":"Hiver",
        "track_id":"21", "artist_id":"5", "album_id":"3", "cover":"",
    });
    Activity::parse(&value.to_string(), Display::Deezer, 1000).unwrap()
}

fn ack(message: &Value) -> Value {
    json!({"cmd":"SET_ACTIVITY","nonce": message["nonce"], "evt":null})
}

async fn handshake(server: &mut DuplexStream) -> io::Result<()> {
    assert_eq!(server.read_u32_le().await?, 0);
    let len = server.read_u32_le().await?;
    assert!(len < 128);
    let mut bytes = vec![0; len as usize];
    server.read_exact(&mut bytes).await?;
    assert_eq!(
        serde_json::from_slice::<Value>(&bytes)?,
        json!({"v":1, "client_id":CLIENT_ID})
    );
    write_frame(server, 1, br#"{"cmd":"DISPATCH","evt":"READY"}"#).await
}

async fn command(server: &mut DuplexStream) -> io::Result<Value> {
    let (op, bytes) = read_frame(server).await?;
    assert_eq!(op, 1);
    let value: Value = serde_json::from_slice(&bytes)?;
    assert_eq!(value["cmd"], "SET_ACTIVITY");
    assert_eq!(value["args"]["pid"], std::process::id());
    Ok(value)
}

#[tokio::test]
async fn pause_during_send_withdraws_immediately_and_handles_partial_ping() -> io::Result<()> {
    let (stream, mut server) = duplex(1024);
    let (tx, mut rx) = watch::channel(Target::Share(Some(example("Ciel")), Instant::now()));
    let mut dirty = false;
    let mut connected = false;
    let client = session(stream, &mut rx, &mut dirty, || connected = true);
    let mock = async {
        handshake(&mut server).await?;
        let initial = command(&mut server).await?;
        assert_eq!(initial["args"]["activity"]["details"], "Ciel");
        // Interrupt an in-progress header with a privacy change.
        server.write_all(&[3, 0]).await?;
        tokio::task::yield_now().await;
        tx.send_replace(Target::Off);
        let clear = command(&mut server).await?;
        assert_eq!(clear["args"].get("activity"), Some(&Value::Null));
        server.write_all(&[0, 0, 2, 0, 0, 0, 123, 125]).await?;
        assert_eq!(read_frame(&mut server).await?, (4, b"{}".to_vec()));
        write_frame(&mut server, 1, &serde_json::to_vec(&ack(&initial))?).await?;
        write_frame(&mut server, 1, &serde_json::to_vec(&ack(&clear))?).await
    };
    let (session_result, mock_result) =
        timeout(Duration::from_secs(2), async { tokio::join!(client, mock) }).await?;
    mock_result?;
    session_result?;
    assert!(connected);
    assert!(!dirty);
    Ok(())
}

#[tokio::test]
async fn rejected_clear_is_retried_on_next_connection() -> io::Result<()> {
    let (_tx, mut rx) = watch::channel(Target::Off);
    let mut dirty = true;
    for reject in [true, false] {
        let (stream, mut server) = duplex(1024);
        let mock = async {
            handshake(&mut server).await?;
            let clear = command(&mut server).await?;
            assert_eq!(clear["args"]["activity"], Value::Null);
            let mut answer = ack(&clear);
            if reject {
                answer["evt"] = json!("ERROR");
            }
            write_frame(&mut server, 1, &serde_json::to_vec(&answer)?).await
        };
        let (result, mock_result) = timeout(Duration::from_secs(2), async {
            tokio::join!(session(stream, &mut rx, &mut dirty, || ()), mock)
        })
        .await?;
        mock_result?;
        assert_eq!(result.is_err(), reject);
        assert_eq!(dirty, reject);
    }
    Ok(())
}

#[tokio::test]
async fn invalid_greeting_never_triggers_a_publication() -> io::Result<()> {
    let (_tx, mut rx) = watch::channel(Target::Share(Some(example("Hiver")), Instant::now()));
    let (stream, mut server) = duplex(1024);
    let mut dirty = false;
    write_frame(&mut server, 1, br#"{"cmd":"DISPATCH","evt":"ERROR"}"#).await?;
    let result = session(stream, &mut rx, &mut dirty, || {
        panic!("invalid greeting accepted")
    })
    .await;
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::InvalidData);
    assert!(!dirty);
    assert_eq!(server.read_u32_le().await?, 0);
    let len = server.read_u32_le().await? as usize;
    let mut rest = Vec::new();
    server.read_to_end(&mut rest).await?;
    assert_eq!(rest.len(), len);
    Ok(())
}

#[tokio::test]
async fn rejects_oversized_unknown_or_truncated_frames() {
    for header in [
        [1u8, 0, 0, 0, 255, 255, 255, 255],
        [9, 0, 0, 0, 0, 0, 0, 0],
        [1, 0, 0, 0, 5, 0, 0, 0],
    ] {
        assert!(read_frame(&mut header.as_slice()).await.is_err());
    }
}

#[test]
fn withdrawal_has_priority_over_an_unacknowledged_publication() -> io::Result<()> {
    let now = Instant::now();
    let mut state = State::default();
    let mut dirty = true;
    let update = state.prepare(Some(&example("Hiver")), false, now).unwrap();
    let clear = state
        .prepare(None, dirty, now)
        .expect("withdrawal should not wait for the update");
    assert_eq!(clear["args"].get("activity"), Some(&Value::Null));
    state.acknowledge(&ack(&update), &mut dirty)?;
    assert!(dirty && state.published.is_none());
    assert!(state.prepare(None, dirty, now).is_none());
    state.acknowledge(&ack(&clear), &mut dirty)?;
    assert!(!dirty);
    Ok(())
}

#[test]
fn unrelated_event_cannot_confirm_withdrawal() -> io::Result<()> {
    let mut dirty = true;
    let mut state = State::default();
    let clear = state.prepare(None, dirty, Instant::now()).unwrap();
    let mut unrelated = ack(&clear);
    unrelated["evt"] = json!("READY");
    state.acknowledge(&unrelated, &mut dirty)?;
    assert!(dirty);
    state.acknowledge(&ack(&clear), &mut dirty)?;
    assert!(!dirty);
    Ok(())
}

#[test]
fn matching_ack_required_before_rate_limiting_and_deduplication() -> io::Result<()> {
    let now = Instant::now();
    let mut state = State::default();
    let first = example("Hiver");
    let next = example("Été");
    let mut dirty = true;
    let request = state.prepare(Some(&first), false, now).unwrap();
    state.acknowledge(&json!({"cmd":"SET_ACTIVITY", "nonce":"wrong"}), &mut dirty)?;
    assert!(state.published.is_none());
    assert!(state.prepare(Some(&next), dirty, now + INTERVAL).is_none());
    state.acknowledge(&ack(&request), &mut dirty)?;
    assert!(state.prepare(Some(&next), dirty, now).is_none());
    assert!(state.prepare(Some(&first), dirty, now + INTERVAL).is_none());
    assert!(state.prepare(Some(&next), dirty, now + INTERVAL).is_some());
    Ok(())
}

#[test]
fn stale_samples_are_not_republished_on_reconnect() {
    let now = Instant::now();
    let target = Target::Share(Some(example("Hiver")), now);
    assert!(target.current(now).is_some());
    assert!(target.current(now + MAX_AGE).is_none());
    assert!(Target::Off.current(now).is_none());
}
