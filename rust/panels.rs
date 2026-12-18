// Separate, application-owned documents. No IPC handler is ever attached to Deezer.
use crate::{
    Result,
    app::Action,
    config::{LyricsOptions, Settings, Theme, Tooltip},
    i18n::{self, t},
    player::{Display, Presence, Track},
};
use serde::Deserialize;
use serde_json::{Value, json};
use tao::{
    dpi::LogicalSize,
    event_loop::{EventLoopProxy, EventLoopWindowTarget},
    window::{Window, WindowBuilder, WindowId},
};
use wry::{NewWindowResponse, PermissionResponse, WebContext, WebView, WebViewBuilder};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Kind {
    Settings,
    Mini,
    Lyrics,
}

impl Kind {
    pub fn from_menu(id: &str) -> Option<Self> {
        match id {
            "settings" | "privacy" => Some(Self::Settings),
            "mini" => Some(Self::Mini),
            "lyrics" => Some(Self::Lyrics),
            _ => None,
        }
    }

    fn info(self) -> (&'static str, &'static str, u32, u32, u32, u32) {
        match self {
            Self::Settings => ("settings", t("settings"), 990, 740, 620, 470),
            Self::Mini => ("mini", t("mini"), 332, 114, 332, 114),
            Self::Lyrics => ("lyrics", t("lyrics"), 484, 332, 340, 248),
        }
    }

