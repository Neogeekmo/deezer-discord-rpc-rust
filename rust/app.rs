use std::{
    rc::Rc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget},
    platform::run_return::EventLoopExtRunReturn,
    window::{Icon, Window, WindowBuilder, WindowId},
};
use wry::{
    NewWindowResponse, PageLoadEvent, PermissionResponse, WebContext, WebView, WebViewBuilder,
};

use crate::{
    Result,
    config::{Profile, Theme},
    discord::{Client, Status},
    i18n::{self, t},
    panels::{Kind, Message, Panels},
    player::{self, Track},
    policy,
    privacy::Journal,
    session::{self, Resume},
    tray::{NAME, Tray},
    updates::{Installer, UpdateEvent, Updates},
};

pub enum Action {
    Panel(WindowId, Message),
    #[cfg(windows)]
    TaskbarReady,
    Menu(String),
    Update(UpdateEvent),
    Discord(Status),
    Loading,
    Loaded,
    Offline,
    Sample(u64, String),
    Lyrics(WindowId, u64, u32, String),
}

fn browser(
    window: &Window,
    context: &mut WebContext,
    events: EventLoopProxy<Action>,
    trackers: Rc<Journal>,
) -> Result<WebView> {
    let proxy = events.clone();
    let builder = WebViewBuilder::new_with_web_context(context)
        .with_devtools(false)
        .with_clipboard(false)
        .with_drag_drop_handler(|_| true)
        .with_permission_handler(|_| PermissionResponse::Deny)
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_download_started_handler(|_, _| false)
        .with_navigation_handler(|url| policy::navigation(&url))
        .with_on_page_load_handler(move |event, _| {
            let _ = proxy.send_event(match event {
                PageLoadEvent::Started => Action::Loading,
                PageLoadEvent::Finished => Action::Loaded,
            });
        });
    #[cfg(windows)]
    let builder = {
        use wry::WebViewBuilderExtWindows;
        builder
            .with_default_context_menus(false)
            .with_browser_accelerator_keys(false)
            .with_browser_extensions_enabled(false)
    };
    #[cfg(target_os = "linux")]
    let view = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().ok_or("Conteneur GTK absent")?)?
    };
    #[cfg(not(target_os = "linux"))]
    let view = builder.build(window)?;
    #[cfg(windows)]
    crate::webview2::restrict(&view, trackers, events)?;
    #[cfg(not(windows))]
    drop(trackers);
    Ok(view)
}

#[derive(Default)]
struct Poll {
    sequence: u64,
    pending: Option<(u64, Instant)>,
}

impl Poll {
    const TIMEOUT: Duration = Duration::from_secs(4);

    fn start(&mut self, now: Instant) -> u64 {
        self.sequence += 1;
        self.pending = Some((self.sequence, now));
        self.sequence
    }

    fn accept(&mut self, id: u64) -> bool {
        if let Some((active, started)) = self.pending
            && id == active
        {
            self.pending = None;
            return started.elapsed() < Self::TIMEOUT;
        }
        false
    }
}

fn seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn settings_button(version: Option<&semver::Version>) -> String {
    let update = version.map(|v| format!("{} · v{v}", t("available")));
    include_str!("settings-button.js")
        .replace(
            "__LABEL__",
            &serde_json::json!(format!("{} · {NAME}", t("settings"))).to_string(),
        )
        .replace("__UPDATE__", &serde_json::json!(update).to_string())
}

fn theme_script(theme: Theme) -> String {
    let style = match theme {
        Theme::Glass => include_str!("ui/deezer.css"),
        Theme::Deezer => "",
    };
    include_str!("deezer-theme.js").replace("__STYLE__", &serde_json::json!(style).to_string())
}

struct App<'a> {
    window: &'a Window,
    view: &'a WebView,
    events: EventLoopProxy<Action>,
    tray: Tray,
    updates: Updates,
    pending_install: Option<Installer>,
    profile: &'a mut Profile,
    client: &'a Client,
    status: Status,
    journal: Rc<Journal>,
    panels: Panels,
    tab: &'static str,
    next_log: Instant,
    paused: bool,
    loaded: bool,
    player_loaded: bool,
    rendering: bool,
    next_poll: Instant,
    poll: Poll,
    current: Option<Track>,
    since: Option<Instant>,
    resume: Resume,
    #[cfg(windows)]
    taskbar: Option<crate::desktop::Taskbar>,
}

