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

#[test]
fn floating_window_actions_are_scoped_to_their_panels() {
    for msg in [
        r#"{"action":"drag"}"#,
        r#"{"action":"minimize"}"#,
        r#"{"action":"close"}"#,
    ] {
        assert!(Message::decode(Kind::Mini, msg).is_some());
        assert!(Message::decode(Kind::Settings, msg).is_none());
        assert!(Message::decode(Kind::Lyrics, msg).is_some());
    }
    let resize = r#"{"action":"resize","value":{"width":412,"height":330}}"#;
    let seek = r#"{"action":"seek","value":{"id":"42","seconds":18}}"#;
    for kind in [Kind::Lyrics, Kind::Mini, Kind::Settings] {
        assert_eq!(
            Message::decode(kind, resize).is_some(),
            kind == Kind::Lyrics
        );
        assert_eq!(Message::decode(kind, seek).is_some(), kind == Kind::Mini);
    }
    for msg in [
        r#"{"action":"seek","value":{"id":"42","seconds":-1}}"#,
        r#"{"action":"seek","value":{"id":"42","seconds":"0;foo()"}}"#,
        r#"{"action":"control","value":"quit"}"#,
    ] {
        assert!(Message::decode(Kind::Mini, msg).is_none());
    }
}

#[test]
fn only_lyrics_can_request_a_lookup_or_save_its_options() {
    for msg in [
        r#"{"action":"lyrics","value":{"id":"42","version":1,"start":true}}"#,
        r#"{"action":"lyrics_options","value":{"karaoke":false,"lrclib":false}}"#,
    ] {
        assert!(Message::decode(Kind::Lyrics, msg).is_some());
        assert!(Message::decode(Kind::Mini, msg).is_none());
        assert!(Message::decode(Kind::Settings, msg).is_none());
    }
    let bad = r#"{"action":"lyrics_options","value":{"karaoke":true,"lrclib":true,"share":true}}"#;
    assert!(Message::decode(Kind::Lyrics, bad).is_none());
}

#[cfg(windows)]
#[test]
#[ignore = "Opens three hidden local WebView2 windows using a temporary profile"]
fn local_panels() -> Result<()> {
    check_panels(include_str!("lyrics.test.js"))
}

#[cfg(windows)]
#[test]
#[ignore = "Queries LRCLIB from a temporary WebView2 with the public README track"]
fn online_lyrics() -> Result<()> {
    check_panels(
        r#"(() => {
        now({id:"1378715952",song:true,title:"To the Hellfire",artist:"Lorna Shore",
             album:"",duration:369,position:64000,playing:false});
        receiveLyrics({id:song.id,version:generation,result:{}}).then(() => {
            window.lyricsTestResult = source === "LRCLIB" && lines.length > 1 || statusKey;
            post("control","show");
        });
        return true;
    })()"#,
    )
}

#[cfg(windows)]
fn check_panels(lyrics: &str) -> Result<()> {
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
                        (2, include_str!("mini.test.js"))
                    }
                    Kind::Lyrics => {
                        panel.send("now", &track.local());
                        (4, lyrics)
                    }
                };
                let send = proxy.clone();
                let view = &panels.get(kind).unwrap().view;
                let js = js.replace("__DEEZER__",include_str!("../deezer-lyrics.js"))
                    .replace("__PLAYER__",crate::player::SCRIPT)
                    .replace("__TRACK__","42").replace("__VERSION__","7");
                view.evaluate_script_with_callback(&js, move |s| {
                    let _ = send.send_event(Action::Sample(bit, s));
                }).unwrap();
            }
            Event::UserEvent(Action::Panel(_, Message::Save(e))) => {
                let mut cfg = Settings::default();
                e.apply(&mut cfg);
                let activity = track.activity(cfg.display, &cfg.presence, 1_000_000);
                if activity.payload()["details"] == "Lou Rivage"
                    && cfg.language == "ar"
                    && cfg.theme == Theme::Deezer
                    && !cfg.auto_update
                    && !cfg.share
                {
                    done |= 8;
                }
            }
            Event::UserEvent(Action::Panel(id, Message::Control(s))) if s == "show" => {
                let send = proxy.clone();
                panels.find(id).unwrap().view.evaluate_script_with_callback(
                    "window.lyricsTestResult", move |result| {
                        let _ = send.send_event(Action::Sample(16, result));
                    }
                ).unwrap();
            }
            Event::UserEvent(Action::Panel(_, Message::Control(s))) if s == "install" => done |= 32,
            Event::UserEvent(Action::Panel(_, Message::Seek { id, seconds })) => {
                assert_eq!((id.as_str(), seconds), ("1", 132));
                done |= 64;
            }
            Event::UserEvent(Action::Sample(bit, result)) => {
                eprintln!("Panel {bit}: {result}");
                if result == "true" { done |= bit; }
            }
            _ => ()
        }
        if done == 127 || Instant::now() >= end { *flow = ControlFlow::Exit; }
    });
    drop(panels);
    for _ in 0..20 {
        if std::fs::remove_dir_all(&dir).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(
        done, 127,
        "Settings + mini + lyrics + validated save + lyrics checks + update request + seek"
    );
    Ok(())
}

#[cfg(windows)]
const SETTINGS: &str = r#"(() => {
    const appearance = () => [getComputedStyle(document.body).background,
        getComputedStyle($("settings")).getPropertyValue("--accent")].join();
    if (edit().theme !== "glass" || document.documentElement.dataset.theme !== "glass") return false;
    const glass = appearance();
    $("theme").value = "deezer";
    $("theme").dispatchEvent(new Event("input"));
    if (edit().theme !== "deezer" || appearance() === glass) return false;
    $("cancel").click();
    if (edit().theme !== "glass" || appearance() !== glass) return false;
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
    $("theme").value="deezer";
    $("auto_update").checked=false;
    $("share").checked=false;
    tab("privacy");
    $("details").value="{artiste}";
    post("save",edit());
    return $("line1").textContent==="Nuit claire" && $("line3").textContent==="Les heures bleues" &&
        $("rows").textContent.includes("test.invalid");
})()"#;
