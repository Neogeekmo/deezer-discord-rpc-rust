use crate::policy;
use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default, deny_unknown_fields)]
pub struct Resume {
    pub page: Option<String>,
    pub id: Option<u64>,
    pub position: u64,
}

// Save only known public Deezer paths, never playback tokens, search terms or auth redirects.
pub fn page(raw: &str) -> Option<String> {
    if !policy::player(raw) {
        return None;
    }
    let url = Url::parse(raw).ok()?;
    let path = url.path().trim_matches('/');
    let parts: Vec<_> = path.split('/').collect();
    let route = match parts.as_slice() {
        [lang, rest @ ..] if lang.len() == 2 && lang.bytes().all(|b| b.is_ascii_lowercase()) => {
            rest
        }
        parts => parts,
    };
    match route {
        [
            "track" | "album" | "playlist" | "artist" | "episode" | "show" | "podcast" | "mix",
            id,
        ] if id.len() <= 19
            && id.bytes().all(|b| b.is_ascii_digit())
            && id.parse::<u64>().ok()? > 0 => {}
        ["music" | "channels" | "explore" | "favorites" | "podcasts"] => (),
        _ => return None,
    }
    Some(format!("https://www.deezer.com/{path}"))
}

impl Resume {
    pub fn validate(&mut self, enabled: bool) {
        if !enabled {
            *self = Self::default();
            return;
        }
        self.page = self.page.as_deref().and_then(page);
        self.id = self.id.filter(|id| *id > 0);
        if self.position > 86400 || self.id.is_none() {
            self.position = 0;
        }
    }
    pub fn track_url(&self) -> Option<String> {
        self.id
            .map(|id| format!("https://www.deezer.com/track/{id}"))
    }
    pub fn start(&self) -> String {
        self.page
            .as_deref()
            .and_then(page)
            .or_else(|| self.track_url())
            .unwrap_or_else(|| policy::START.into())
    }
    pub fn seek(&self, id: u64, pos: u64) -> Option<String> {
        if self.id != Some(id) || self.position < 5 || pos > 3 {
            return None;
        }
        Some(seek_script(id, self.position, 2))
    }
}

// Playback can advance to another song between the last sample and this command.
pub fn seek_script(id: u64, at: u64, end_margin: u64) -> String {
    format!(
        r#"(() => {{
        if(location.origin!=="https://www.deezer.com" || typeof dzPlayer==="undefined" ||
           String(dzPlayer.getSongId())!=="{id}") return;
        const d=dzPlayer.getDuration();
        if(Number.isFinite(d) && {at}<d-{end_margin}) dzPlayer.control?.seek?.({at}/d);
    }})()"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_remembers_public_routes_and_never_authentication_parameters() {
        assert_eq!(
            page("https://www.deezer.com/fr/album/234?foo=bar#test").as_deref(),
            Some("https://www.deezer.com/fr/album/234")
        );
        for url in [
            "https://www.deezer.com/login",
            "https://www.deezer.com/search/private",
            "https://account.deezer.com/album/24",
            "https://other.invalid/fr/album/1",
        ] {
            assert!(page(url).is_none());
        }
    }
    #[test]
    fn restore_never_seeks_another_song_and_opt_out_erases_bookmark() {
        let mut r = Resume {
            page: None,
            id: Some(22),
            position: 45,
        };
        assert!(r.seek(21, 0).is_none() && r.seek(22, 0).is_some() && r.seek(22, 20).is_none());
        r.validate(false);
        assert!(r.id.is_none() && r.position == 0 && r.start() == policy::START);
    }
}
