use super::*;
#[test]
fn only_settings_can_change_windows_or_privacy() {
    let raw = r#"{"action":"startup","value":true}"#;
    assert!(Message::decode(Kind::Settings, raw).is_some());
    assert!(Message::decode(Kind::Mini, raw).is_none());
    assert!(Message::decode(Kind::Lyrics, r#"{"action":"clear"}"#).is_none());
    assert!(Message::decode(Kind::Settings, r#"{"action":"control","value":"quit"}"#).is_none());
    assert!(Message::decode(Kind::Settings, &" ".repeat(8193)).is_none());
    for id in ["check", "install"] {
        let message = json!({"action":"control","value":id}).to_string();
        assert!(Message::decode(Kind::Settings, &message).is_some());
        assert!(Message::decode(Kind::Mini, &message).is_none());
        assert!(Message::decode(Kind::Lyrics, &message).is_none());
    }
    let url = r#"{"action":"control","value":"https://example.com/installer.exe"}"#;
    assert!(Message::decode(Kind::Settings, url).is_none());
}

#[cfg(windows)]
#[test]
#[ignore = "Opens three hidden local WebView2 windows using a temporary profile"]
fn local_panels() -> Result<()> {
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
    use tao::{
        event::Event,
        event_loop::{ControlFlow, EventLoopBuilder},
        platform::{run_return::EventLoopExtRunReturn, windows::EventLoopBuilderExtWindows},
    };
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let dir = std::env::temp_dir().join(format!("deezer-panels-{stamp}"));
    let mut events = EventLoopBuilder::<Action>::with_user_event()
        .with_any_thread(true)
        .build();
    let proxy = events.create_proxy();
    let mut panels = Panels::new(dir.clone());
    for kind in [Kind::Settings, Kind::Mini, Kind::Lyrics] {
        panels.show(kind, &events, proxy.clone())?;
    }
    let mut done = 0;
    let config = Settings::default();
    let track = Track::example();
    let end = Instant::now() + Duration::from_secs(18);
    events.run_return(|event, _, flow| {
        *flow = ControlFlow::WaitUntil(end);
        match event {
            Event::UserEvent(Action::Panel(id, Message::Ready)) => {
                let panel = panels.find(id).unwrap();
                panel.ready = true;
                let kind = panel.kind;
                let (bit, js) = match kind {
                    Kind::Settings => {
                        panels.settings(&config, "presence");
                        panels.preview(&config, None, 1_000_000);
                        let journal = json!({"total":1,"rows":[{"at":10000,"reason":"tracker","host":"test.invalid"}]});
                        panels.get(kind).unwrap().send("journal", &journal);
                        (1, SETTINGS)
                    }
                    Kind::Mini => {
                        panel.send("now", &track.local());
                        (2, MINI)
                    }
                    Kind::Lyrics => {
                        panel.send("now", &track.local());
                        (4, LYRICS)
                    }
                };
                let send = proxy.clone();
                let view = &panels.get(kind).unwrap().view;
                view.evaluate_script_with_callback(js, move |s| {
                    let _ = send.send_event(Action::Sample(bit, s));
                }).unwrap();
            }
            Event::UserEvent(Action::Panel(_, Message::Save(e))) => {
                let mut cfg = Settings::default();
                e.apply(&mut cfg);
                let activity = track.activity(cfg.display, &cfg.presence, 1_000_000);
                if activity.payload()["details"] == "Lou Rivage"
                    && cfg.language == "ar"
                    && !cfg.auto_update
                    && !cfg.share
                {
                    done |= 8;
                }
            }
            Event::UserEvent(Action::Panel(_, Message::Control(s))) if s == "show" => done |= 16,
            Event::UserEvent(Action::Panel(_, Message::Control(s))) if s == "install" => done |= 32,
            Event::UserEvent(Action::Sample(bit, result)) => {
                eprintln!("Panel {bit}: {result}");
                if result == "true" { done |= bit; }
            }
            _ => ()
        }
        if done == 63 || Instant::now() >= end { *flow = ControlFlow::Exit; }
    });
    drop(panels);
    for _ in 0..20 {
        if std::fs::remove_dir_all(&dir).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(
        done, 63,
        "Settings + mini + lyrics + validated save + file picker + update request"
    );
    Ok(())
}

#[cfg(windows)]
const SETTINGS: &str = r#"(() => {
    if ($("language").options.length !== 28 || !edit().auto_update) return false;
    if (!$("share").checked || $("display").value !== "title_artist" ||
        $("activity").textContent !== "Nuit claire - Lou Rivage") return false;
    window.receive("updates",{status:"checking"});
    if (!$("check").disabled || !$("install").hidden) return false;
    window.receive("updates",{status:"downloading",version:"0.10.0",progress:63});
    if ($("updateProgress").hidden || $("updateProgress").value !== 63 || !$("install").hidden) return false;
    window.receive("updates",{status:"updateFailed",version:"0.10.0"});
    if (!$("install").hidden || $("check").hidden || $("check").disabled || !$("updateProgress").hidden) return false;
    window.receive("updates",{status:"ready",version:"0.10.0"});
    if ($("install").hidden || $("install").disabled || !$("check").hidden ||
        !$("updateState").textContent.includes("0.10.0")) return false;
    $("auto_update").click();
    if (!$("install").disabled) return false;
    $("cancel").click();
    if ($("install").disabled) return false;
    $("install").click();
    window.receive("updates",{status:"current"});
    if (!$("install").hidden || $("check").disabled || $("check").hidden) return false;
    $("language").value="ar";
    $("auto_update").checked=false;
    $("share").checked=false;
    tab("privacy");
    $("details").value="{artiste}";
    post("save",edit());
    return $("line1").textContent==="Nuit claire" && $("line3").textContent==="Les heures bleues" &&
        $("rows").textContent.includes("test.invalid");
})()"#;

#[cfg(windows)]
const MINI: &str = r##"$("miniTitle").textContent==="Nuit claire" &&
    $("position").value>0.38 && $("playIcon").getAttribute("href")==="#pause""##;

#[cfg(windows)]
const LYRICS: &str = r#"(() => {
    if ($("remote").checked) return false;
    loadLyrics("[offset:+500]\n[00:00][00:12.3]Un\n[01:27.45]<b>Deux</b>\n[01:30.00]Trois","LRC");
    if ($("line").textContent!=="<b>Deux</b>" || $("line").children.length || lines.length !== 4) return false;
    adjust(4000);
    if ($("line").textContent !== "Un") return false;
    const music = song;
    now(null);
    if (lines.length || $("line").textContent) return false;
    now(music);
    const list = new DataTransfer();
    list.items.add(new File(["[00:00.00]Début\n[01:20.00]Suite"],"test.lrc"));
    $("file").files = list.files;
    $("file").onchange().then(async () => {
        if ($("line").textContent !== "Suite") return;
        resetLines();
        window.fetch = async (url,opt) => {
            if (!url.startsWith("https://lrclib.net/api/get?") || opt.credentials !== "omit") throw Error();
            return new Response(JSON.stringify({syncedLyrics:"[00:00.00]Exemple"}));
        };
        $("remote").checked = true;
        await lookup();
        if ($("line").textContent === "Exemple") post("control","show");
    });
    return true;
})()"#;