    fn html(self) -> String {
        let network = if self == Self::Lyrics {
            "https://lrclib.net"
        } else {
            "'none'"
        };
        let panel_style = match self {
            Self::Mini => include_str!("ui/mini.css"),
            Self::Lyrics => include_str!("ui/lyrics.css"),
            Self::Settings => include_str!("ui/settings-theme.css"),
        };
        include_str!("ui/index.html")
            .replace("__MODE__", self.info().0)
            .replace("__CONNECT__", network)
            .replace("/*__STYLE__*/", include_str!("ui/style.css"))
            .replace("/*__PANEL_STYLE__*/", panel_style)
            .replace("/*__CODE__*/", include_str!("ui/ui.js"))
            .replace(
                "/*__MINI__*/",
                if self == Self::Mini {
                    include_str!("ui/mini.js")
                } else {
                    ""
                },
            )
            .replace("/*__LYRICS__*/", include_str!("ui/lyrics.js"))
            .replace(
                "/*__LANG__*/null",
                &i18n::panel().to_string().replace('<', "\\u003c"),
            )
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub theme: Theme,
    #[serde(default = "enabled")]
    pub auto_update: bool,
    pub display: Display,
    pub presence: Presence,
    pub share: bool,
    pub block_trackers: bool,
    pub restore: bool,
    pub quit_on_close: bool,
    pub tooltip: Tooltip,
}

fn enabled() -> bool {
    true
}

impl Edit {
    pub fn apply(self, s: &mut Settings) {
        let old = [t("listen"), t("viewAlbum")];
        i18n::select(&self.language);
        s.language = self.language;
        s.theme = self.theme;
        s.auto_update = self.auto_update;
        s.display = self.display;
        s.presence = self.presence;
        s.presence.relocalize(old);
        s.share = self.share;
        s.block_trackers = self.block_trackers;
        s.restore = self.restore;
        s.quit_on_close = self.quit_on_close;
        s.tooltip = self.tooltip;
        s.last.validate(s.restore);
    }
}

#[derive(Deserialize)]
#[serde(
    tag = "action",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum Message {
    Ready,
    Tab(String),
    Preview(Box<Edit>),
    Save(Box<Edit>),
    Startup(bool),
    Clear,
    Resume,
    Control(String),
    Drag,
    Resize {
        width: u32,
        height: u32,
    },
    Minimize,
    Close,
    Seek {
        id: String,
        seconds: u64,
    },
    Lyrics {
        id: String,
        version: u32,
        start: bool,
    },
    LyricsOptions(LyricsOptions),
}

impl Message {
    pub fn decode(kind: Kind, raw: &str) -> Option<Self> {
        if raw.len() > 8192 {
            return None;
        }
        let m: Self = serde_json::from_str(raw).ok()?;
        let settings = kind == Kind::Settings;
        let allowed = match &m {
            Self::Ready => true,
            Self::Drag | Self::Minimize | Self::Close => kind != Kind::Settings,
            Self::Seek { .. } => kind == Kind::Mini,
            Self::Resize { .. } => kind == Kind::Lyrics,
            Self::Lyrics { .. } | Self::LyricsOptions(_) => kind == Kind::Lyrics,
            Self::Tab(tab) => settings && matches!(tab.as_str(), "presence" | "privacy" | "app"),
            Self::Preview(e) | Self::Save(e) => {
                settings && e.presence.valid() && i18n::valid(&e.language)
            }
            Self::Control(id) => match kind {
                Kind::Settings => matches!(
                    id.as_str(),
                    "mini" | "lyrics" | "pause" | "retry" | "reload" | "check" | "install"
                ),
                Kind::Mini => matches!(
                    id.as_str(),
                    "show" | "play" | "previous" | "next" | "lyrics"
                ),
                Kind::Lyrics => id == "show",
            },
            _ => settings,
        };
        allowed.then_some(m)
    }
}

pub struct Panel {
    // Drop order matters on Windows.
    view: WebView,
    window: Window,
    pub kind: Kind,
    pub ready: bool,
}
impl Panel {
    pub fn id(&self) -> WindowId {
        self.window.id()
    }
    pub fn drag(&self) {
        let _ = self.window.drag_window();
    }
    pub fn minimize(&self) {
        self.window.set_minimized(true);
    }
    pub fn resize(&self, width: u32, height: u32) {
        if !self.window.is_maximized() {
            let (_, _, _, _, min_width, min_height) = self.kind.info();
            self.window.set_inner_size(LogicalSize::new(
                width.clamp(min_width, 7680),
                height.clamp(min_height, 4320),
            ));
        }
    }
    pub fn send(&self, topic: &str, data: &Value) {
        if self.ready {
            let _ =
                self.view
                    .evaluate_script(&format!("window.receive({},{});", json!(topic), data));
        }
    }
}

pub struct Panels {
    items: Vec<Panel>,
    context: WebContext,
    pub draft: Option<Box<Edit>>,
    pub journal_version: Option<u64>,
}

impl Panels {
    pub fn new(path: std::path::PathBuf) -> Self {
        Self {
            items: Vec::new(),
            context: WebContext::new(Some(path)),
            draft: None,
            journal_version: None,
        }
    }
    pub fn has(&self, kind: Kind) -> bool {
        self.items.iter().any(|w| w.kind == kind)
    }
    pub fn floating(&self) -> bool {
        self.has(Kind::Mini) || self.has(Kind::Lyrics)
    }
    pub fn get(&self, kind: Kind) -> Option<&Panel> {
        self.items.iter().find(|w| w.kind == kind)
    }
    pub fn find(&mut self, id: WindowId) -> Option<&mut Panel> {
        self.items.iter_mut().find(|w| w.id() == id)
    }
    pub fn close(&mut self, id: WindowId) {
        self.items.retain(|p| p.id() != id);
        if !self.has(Kind::Settings) {
            self.draft = None;
            self.journal_version = None;
        }
    }
    pub fn show(
        &mut self,
        kind: Kind,
        target: &EventLoopWindowTarget<Action>,
        proxy: EventLoopProxy<Action>,
    ) -> Result<()> {
        if let Some(item) = self.get(kind) {
            item.window.set_minimized(false);
            item.window.set_focus();
            return Ok(());
        }
        let (_, title, w, h, minw, minh) = kind.info();
        let mini = kind == Kind::Mini;
        let floating = kind != Kind::Settings;
        let builder = WindowBuilder::new()
            .with_title(format!("Deezer · {title}"))
            .with_visible(false)
            .with_inner_size(LogicalSize::new(w, h))
            .with_min_inner_size(LogicalSize::new(minw, minh))
            .with_always_on_top(floating)
            .with_decorations(!floating)
            .with_resizable(!mini)
            .with_maximizable(!mini)
            .with_transparent(true);
        #[cfg(windows)]
        let builder = {
            use tao::platform::windows::WindowBuilderExtWindows;
            // Both floating panels draw a rounded shadow inside the WebView.
            builder.with_undecorated_shadow(!floating)
        };
        let window = builder.build(target)?;
        let id = window.id();
        let initial = std::cell::Cell::new(true);
        let builder = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_html(kind.html())
            .with_transparent(true)
            .with_devtools(false)
            .with_clipboard(false)
            .with_navigation_handler(move |url| {
                // NavigateToString reports a data URL during the first navigation.
                // Only the embedded HTML loaded by the host may enter this WebView.
                initial.replace(false)
                    && (url == "about:blank"
                        || url.starts_with("data:text/html;charset=utf-8;base64,"))
            })
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_permission_handler(|_| PermissionResponse::Deny)
            .with_download_started_handler(|_, _| false)
            .with_drag_drop_handler(|_| true)
            .with_ipc_handler(move |req| {
                if req.uri() == "about:blank"
                    && let Some(message) = Message::decode(kind, req.body())
                {
                    let _ = proxy.send_event(Action::Panel(id, message));
                }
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
        let view = builder.build(&window)?;
        #[cfg(windows)]
        crate::webview2::harden(&view)?;
        window.set_visible(!cfg!(test));
        self.items.push(Panel {
            view,
            window,
            kind,
            ready: false,
        });
        Ok(())
    }

    pub fn relocalize(&self) {
        let locale = i18n::panel();
        for p in &self.items {
            p.window.set_title(&format!("Deezer · {}", p.kind.info().1));
            p.send("locale", &locale);
        }
    }

    pub fn settings(&self, s: &Settings, tab: &str) {
        if let Some(p) = self.get(Kind::Settings) {
            #[cfg(windows)]
            let startup = crate::desktop::startup().ok();
            #[cfg(not(windows))]
            let startup = None::<bool>;
            let data = json!({
                "config":s, "startup":startup, "windows":cfg!(windows),
                "tab":tab, "version":env!("CARGO_PKG_VERSION")
            });
            p.send("settings", &data);
        }
    }
    pub fn now(&self, track: Option<&Track>) {
        if !self.floating() {
            return;
        }
        let data = track.map(Track::local).unwrap_or(Value::Null);
        for p in &self.items {
            if p.kind != Kind::Settings {
                p.send("now", &data);
            }
        }
    }
    pub fn preview(&self, s: &Settings, track: Option<&Track>, now: u64) {
        if let Some(panel) = self.get(Kind::Settings) {
            let (display, presence) = self
                .draft
                .as_ref()
                .map(|e| (e.display, &e.presence))
                .unwrap_or((s.display, &s.presence));
            let demo;
            let sample = match track {
                Some(t) => t,
                None => {
                    demo = Track::example();
                    &demo
                }
            };
            let activity = sample.activity(display, presence, now);
            let caption = (track.is_none() && presence.cover).then(|| sample.caption(presence));
            let data = json!({
                "demo":track.is_none(), "allowed":sample.allowed(presence),
                "playing":sample.playing, "caption":caption,
                "payload":activity.payload(), "cover":presence.cover
            });
            panel.send("preview", &data);
        }
    }
    pub fn reply(&self, text: &str) {
        if let Some(p) = self.get(Kind::Settings) {
            p.send("result", &json!(text));
        }
    }
}

#[cfg(all(test, windows))]
mod screenshots;
#[cfg(test)]
mod tests;
