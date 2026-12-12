use serde_json::{Value, json};
use std::{cell::Cell, sync::LazyLock};

// The UI thread owns the selected language. Only the active dictionary is sent
// to the embedded panels, never to the remote player.
macro_rules! languages {
    ($($tag:literal => $name:literal),+ $(,)?) => {
        pub const LANGUAGES: &[(&str, &str)] = &[$(($tag, $name)),+];
        static CATALOG: LazyLock<Vec<Value>> = LazyLock::new(|| vec![
            $(serde_json::from_str(include_str!(concat!("locales/", $tag, ".json"))).unwrap()),+
        ]);
    };
}
languages! {
    "en" => "English", "en-US" => "English (US)", "ar" => "العربية",
    "bg" => "Български", "cs" => "Čeština", "da" => "Dansk", "de" => "Deutsch",
    "es" => "Español", "es-419" => "Español (Latinoamérica)", "fi" => "Suomi",
    "fr" => "Français", "hr" => "Hrvatski", "hu" => "Magyar", "it" => "Italiano",
    "ja" => "日本語", "nl" => "Nederlands", "pl" => "Polski", "pt" => "Português (Portugal)",
    "pt-BR" => "Português (Brasil)", "ro" => "Română", "ru" => "Русский",
    "sk" => "Slovenčina", "sl" => "Slovenščina", "sr" => "Srpski", "sv" => "Svenska",
    "tr" => "Türkçe", "uk" => "Українська",
}

#[cfg(windows)]
fn system() -> String {
    let mut name = [0; 85];
    // SAFETY: the OS writes at most name.len() UTF-16 units including the NUL.
    let length = unsafe { windows::Win32::Globalization::GetUserDefaultLocaleName(&mut name) };
    String::from_utf16_lossy(&name[..(length as usize).saturating_sub(1)])
}

#[cfg(not(windows))]
fn system() -> String {
    std::env::var("LANG").unwrap_or_default()
}

fn resolve(tag: &str) -> usize {
    let tag = tag.split('.').next().unwrap_or("").replace('_', "-");
    let base = tag.split('-').next().unwrap_or("");
    let find = |name| {
        LANGUAGES
            .iter()
            .position(|(id, _)| id.eq_ignore_ascii_case(name))
    };
    find(&tag)
        .or_else(|| {
            if base.eq_ignore_ascii_case("es") && !tag.eq_ignore_ascii_case("es-ES") {
                find("es-419")
            } else {
                find(base)
            }
        })
        .unwrap_or(0)
}

thread_local! {
    static INDEX: Cell<usize> = Cell::new(resolve(&system()));
}

pub fn select(tag: &str) {
    INDEX.set(if tag.is_empty() {
        resolve(&system())
    } else {
        resolve(tag)
    });
}

pub fn valid(tag: &str) -> bool {
    tag.is_empty() || LANGUAGES.iter().any(|(id, _)| tag == *id)
}

pub fn t(key: &str) -> &'static str {
    CATALOG[INDEX.get()][key].as_str().unwrap_or_else(|| {
        debug_assert!(false, "missing translation: {key}");
        ""
    })
}

pub fn panel() -> Value {
    let index = INDEX.get();
    json!({"code": LANGUAGES[index].0, "choices": LANGUAGES, "strings": CATALOG[index]})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn complete_and_safe() {
        assert_eq!(LANGUAGES.len(), 27);
        let english = CATALOG[0].as_object().unwrap();
        for ((tag, _), dictionary) in LANGUAGES.iter().zip(CATALOG.iter()) {
            assert_eq!(
                english.len(),
                dictionary.as_object().unwrap().len(),
                "{tag}"
            );
            for key in english.keys() {
                let text = dictionary[key].as_str().unwrap_or_default();
                assert!(
                    !text.trim().is_empty() && !text.contains(['<', '>', '\n']),
                    "{tag}.{key}"
                );
                if matches!(key.as_str(), "listen" | "viewAlbum") {
                    assert!(text.chars().count() <= 32, "{tag}.{key}");
                }
            }
        }
        assert_eq!(resolve("pt_BR"), resolve("pt-BR"));
        assert_eq!(resolve("es-MX"), resolve("es-419"));
        assert_eq!(resolve("es-ES"), resolve("es"));
        assert_eq!(resolve("fr-CA"), resolve("fr"));
        assert_eq!(resolve("zh"), 0);
    }
}
