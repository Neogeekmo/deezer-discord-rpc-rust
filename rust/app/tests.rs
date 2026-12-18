use super::*;

#[cfg(windows)]
#[test]
#[ignore = "Opens a hidden WebView2 with a temporary profile and contacts Deezer"]
fn deezer_login_page() -> Result<()> {
    use tao::platform::windows::EventLoopBuilderExtWindows;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Controller4, ICoreWebView2Settings4,
    };
    use webview2_windows::core::{BOOL, Interface};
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
        let mut enabled = BOOL::default();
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

#[cfg(windows)]
#[test]
#[ignore = "Checks the injected link in a hidden WebView2 with a local test document"]
fn settings_button_click() -> Result<()> {
    use tao::platform::windows::EventLoopBuilderExtWindows;
    use webview2_com::{
        CallDevToolsProtocolMethodCompletedHandler, WebResourceRequestedEventHandler,
    };
    use webview2_windows::{
        Win32::UI::Shell::SHCreateMemStream,
        core::{HSTRING, w},
    };
    use wry::WebViewExtWindows;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let dir = std::env::temp_dir().join(format!("deezer-button-{stamp}"));
    let mut events = EventLoopBuilder::<Action>::with_user_event()
        .with_any_thread(true)
        .build();
    let window = WindowBuilder::new().with_visible(false).build(&events)?;
    let mut context = WebContext::new(Some(dir.clone()));
    let proxy = events.create_proxy();
    let view = browser(
        &window,
        &mut context,
        proxy.clone(),
        Rc::new(Journal::new(true)),
    )?;
    let env = view.environment();
    // SAFETY: this test WebView has a temporary profile. Serve a local
    // document for every request so no account or remote DOM is involved.
    unsafe {
        let mut token = 0;
        view.webview().add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let html = br#"<!doctype html><body>
                        <div id="dzr-app"><div class="naboo">
                          <div id="page_topbar"><input id="topbar-search"></div>
                          <aside id="page_sidebar"></aside>
                          <div id="page_content"><div data-testid="play"><button></button></div></div>
                          <div id="page_player"><div style="position:fixed;bottom:0">
                            <button data-testid="play_button_play"></button>
                            <div class="slider-track"><input data-testid="progress_bar"></div>
                            <section role="dialog" data-testid="audio_settings"></section>
                          </div></div>
                          <div role="menu"></div>
                        </div></div></body>"#;
                    let stream = SHCreateMemStream(Some(html)).unwrap();
                    let response = env.CreateWebResourceResponse(
                        &stream,
                        200,
                        w!("OK"),
                        w!("Content-Type: text/html"),
                    )?;
                    args.SetResponse(&response)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
    }
    let end = Instant::now() + Duration::from_secs(10);
    let mut clicked = false;
    let mut due = end;
    let mut point = None;
    view.load_url("https://www.deezer.com/en/")?;
    events.run_return(|event, _, flow| {
        match event {
            Event::UserEvent(Action::Loaded) => {
                let glass = theme_script(Theme::Glass);
                let classic = theme_script(Theme::Deezer);
                let theme_check = format!(r#"(() => {{
                    const own = new CSSStyleSheet();
                    document.adoptedStyleSheets.push(own);
                    const bar = document.querySelector('#page_player > div');
                    const surface = el => {{
                        const s = getComputedStyle(el);
                        return [s.background, s.backdropFilter, s.borderRadius, s.boxShadow, s.color,
                            s.font, s.getPropertyValue("--tempo-colors-background-accent-primary-default")];
                    }};
                    const outside = () => JSON.stringify(Array.from(document.querySelectorAll(
                        "html, body, #dzr-app, .naboo, #page_topbar, #topbar-search, #page_sidebar, #page_content, #page_content button, [role=menu], [role=dialog]"
                    ), surface));
                    const inside = () => JSON.stringify([surface(bar), surface(bar.querySelector("button"))]);
                    const page = outside(), original = inside();
                    {glass};
                    {glass};
                    const applied = document.adoptedStyleSheets.length === 2 &&
                        outside() === page && inside() !== original;
                    {classic};
                    window.themeTest = applied && document.adoptedStyleSheets.length === 1 &&
                        document.adoptedStyleSheets[0] === own &&
                        outside() === page && inside() === original;
                }})()"#);
                view.evaluate_script(&theme_check).unwrap();
                let script = settings_button(None);
                // Repeated page notifications must leave just one visible target.
                view.evaluate_script(&script).unwrap();
                let updated = settings_button(Some(&semver::Version::new(0, 10, 0)));
                view.evaluate_script(&updated).unwrap();
                let send = proxy.clone();
                let center = r#"(() => {
                    if (!window.themeTest) return [];
                    const buttons = document.querySelectorAll('#deezer-discord-rpc-settings');
                    if (buttons.length !== 1) return [];
                    const {x,y,width,height} = buttons[0].getBoundingClientRect();
                    if (width !== 38 || height !== 38) return [];
                    return [x+width/2,y+height/2];
                })()"#;
                view.evaluate_script_with_callback(center, move |raw| {
                    let _ = send.send_event(Action::Sample(0, raw));
                }).unwrap();
            }
            Event::UserEvent(Action::Sample(_, raw)) => {
                // Wait for a compositor frame before sending pointer events to a hidden view.
                due = Instant::now() + Duration::from_millis(750);
                point = Some(serde_json::from_str::<[f64; 2]>(&raw).expect("a single gear"));
            }
            Event::MainEventsCleared if point.is_some() && Instant::now() >= due => {
                let [x, y] = point.take().unwrap();
                due = end;
                for (event, buttons) in [("mousePressed", 1), ("mouseReleased", 0)] {
                    let data = serde_json::json!({
                        "type":event, "button":"left", "buttons":buttons, "clickCount":1, "x":x, "y":y
                    });
                    // SAFETY: send a click only to this test WebView, on the owning thread.
                    unsafe {
                        let handler = CallDevToolsProtocolMethodCompletedHandler::create(
                            Box::new(|result, _| result)
                        );
                        view.webview().CallDevToolsProtocolMethod(
                            w!("Input.dispatchMouseEvent"), &HSTRING::from(data.to_string()), &handler
                        ).unwrap();
                    }
                }
            }
            Event::UserEvent(Action::Menu(id)) if id == "settings" => clicked = true,
            _ => ()
        }
        *flow = if clicked || Instant::now() >= end {
            ControlFlow::Exit
        } else {
            ControlFlow::WaitUntil(due)
        };
    });
    drop(view);
    drop(context);
    for _ in 0..20 {
        if std::fs::remove_dir_all(&dir).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(clicked, "the native settings action was not received");
    Ok(())
}
