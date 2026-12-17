//! Render the README from the same documents and native WebViews as the app.
//! Uses a public Deezer cover. No player session, startup value or real log is used.
use super::*;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tao::{
    event::Event,
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::{run_return::EventLoopExtRunReturn, windows::EventLoopBuilderExtWindows},
};
use webview2_com::{CapturePreviewCompletedHandler, Microsoft::Web::WebView2::Win32::*};
use webview2_windows::{
    Win32::{
        System::Com::{STGM_CREATE, STGM_SHARE_EXCLUSIVE, STGM_WRITE},
        UI::Shell::SHCreateStreamOnFileEx,
    },
    core::HSTRING,
};
use wry::WebViewExtWindows;

fn show_settings(panels: &Panels, track: &Track) {
    let config = Settings::default();
    let panel = panels.get(Kind::Settings).unwrap();
    panel.send(
        "settings",
        &json!({
            "config":config, "tab":"presence","windows":true,"startup":false,
            "version":env!("CARGO_PKG_VERSION")
        }),
    );
    panel.send(
        "status",
        &json!({"text":t("connected"),"paused":false,"share":config.share}),
    );
    panel.send("updates", &json!({"status":"current"}));
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    panels.preview(&config, Some(track), now);
}

fn capture(panel: &Panel, filename: &str, proxy: EventLoopProxy<Action>) -> Result<()> {
    let path = std::env::current_dir()?
        .join("docs/screenshots")
        .join(format!("{filename}.png"));
    let name = HSTRING::from(path.as_os_str());
    // SAFETY: WebView2 owns a reference to the output stream until completion.
    unsafe {
        let stream = SHCreateStreamOnFileEx(
            &name,
            (STGM_CREATE | STGM_WRITE | STGM_SHARE_EXCLUSIVE).0,
            0,
            true,
            None,
        )?;
        panel.view.webview().CapturePreview(
            COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
            &stream,
            &CapturePreviewCompletedHandler::create(Box::new(move |result| {
                let _ = proxy.send_event(Action::Sample(0, format!("{result:?}")));
                Ok(())
            })),
        )?;
    }
    Ok(())
}

#[test]
#[ignore = "Regenerate README images using hidden local WebView2 windows"]
fn readme_screenshots() -> Result<()> {
    std::fs::create_dir_all("docs/screenshots")?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let dir = std::env::temp_dir().join(format!("deezer-screenshots-{stamp}"));
    i18n::select("en");
    let mut events = EventLoopBuilder::<Action>::with_user_event()
        .with_any_thread(true)
        .build();
    let proxy = events.create_proxy();
    let mut panels = Panels::new(dir.clone());
    for kind in [Kind::Settings, Kind::Mini, Kind::Lyrics] {
        panels.show(kind, &events, proxy.clone())?;
    }
    let scenes = [
        (Kind::Settings, "presence"),
        (Kind::Settings, "privacy"),
        (Kind::Settings, "app"),
        (Kind::Mini, "mini"),
        (Kind::Lyrics, "lyrics"),
        (Kind::Settings, "arabic"),
    ];
    let end = Instant::now() + Duration::from_secs(30);
    let mut due = end;
    let mut index = 0;
    // https://www.deezer.com/track/1378715952
    let track = Track::read(
        &json!({
            "kind":"song","title":"To the Hellfire","artist":"Lorna Shore",
            "album":"...And I Return To Nothingness - EP",
            "track_id":"1378715952","artist_id":"482260","album_id":"231639442",
            "cover":"6e98787c0574cce9eb1f896f7f7b7681",
            "duration":369,"remaining":305,"position_ms":64000,"playing":true
        })
        .to_string(),
    )
    .unwrap();
    let mut failure = None;
    events.run_return(|event, _, flow| {
        match event {
            Event::UserEvent(Action::Panel(id, Message::Ready)) => {
                let p = panels.find(id).unwrap();
                p.ready = true;
                match p.kind {
                    Kind::Settings => {
                        p.send(
                            "journal",
                            &json!({"total":4,"rows":[
                            {"at":43200,"host":"www.google-analytics.com","reason":"tracker"},
                            {"at":43199,"host":"www.deezer.com","reason":"ad"},
                            {"at":43198,"host":"www.googletagmanager.com","reason":"tracker"},
                            {"at":43191,"host":"sentry.io","reason":"tracker"}]}),
                        );
                        show_settings(&panels, &track);
                    }
                    Kind::Mini => p.send("now", &track.local()),
                    Kind::Lyrics => {
                        let mut sample = track.local();
                        sample["playing"] = json!(false);
                        sample["position"] = json!(65100);
                        p.send("now", &sample);
                        // A single short cue from https://lrclib.net/api/get/4057298
                        p.view
                            .evaluate_script(
                                r#"resetLines(); loadLyrics("[01:03.41]Your mind is dissolving light","LRC")"#,
                            )
                            .unwrap();
                    }
                }
                if panels.items.iter().all(|p| p.ready) {
                    due = Instant::now() + Duration::from_millis(1600);
                }
            }
            Event::MainEventsCleared if Instant::now() >= due && due != end => {
                let (kind, name) = scenes[index];
                capture(panels.get(kind).unwrap(), name, proxy.clone()).unwrap();
                due = end;
            }
            Event::UserEvent(Action::Sample(_, result)) => {
                if result != "Ok(())" {
                    failure = Some(result);
                }
                index += 1;
                if let Some((kind, name)) = scenes.get(index) {
                    if *kind == Kind::Settings {
                        let p = panels.get(*kind).unwrap();
                        if *name == "arabic" {
                            i18n::select("ar");
                            p.send("locale", &i18n::panel());
                            show_settings(&panels, &track);
                        } else {
                            p.send("tab", &json!(name));
                        }
                    }
                    due = Instant::now() + Duration::from_millis(350);
                }
            }
            _ => (),
        }
        *flow = if index == scenes.len() || Instant::now() >= end || failure.is_some() {
            ControlFlow::Exit
        } else {
            ControlFlow::WaitUntil(due)
        };
    });
    drop(panels);
    for _ in 0..20 {
        if std::fs::remove_dir_all(&dir).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(failure.is_none(), "{failure:?}");
    assert_eq!(index, scenes.len());
    Ok(())
}
