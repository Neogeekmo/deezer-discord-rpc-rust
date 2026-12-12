use tao::event_loop::EventLoopProxy;
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu},
};

use crate::{
    Result,
    app::Action,
    config::{Settings, Tooltip},
    discord::Status,
    player::{Activity, Display},
};

pub const NAME: &str = "Deezer Discord RPC";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const NAMES: [(&str, &str, Display); 5] = [
    ("app", "Deezer", Display::Deezer),
    ("title", "Titre", Display::Title),
    ("artist", "Artiste", Display::Artist),
    ("artist-title", "Artiste – Titre", Display::ArtistTitle),
    ("title-artist", "Titre – Artiste", Display::TitleArtist),
];
const TIPS: [(&str, &str, Tooltip); 5] = [
    ("tip-name", "Application", Tooltip::Name),
    ("tip-version", "Version", Tooltip::Version),
    ("tip-both", "Application et version", Tooltip::NameVersion),
    ("tip-artist", "Artiste – Titre", Tooltip::ArtistTitle),
    ("tip-title", "Titre – Artiste", Tooltip::TitleArtist),
];

fn item(id: &str, text: &str) -> MenuItem {
    MenuItem::with_id(id, text, true, None)
}

fn choices<T: PartialEq + Copy>(
    menu: &Submenu,
    options: &[(&str, &str, T)],
    value: T,
) -> Result<Vec<(CheckMenuItem, T)>> {
    let mut result = Vec::new();
    for &(id, label, choice) in options {
        let entry = CheckMenuItem::with_id(id, label, true, value == choice, None);
        menu.append(&entry)?;
        result.push((entry, choice));
    }
    Ok(result)
}

pub struct Tray {
    icon: TrayIcon,
    share: CheckMenuItem,
    close: CheckMenuItem,
    #[cfg(windows)]
    trackers: CheckMenuItem,
    last_tip: std::cell::RefCell<String>,
    page: MenuItem,
    discord: MenuItem,
    reconnect: MenuItem,
    pause: CheckMenuItem,
    names: Vec<(CheckMenuItem, Display)>,
    tips: Vec<(CheckMenuItem, Tooltip)>,
    warning: MenuItem,
}

impl Tray {
    pub fn new(settings: &Settings, events: EventLoopProxy<Action>) -> Result<Self> {
        let page = MenuItem::new("Chargement de Deezer…", false, None);
        let discord = MenuItem::new("Discord désactivé", false, None);
        let warning = MenuItem::new(format!("{NAME}  v{VERSION}"), false, None);
        let reconnect = MenuItem::with_id("retry", "Reconnecter Discord", false, None);
        let pause = CheckMenuItem::with_id(
            "pause",
            "Suspendre le partage jusqu’au redémarrage",
            settings.share,
            false,
            None,
        );
        let status = Submenu::new("Nom sur Discord", true);
        let names = choices(&status, &NAMES, settings.display)?;
        let tooltip = Submenu::new("Infobulle", true);
        let tips = choices(&tooltip, &TIPS, settings.tooltip)?;
        let navigation = Submenu::new("Navigation", true);
        navigation.append_items(&[
            &item("back", "Page précédente"),
            &item("forward", "Page suivante"),
            &item("reload", "Recharger Deezer"),
        ])?;
        let share = CheckMenuItem::with_id(
            "share",
            "Partager mes écoutes sur Discord",
            true,
            settings.share,
            None,
        );
        let close = CheckMenuItem::with_id(
            "close",
            "Quitter à la fermeture",
            true,
            settings.quit_on_close,
            None,
        );
        #[cfg(windows)]
        let trackers = CheckMenuItem::with_id(
            "trackers",
            "Bloquer les traceurs connus",
            true,
            settings.block_trackers,
            None,
        );
        let menu = Menu::with_items(&[
            &item("show", "Afficher Deezer"),
            &item("settings", "Réglages et aperçu Discord"),
            &item("privacy", "Centre de confidentialité"),
            &item("mini", "Mini-lecteur"),
            &item("lyrics", "Paroles synchronisées"),
            &page,
            &navigation,
            &PredefinedMenuItem::separator(),
            &item("previous", "Précédent"),
            &item("play", "Lecture / Pause"),
            &item("next", "Suivant"),
            &PredefinedMenuItem::separator(),
            &discord,
            &share,
            &pause,
            &reconnect,
            &status,
            &PredefinedMenuItem::separator(),
            #[cfg(windows)]
            &trackers,
            &tooltip,
            &close,
            &PredefinedMenuItem::separator(),
            &warning,
            &item("quit", "Quitter"),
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
            share,
            close,
            #[cfg(windows)]
            trackers,
            last_tip: std::cell::RefCell::new(NAME.to_owned()),
            icon,
            page,
            discord,
            reconnect,
            pause,
            names,
            tips,
            warning,
        })
    }

    pub fn page(&self, label: &str) {
        self.page.set_text(label);
    }

    pub fn save_result(&self, saved: bool) {
        self.warning.set_text(if saved {
            format!("{NAME}  v{VERSION}")
        } else {
            "Échec de l’enregistrement des préférences".into()
        });
    }

    pub fn discord(&self, status: Status, share: bool, paused: bool) {
        self.pause.set_enabled(share);
        self.pause.set_checked(paused);
        self.reconnect
            .set_enabled(share && !paused && status == Status::Retrying);
        self.discord.set_text(match status {
            _ if !share => "Discord désactivé",
            _ if paused => "Partage suspendu",
            Status::Off | Status::Connecting => "Connexion à Discord…",
            Status::Connected => "Discord connecté",
            Status::Retrying => "Discord indisponible · nouvel essai prévu",
        });
    }

    pub fn select(&self, id: &str, settings: &mut Settings) {
        self.share.set_checked(settings.share);
        self.close.set_checked(settings.quit_on_close);
        #[cfg(windows)]
        self.trackers.set_checked(settings.block_trackers);
        for (entry, value) in &self.names {
            if entry.id().0 == id {
                settings.display = *value;
            }
        }
        for (entry, value) in &self.tips {
            if entry.id().0 == id {
                settings.tooltip = *value;
            }
        }
        for (entry, value) in &self.names {
            entry.set_checked(settings.display == *value);
        }
        for (entry, value) in &self.tips {
            entry.set_checked(settings.tooltip == *value);
        }
    }

    pub fn tooltip(&self, tip: Tooltip, paused: bool, activity: Option<&Activity>) {
        let text = match tip {
            _ if paused => format!("{NAME} · Partage suspendu"),
            Tooltip::Version => format!("Version {VERSION}"),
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
