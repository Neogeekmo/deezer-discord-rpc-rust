use super::*;

#[cfg(windows)]
#[test]
#[ignore = "Opens a hidden WebView2 with a temporary profile and contacts Deezer"]
fn deezer_login_page() -> Result<()> {
    use tao::platform::windows::EventLoopBuilderExtWindows;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Controller4, ICoreWebView2Settings4,
    };
    use windows::core::Interface;
    use wry::WebViewExtWindows;

    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let dir = std::env::temp_dir().join(format!("deezer-login-{stamp}"));
    let mut events = EventLoopBuilder::<Action>::with_user_event()
        .with_any_thread(true)
        .build();
    let window = WindowBuilder::new().with_visible(false).build(&events)?;
    let _tray = Tray::new(&crate::config::Settings::default(), events.create_proxy())?;
    let mut context = WebContext::new(Some(dir.clone()));
    let view = browser(
        &window,
        &mut context,
        events.create_proxy(),
        Rc::new(Journal::new(true)),
    )?;
    let _taskbar = crate::desktop::Taskbar::new(&window, events.create_proxy())?;
    // SAFETY: the WebView is alive and on its owning thread. These getters
    // write to initialized, local BOOLs only.
    unsafe {
        let settings = view.webview().Settings()?;
        let mut enabled = windows::core::BOOL::default();
        settings.IsWebMessageEnabled(&mut enabled)?;
        assert!(!enabled.as_bool());
        settings.AreHostObjectsAllowed(&mut enabled)?;
        assert!(!enabled.as_bool());
        settings.AreDevToolsEnabled(&mut enabled)?;
        assert!(!enabled.as_bool());
        settings.AreDefaultContextMenusEnabled(&mut enabled)?;
        assert!(!enabled.as_bool());
        settings.AreDefaultScriptDialogsEnabled(&mut enabled)?;
        assert!(!enabled.as_bool());
        let prefs: ICoreWebView2Settings4 = settings.cast()?;
        prefs.AreBrowserAcceleratorKeysEnabled(&mut enabled)?;
        assert!(!enabled.as_bool());
        prefs.IsPasswordAutosaveEnabled(&mut enabled)?;
        assert!(!enabled.as_bool());
        prefs.IsGeneralAutofillEnabled(&mut enabled)?;
        assert!(!enabled.as_bool());
        view.controller()
            .cast::<ICoreWebView2Controller4>()?
            .AllowExternalDrop(&mut enabled)?;
        assert!(!enabled.as_bool());
    }
    let proxy = events.create_proxy();
    let end = Instant::now() + Duration::from_secs(30);
    let mut next = Instant::now();
    let mut loaded = false;
    let mut success = false;
    view.load_url(policy::START)?;
    events.run_return(|event, _, flow| {
        let now = Instant::now();
        *flow = ControlFlow::WaitUntil(next);
        if now >= end {
            *flow = ControlFlow::Exit;
            return;
        }
        match event {
            Event::UserEvent(Action::Loaded) => loaded = true,
            Event::UserEvent(Action::Loading) => loaded = false,
            Event::UserEvent(Action::Offline) => *flow = ControlFlow::Exit,
            Event::UserEvent(Action::Sample(0, value)) if value == "true" => {
                // Exercise the real JavaScript adapter with a synthetic player in
                // a local scope. No playback, page mutation or Discord connection.
                loaded = false;
                let fixture = r#"((location, dzPlayer, document) => __SCRIPT__)(
                    {origin: "https://www.deezer.com"},
                    {
                        isPlaying: () => true, getPlayerType: () => "track",
                        getMediaType: () => "song", getSongId: () => 42,
                        getCurrentSong: () => ({ VERSION: "Live", ARTISTS: [{ ART_NAME: "Alice" }] }),
                        getSongTitle: () => "Hiver", getDuration: () => 120, getPosition: () => 40.25, getRemainingTime: () => 80
                    },
                    {querySelector: () => null}
                )"#.replace("__SCRIPT__", player::SCRIPT);
                let send = proxy.clone();
                let _ = view.evaluate_script_with_callback(&fixture, move |s| {
                    let _ = send.send_event(Action::Sample(1, s));
                });
            }
            Event::UserEvent(Action::Sample(1, raw)) => {
                success = Track::read(&raw).is_some_and(|track|track.local()["position"]==40250 && track.bookmark()==Some((42,40))) &&
                    player::Activity::parse(&raw, player::Display::Deezer, 1000)
                    .is_some_and(|activity| activity.tooltip(true) == "Alice - Hiver Live");
                *flow = ControlFlow::Exit;
            }
            Event::MainEventsCleared if now >= next => {
                next = now + Duration::from_millis(500);
                *flow = ControlFlow::WaitUntil(next);
                if loaded && view.url().is_ok_and(|url| policy::navigation(&url)) {
                    let send = proxy.clone();
                    let _ = view.evaluate_script_with_callback(
                        r#"!!document.querySelector('input[type=email], input[type=password], input[autocomplete=username]')"#,
                        move |s| { let _ = send.send_event(Action::Sample(0, s)); },
                    );
                }
            }
            _ => (),
        }
    });
    drop(_taskbar);
    drop(view);
    drop(context);
    for _ in 0..20 {
        if std::fs::remove_dir_all(&dir).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(
        success,
        "Échec du test du formulaire de connexion ou du lecteur simulé"
    );
    Ok(())
}

#[test]
fn expired_sample_is_discarded_even_before_the_next_timer_tick() {
    let mut poll = Poll::default();
    let late = poll.start(Instant::now() - Duration::from_secs(8));
    assert!(!poll.accept(late));
    assert!(poll.pending.is_none());
}

#[test]
fn old_read_cannot_publish_after_pause_navigation_or_timeout() {
    let mut poll = Poll::default();
    let stale = poll.start(Instant::now());
    poll.pending = None;
    assert!(!poll.accept(stale));
    let current = poll.start(Instant::now());
    assert!(!poll.accept(stale));
    assert!(poll.accept(current));
    assert!(!poll.accept(current));
}
