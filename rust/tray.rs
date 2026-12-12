use crate::{
    Result,
    app::Action,
    config::{Settings, Tooltip},
    i18n::t,
    player::Activity,
};
use tao::event_loop::EventLoopProxy;
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};

pub const NAME: &str = "Deezer Discord RPC";
const VERSION: &str = env!("CARGO_PKG_VERSION");

pub struct Tray {
    icon: TrayIcon,
    last_tip: std::cell::RefCell<String>,
    pause: Option<MenuItem>,
    settings: MenuItem,
}

impl Tray {
    pub fn new(settings: &Settings, events: EventLoopProxy<Action>) -> Result<Self> {
        let menu = Menu::new();
        for key in ["show", "mini", "lyrics"] {
            menu.append(&MenuItem::with_id(key, t(key), true, None))?;
        }
        let pause = settings
            .share
            .then(|| MenuItem::with_id("pause", t("pause"), true, None));
        if let Some(item) = &pause {
            menu.append(item)?;
        }
        let settings = MenuItem::with_id("settings", t("settings"), true, None);
        menu.append_items(&[
            &PredefinedMenuItem::separator(),
            &settings,
            &MenuItem::with_id("quit", t("quit"), true, None),
        ])?;
        let pixels = image::load_from_memory(include_bytes!("assets/tray.png"))?.into_rgba8();
        let (w, h) = pixels.dimensions();
        let icon = TrayIconBuilder::new()
            .with_tooltip(NAME)
            .with_icon(Icon::from_rgba(pixels.into_raw(), w, h)?)
            .with_menu_on_left_click(false)
            .with_menu(Box::new(menu))
            .build()?;
        let proxy = events.clone();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
            let _ = proxy.send_event(Action::Menu(event.id.0));
        })));
        TrayIconEvent::set_event_handler(Some(move |event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                let _ = events.send_event(Action::Menu("show".into()));
            }
        }));
        Ok(Self {
            icon,
            last_tip: std::cell::RefCell::new(NAME.to_owned()),
            pause,
            settings,
        })
    }

    pub fn refresh(&self, paused: bool, version: Option<&semver::Version>) {
        if let Some(item) = &self.pause {
            item.set_text(t(if paused { "resume" } else { "pause" }));
        }
        self.settings.set_text(match version {
            Some(v) => format!("{}  ·  ↑ v{v}", t("settings")),
            None => t("settings").to_owned(),
        });
    }

    pub fn tooltip(&self, tip: Tooltip, paused: bool, activity: Option<&Activity>) {
        let text = match tip {
            _ if paused => format!("{NAME} · {}", t("paused")),
            Tooltip::Version => format!("v{VERSION}"),
            Tooltip::NameVersion => format!("{NAME}  v{VERSION}"),
            Tooltip::TitleArtist | Tooltip::ArtistTitle if activity.is_some() => {
                activity.unwrap().tooltip(tip == Tooltip::ArtistTitle)
            }
            _ => NAME.into(),
        };
        if *self.last_tip.borrow() != text && self.icon.set_tooltip(Some(&text)).is_ok() {
            self.last_tip.replace(text);
        }
    }
}