impl App<'_> {
    fn sharing(&self) -> bool {
        self.profile.settings.share && !self.paused
    }
    fn watching(&self) -> bool {
        self.player_loaded
            && (self.sharing() || self.panels.floating() || self.profile.settings.restore)
    }
    fn showing_log(&self) -> bool {
        self.tab == "privacy" && self.panels.has(Kind::Settings)
    }
    fn player_page(&self) -> bool {
        self.loaded && self.view.url().is_ok_and(|url| policy::player(&url))
    }
    fn refresh_status(&self) {
        let share = self.profile.settings.share;
        self.tray
            .refresh(self.paused, self.updates.available.as_ref());
        let status = match self.status {
            _ if !share => "off",
            _ if self.paused => "paused",
            Status::Connected => "connected",
            Status::Retrying => "offline",
            _ => "connecting",
        };
        self.window.set_title(&format!("{NAME} · {}", t(status)));
        if let Some(panel) = self.panels.get(Kind::Settings) {
            panel.send(
                "status",
                &serde_json::json!({
                    "text": t(status), "retry": status=="offline",
                    "paused": self.paused, "share": share
                }),
            );
            panel.send("updates", &self.updates.data());
        }
    }

    fn inject_settings(&self) {
        if cfg!(windows) && self.player_page() {
            let script = settings_button(self.updates.available.as_ref());
            let _ = self.view.evaluate_script(&script);
        }
    }

    fn apply_theme(&self) {
        if self.player_loaded {
            let _ = self
                .view
                .evaluate_script(&theme_script(self.profile.settings.theme));
        }
    }

    fn check_updates(&mut self) {
        self.updates
            .start(self.events.clone(), self.profile.update_path());
        self.refresh_status();
    }

    fn preview(&self) {
        if self.tab != "presence" || !self.panels.has(Kind::Settings) {
            return;
        }
        self.panels.preview(
            &self.profile.settings,
            if self.sharing() {
                self.current.as_ref()
            } else {
                None
            },
            seconds(),
        );
    }

    fn log(&mut self) {
        self.next_log = Instant::now() + Duration::from_secs(2);
        if self.panels.journal_version != Some(self.journal.total())
            && let Some(panel) = self.panels.get(Kind::Settings)
            && panel.ready
        {
            panel.send("journal", &self.journal.data());
            self.panels.journal_version = Some(self.journal.total());
        }
    }

    fn bookmark_page(&mut self) {
        if self.profile.settings.restore
            && let Ok(url) = self.view.url()
            && let Some(page) = session::page(&url)
        {
            self.profile.settings.last.page = Some(page);
        }
    }

    fn sample(&mut self, track: Option<Track>) {
        // A paused player often returns identical metadata for hours.
        // Keep the bookmark up to date without re-rendering inactive panels.
        if self.current == track && track.as_ref().is_some_and(|t| !t.playing) {
            self.bookmark_page();
            return;
        }
        let old = self.current.as_ref();
        let same = old
            .zip(track.as_ref())
            .is_some_and(|(a, b)| a.same_song(b) && a.playing == b.playing);
        self.current = track;
        let s = &self.profile.settings;
        let playing = self.current.as_ref().is_some_and(|t| t.playing);
        #[cfg(windows)]
        if let Some(bar) = &mut self.taskbar {
            bar.refresh(false, playing);
        }
        if !self.sharing() || !playing {
            self.since = None;
        } else if !same || self.since.is_none() {
            self.since = Some(Instant::now());
        }
        let activity = self
            .current
            .as_ref()
            .filter(|t| self.sharing() && t.playing && t.allowed(&s.presence))
            .filter(|_| {
                self.since
                    .as_ref()
                    .is_some_and(|at| at.elapsed() >= Duration::from_secs(s.presence.delay.into()))
            })
            .map(|t| t.activity(s.display, &s.presence, seconds()));
        self.tray.tooltip(s.tooltip, self.paused, activity.as_ref());
        if self.sharing() {
            self.client.update(true, activity);
        }
        self.panels.now(self.current.as_ref());
        if self.sharing() {
            self.preview();
        }
        if self.profile.settings.restore {
            self.bookmark_page();
            if let Some((id, pos)) = self.current.as_ref().and_then(Track::bookmark) {
                if self.resume.id == Some(id) && playing {
                    if let Some(js) = self.resume.seek(id, pos) {
                        let _ = self.view.evaluate_script(&js);
                    }
                    self.resume = Resume::default();
                } else if self.resume.id == Some(id) && !playing && pos < 4 {
                    return;
                } else if playing {
                    self.resume = Resume::default();
                }
                self.profile.settings.last.id = Some(id);
                self.profile.settings.last.position = pos;
            }
        }
    }

    fn reset(&mut self) {
        self.poll.pending = None;
        self.next_poll = Instant::now();
        if !self.sharing() {
            self.client.update(false, None);
        }
        self.sample(None);
    }

    fn refresh_preferences(&mut self, reset_sharing: bool) {
        self.poll.pending = None;
        self.next_poll = Instant::now();
        if reset_sharing {
            // Never reuse a sample taken before a change in sharing policy.
            self.client.update(self.sharing(), None);
            self.since = None;
            self.tray
                .tooltip(self.profile.settings.tooltip, self.paused, None);
        }
        if !self.watching() {
            self.current = None;
        }
        self.refresh_status();
        self.preview();
    }

    fn tick(&mut self) {
        let now = Instant::now();
        let active = self.current.as_ref().is_some_and(|t| t.playing);
        let interval = if self.panels.has(Kind::Lyrics) {
            700
        } else if self.panels.floating() {
            1200
        } else if active {
            2000
        } else {
            3000
        };
        self.next_poll = now + Duration::from_millis(interval);
        if !self.player_page() {
            self.poll.pending = None;
            if self.current.is_some() {
                self.sample(None);
            }
            return;
        }
        if let Some((_, start)) = self.poll.pending {
            if now.duration_since(start) < Poll::TIMEOUT {
                return;
            }
            self.sample(None);
        }
        let id = self.poll.start(now);
        let proxy = self.events.clone();
        let result = self
            .view
            .evaluate_script_with_callback(player::SCRIPT, move |raw| {
                let bounded = if raw.len() <= 8192 {
                    raw
                } else {
                    String::new()
                };
                let _ = proxy.send_event(Action::Sample(id, bounded));
            });
        if result.is_err() {
            self.poll.pending = None;
            self.sample(None);
        }
    }

    fn navigate(&mut self, loaded: bool) {
        self.loaded = loaded;
        self.player_loaded = self.player_page();
        self.apply_theme();
        self.inject_settings();
        self.reset();
    }

    fn handle(&mut self, action: Action, target: &EventLoopWindowTarget<Action>) -> bool {
        match action {
            Action::Loading => self.navigate(false),
            Action::Loaded if self.view.url().is_ok_and(|url| policy::navigation(&url)) => {
                self.navigate(true)
            }
            Action::Offline | Action::Loaded => self.navigate(false),
            Action::Sample(id, raw) => {
                if self.poll.accept(id) && self.watching() && self.player_page() {
                    self.sample(Track::read(&raw));
                }
            }
            Action::Lyrics(window, id, version, raw) => {
                if self.current.as_ref().and_then(Track::song_id) == Some(id)
                    && self.player_page()
                    && let Some(panel) = self.panels.get(Kind::Lyrics)
                    && panel.id() == window
                {
                    let result = serde_json::from_str::<serde_json::Value>(&raw).ok();
                    panel.send(
                        "lyrics",
                        &serde_json::json!({
                            "id":id.to_string(), "version":version, "result":result
                        }),
                    );
                }
            }
            Action::Update(event) => {
                let progress = matches!(event, UpdateEvent::Progress(_));
                self.updates.receive(event);
                if progress {
                    if let Some(panel) = self.panels.get(Kind::Settings) {
                        panel.send("updates", &self.updates.data());
                    }
                } else {
                    self.refresh_status();
                    self.inject_settings();
                }
            }
            Action::Discord(status) => {
                self.status = status;
                self.refresh_status();
            }
            Action::Menu(id) => return self.menu(&id, target),
            Action::Panel(id, message) => {
                self.panel(id, message, target);
                return self.pending_install.is_some();
            }
            #[cfg(windows)]
            Action::TaskbarReady => {
                if let Some(bar) = &mut self.taskbar {
                    bar.refresh(true, self.current.as_ref().is_some_and(|t| t.playing));
                }
            }
        }
        false
    }

    fn apply(&mut self, reset_sharing: bool) {
        self.journal
            .trackers
            .set(self.profile.settings.block_trackers);

        if !self.profile.settings.restore {
            self.resume = Resume::default();
        }
        self.panels.draft = None;
        self.refresh_preferences(reset_sharing);
        self.bookmark_page();
        let saved = self.profile.save().is_ok();

        self.panels.settings(&self.profile.settings, "");
        self.panels
            .reply(if saved { t("saved") } else { t("failed") });
    }

    fn close_panel(&mut self, id: WindowId) {
        self.panels.close(id);
        if !self.watching() {
            self.poll.pending = None;
            self.current = None;
        }
    }

    fn panel(&mut self, id: WindowId, msg: Message, target: &EventLoopWindowTarget<Action>) {
        let Some(panel) = self.panels.find(id) else {
            return;
        };
        match msg {
            Message::Drag => panel.drag(),
            Message::Resize { width, height } => panel.resize(width, height),
            Message::Minimize => panel.minimize(),
            Message::Close => self.close_panel(id),
            Message::Seek { id, seconds } => {
                if self.player_page()
                    && let Some(track) = &self.current
                    && let Some(script) = track.seek(&id, seconds)
                {
                    let _ = self.view.evaluate_script(&script);
                    self.next_poll = Instant::now() + Duration::from_millis(250);
                }
            }
            Message::Ready => {
                panel.ready = true;
                if panel.kind == Kind::Settings {
                    self.panels.settings(&self.profile.settings, self.tab);
                    self.refresh_status();
                } else {
                    if panel.kind == Kind::Lyrics {
                        panel.send(
                            "lyricsOptions",
                            &serde_json::json!(self.profile.settings.lyrics),
                        );
                    }
                    self.panels.now(self.current.as_ref());
                }
            }
            Message::LyricsOptions(options) => {
                self.profile.settings.lyrics = options;
                let _ = self.profile.save();
            }
            Message::Lyrics {
                id: requested,
                version,
                start,
            } => {
                // Only the current public song can be requested. Never inject text
                // received from either WebView into the player script.
                let Some(track) = self.current.as_ref().and_then(Track::song_id) else {
                    return;
                };
                if requested != track.to_string() || !self.player_page() {
                    return;
                }
                if start {
                    let script = include_str!("deezer-lyrics.js")
                        .replace("__TRACK__", &track.to_string())
                        .replace("__VERSION__", &version.to_string());
                    let _ = self.view.evaluate_script(&script);
                } else {
                    // WebView2 returns immediately for a Promise. The local panel
                    // polls only while its current request is pending.
                    let script = format!(
                        r#"location.origin === "https://www.deezer.com" && window === top
                            ? window[Symbol.for("deezer-discord-rpc.lyrics")]?.read?.("{track}",{version}) ?? null
                            : null"#
                    );
                    let proxy = self.events.clone();
                    let _ = self
                        .view
                        .evaluate_script_with_callback(&script, move |raw| {
                            if raw != "null" {
                                let data = if raw.len() <= 256 * 1024 {
                                    raw
                                } else {
                                    String::new()
                                };
                                let _ = proxy.send_event(Action::Lyrics(id, track, version, data));
                            }
                        });
                }
            }
            Message::Tab(tab) => {
                self.tab = match tab.as_str() {
                    "privacy" => "privacy",
                    "app" => "app",
                    _ => "presence",
                };
                if self.showing_log() {
                    self.log();
                } else {
                    self.preview();
                }
            }
            #[cfg(windows)]
            Message::Control(command) if command == "install" && panel.kind == Kind::Settings => {
                self.pending_install = self.updates.take_ready();
            }
            Message::Control(command) => {
                self.menu(&command, target);
            }
            Message::Clear => {
                self.journal.clear();
                self.panels.journal_version = None;
                self.log();
            }
            Message::Preview(edit) => {
                self.panels.draft = Some(edit);
                self.preview();
            }
            Message::Save(edit) => {
                let old = &self.profile.settings;
                let changed = old.share != edit.share
                    || old.presence != edit.presence
                    || old.display != edit.display;
                if old.share != edit.share {
                    self.paused = false;
                }
                let refresh_tray = old.share != edit.share || old.language != edit.language;
                let language_changed = old.language != edit.language;
                let theme_changed = old.theme != edit.theme;
                let check_now = !old.auto_update && edit.auto_update;
                edit.apply(&mut self.profile.settings);
                if theme_changed {
                    self.apply_theme();
                }
                if refresh_tray
                    && let Ok(tray) = Tray::new(&self.profile.settings, self.events.clone())
                {
                    self.tray = tray;
                }
                if language_changed {
                    self.panels.relocalize();
                    self.inject_settings();
                    #[cfg(windows)]
                    if let Some(bar) = &mut self.taskbar {
                        bar.relocalize();
                    }
                }
                self.apply(changed || language_changed);
                if check_now {
                    self.check_updates();
                }
            }
            Message::Startup(enabled) => {
                #[cfg(windows)]
                let ok = crate::desktop::set_startup(enabled).is_ok();
                #[cfg(not(windows))]
                let ok = {
                    let _ = enabled;
                    false
                };
                panel.send("startup", &serde_json::json!({"ok":ok,"enabled":enabled}));
            }
            Message::Resume => {
                if self.profile.settings.restore
                    && let Some(url) = self.profile.settings.last.track_url()
                {
                    self.resume = self.profile.settings.last.clone();
                    self.visible(true);
                    let _ = self.view.load_url(&url);
                }
            }
        }
    }

    fn visible(&mut self, show: bool) {
        self.window.set_visible(show);
        if show {
            self.window.set_minimized(false);
            self.window.set_focus();
        }
        self.render(show);
    }

    fn render(&mut self, show: bool) {
        if self.rendering == show {
            return;
        }
        self.rendering = show;
        let _ = self.view.set_visible(show);
        #[cfg(windows)]
        {
            use wry::{MemoryUsageLevel, WebViewExtWindows};
            let _ = self.view.set_memory_usage_level(if show {
                MemoryUsageLevel::Normal
            } else {
                MemoryUsageLevel::Low
            });
        }
    }

    fn menu(&mut self, id: &str, target: &EventLoopWindowTarget<Action>) -> bool {
        if let Some(kind) = Kind::from_menu(id) {
            if kind == Kind::Settings {
                self.tab = if id == "privacy" {
                    "privacy"
                } else if self.updates.available.is_some() {
                    "app"
                } else if self.panels.has(kind) {
                    self.tab
                } else {
                    "presence"
                };
            }
            if let Err(e) = self.panels.show(kind, target, self.events.clone()) {
                self.window
                    .set_title(&format!("{NAME} · {}", t("unavailable")));
                eprintln!("{e}");
            } else if kind == Kind::Settings
                && let Some(panel) = self.panels.get(kind)
            {
                panel.send("tab", &serde_json::json!(self.tab));
            }
            self.next_poll = Instant::now();
            return false;
        }
        match id {
            "quit" => return true,
            "show" => self.visible(true),
            "reload" => {
                self.navigate(false);
                if self.view.load_url(policy::START).is_err() {
                    self.navigate(false);
                }
            }
            "retry" => self.client.retry(),
            "check" => self.check_updates(),
            "play" | "previous" | "next" if self.player_page() => {
                let script = match id {
                    "play" => {
                        "typeof dzPlayer !== 'undefined' && dzPlayer.control?.togglePause?.()"
                    }
                    "next" => "typeof dzPlayer !== 'undefined' && dzPlayer.control?.nextSong?.()",
                    _ => "typeof dzPlayer !== 'undefined' && dzPlayer.control?.prevSong?.()",
                };
                let _ = self.view.evaluate_script(script);
                self.next_poll = Instant::now() + Duration::from_millis(250);
            }
            "pause" if self.profile.settings.share => {
                self.paused = !self.paused;
                self.refresh_preferences(true);
            }
            _ => (),
        }
        false
    }
}

pub fn run() -> Result<Option<Installer>> {
    let mut profile = Profile::open()?;
    i18n::select(&profile.settings.language);
    let (width, height) = profile.settings.size();
    let mut events = EventLoopBuilder::<Action>::with_user_event().build();
    let pixels = image::load_from_memory(include_bytes!("assets/app.png"))?.into_rgba8();
    let (w, h) = pixels.dimensions();
    let window = WindowBuilder::new()
        .with_title(NAME)
        .with_visible(false)
        .with_window_icon(Some(Icon::from_rgba(pixels.into_raw(), w, h)?))
        .with_inner_size(LogicalSize::new(width, height))
        .with_min_inner_size(LogicalSize::new(740, 520))
        .build(&events)?;
    let mut context = WebContext::new(Some(profile.browser_dir()));
    let journal = Rc::new(Journal::new(profile.settings.block_trackers));
    let view = browser(
        &window,
        &mut context,
        events.create_proxy(),
        journal.clone(),
    )?;
    let proxy = events.create_proxy();
    let client = Client::spawn(move |status| {
        let _ = proxy.send_event(Action::Discord(status));
    })?;
    let mut app = App {
        window: &window,
        view: &view,
        events: events.create_proxy(),
        updates: Updates::default(),
        pending_install: None,
        tray: Tray::new(&profile.settings, events.create_proxy())?,
        panels: Panels::new(profile.browser_dir().with_file_name("panels")),
        tab: "presence",
        next_log: Instant::now(),
        resume: profile.settings.last.clone(),
        profile: &mut profile,
        client: &client,
        status: Status::Off,
        journal,
        paused: false,
        loaded: false,
        player_loaded: false,
        rendering: false,
        next_poll: Instant::now(),
        poll: Poll::default(),
        current: None,
        since: None,
        #[cfg(windows)]
        taskbar: crate::desktop::Taskbar::new(&window, events.create_proxy()).ok(),
    };
    app.visible(true);
    #[cfg(windows)]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--updated")
    {
        let _ = std::fs::remove_file(app.profile.update_path());
    }
    if cfg!(windows) && app.profile.settings.auto_update {
        app.check_updates();
    }
    app.refresh_status();
    app.reset();
    if view.load_url(&app.resume.start()).is_err() {
        app.navigate(false);
    }
    events.run_return(|event, target, flow| {
        let exit = match event {
            Event::UserEvent(action) => app.handle(action, target),
            Event::WindowEvent {
                window_id,
                event: WindowEvent::CloseRequested,
                ..
            } if window_id != window.id() => {
                app.close_panel(window_id);
                false
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if app.profile.settings.quit_on_close {
                    true
                } else {
                    app.visible(false);
                    false
                }
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::Resized(size),
                ..
            } if window_id == window.id() => {
                app.render(window.is_visible() && !window.is_minimized());
                if !window.is_maximized() && !window.is_minimized() {
                    let size = size.to_logical::<u32>(window.scale_factor());
                    app.profile.settings.resize(size.width, size.height);
                }
                false
            }
            Event::MainEventsCleared => {
                let now = Instant::now();
                if app
                    .updates
                    .deadline(app.profile.settings.auto_update)
                    .is_some_and(|when| now >= when)
                {
                    app.check_updates();
                }
                if app.watching() && now >= app.next_poll {
                    app.tick();
                }
                if app.showing_log() && now >= app.next_log {
                    app.log();
                }
                false
            }
            _ => false,
        };
        let wake = app
            .watching()
            .then_some(app.next_poll)
            .into_iter()
            .chain(app.showing_log().then_some(app.next_log))
            .chain(app.updates.deadline(app.profile.settings.auto_update))
            .min();
        *flow = if exit {
            ControlFlow::Exit
        } else {
            wake.map_or(ControlFlow::Wait, ControlFlow::WaitUntil)
        };
    });
    app.bookmark_page();
    let installer = app.pending_install.take();
    drop(app);
    client.shutdown();
    profile.save()?;
    Ok(installer)
}
#[cfg(test)]
mod tests;
