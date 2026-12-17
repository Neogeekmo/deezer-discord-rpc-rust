use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const SCRIPT: &str = include_str!("player.js");

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Display {
    Deezer,
    Title,
    Artist,
    ArtistTitle,
    #[default]
    TitleArtist,
    Custom,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Song,
    Episode,
    Live,
    Upload,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Link {
    Track,
    Artist,
    Album,
    None,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Presence {
    name: String,
    details: String,
    state: String,
    album: String,
    pub cover: bool,
    clock: bool,
    links: bool,
    first: Link,
    first_label: String,
    second: Link,
    second_label: String,
    uploads: bool,
    podcasts: bool,
    radio: bool,
    exclusions: String,
    pub delay: u8,
}

impl Default for Presence {
    fn default() -> Self {
        Self {
            name: "Deezer".into(),
            details: "{title}".into(),
            state: "{artist}".into(),
            album: "{album}".into(),
            cover: true,
            clock: true,
            links: true,
            first: Link::Track,
            first_label: crate::i18n::t("listen").into(),
            second: Link::None,
            second_label: crate::i18n::t("viewAlbum").into(),
            uploads: true,
            podcasts: true,
            radio: true,
            exclusions: String::new(),
            delay: 0,
        }
    }
}

impl Presence {
    pub fn relocalize(&mut self, old: [&str; 2]) {
        if self.first_label == old[0] {
            self.first_label = crate::i18n::t("listen").into();
        }
        if self.second_label == old[1] {
            self.second_label = crate::i18n::t("viewAlbum").into();
        }
    }
    pub fn valid(&self) -> bool {
        self.delay <= 60
            && self.exclusions.len() <= 1024
            && [&self.name, &self.details, &self.state, &self.album]
                .iter()
                .all(|s| s.len() <= 384 && !s.chars().any(char::is_control))
            && [&self.first_label, &self.second_label]
                .iter()
                .all(|s| s.chars().count() <= 32 && !s.chars().any(char::is_control))
            && !self
                .exclusions
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\r'))
    }
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Track {
    kind: Kind,
    title: String,
    artist: String,
    album: String,
    track_id: String,
    artist_id: String,
    album_id: String,
    cover: String,
    duration: Option<u64>,
    remaining: Option<u64>,
    position_ms: Option<u64>,
    #[serde(default = "playing_default")]
    pub playing: bool,
}
fn playing_default() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq)]
pub struct Activity {
    fields: Value,
    timing: Option<(u64, u64)>,
}

fn clean(value: &str) -> String {
    let mut result = String::new();
    for c in value.trim().chars() {
        if result.len() + c.len_utf8() > 128 {
            break;
        }
        if !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') {
            result.push(c);
        }
    }
    result.trim().to_owned()
}

fn label(value: &str) -> String {
    let mut value = clean(value);
    if value.chars().count() == 1 {
        value.push(' ');
    }
    value
}

fn public_id(value: &str) -> Option<u64> {
    if !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok().filter(|n| *n > 0)
}

impl Track {
    pub fn read(raw: &str) -> Option<Self> {
        if raw.len() > 8192 {
            return None;
        }
        let mut s: Self = serde_json::from_str(raw).ok()?;
        s.title = clean(&s.title);
        s.artist = clean(&s.artist);
        s.album = clean(&s.album);
        if s.title.is_empty() {
            return None;
        }
        s.duration = s
            .duration
            .filter(|d| s.kind != Kind::Live && (1..=86400).contains(d));
        s.remaining = s
            .remaining
            .filter(|left| s.duration.is_some_and(|d| *left <= d));
        s.position_ms = s
            .position_ms
            .filter(|ms| s.duration.is_some_and(|d| *ms <= d * 1000))
            .or_else(|| Some((s.duration? - s.remaining?) * 1000));
        Some(s)
    }

    pub fn example() -> Self {
        Self {
            title: "Nuit claire".into(),
            artist: "Lou Rivage".into(),
            album: "Les heures bleues".into(),
            kind: Kind::Song,
            track_id: "1".into(),
            artist_id: "2".into(),
            album_id: "3".into(),
            cover: String::new(),
            playing: true,
            duration: Some(224),
            remaining: Some(137),
            position_ms: Some(87000),
        }
    }

    pub fn same_song(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.track_id == other.track_id
            && self.artist == other.artist
            && self.title == other.title
    }
    pub fn caption(&self, p: &Presence) -> String {
        self.format(&p.album)
    }

    pub fn bookmark(&self) -> Option<(u64, u64)> {
        Some((self.song_id()?, self.position_ms? / 1000))
    }

    pub fn seek(&self, requested: &str, seconds: u64) -> Option<String> {
        let (id, _) = self.bookmark()?;
        let duration = self.duration?;
        if requested != id.to_string() || seconds > duration {
            return None;
        }
        Some(crate::session::seek_script(
            id,
            seconds.min(duration - 1),
            0,
        ))
    }

    pub fn song_id(&self) -> Option<u64> {
        if self.kind != Kind::Song {
            return None;
        }
        public_id(&self.track_id)
    }

    fn image(&self) -> Option<String> {
        if self.cover.len() != 32 || !self.cover.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let folder = match self.kind {
            Kind::Episode => "talk",
            Kind::Live => "misc",
            _ => "cover",
        };
        Some(format!(
            "https://e-cdns-images.dzcdn.net/images/{folder}/{}/256x256-000000-80-0-0.jpg",
            self.cover
        ))
    }

    fn link(&self, which: Link) -> Option<String> {
        let (path, id) = match which {
            Link::Track if self.kind == Kind::Song => ("track", &self.track_id),
            Link::Track if self.kind == Kind::Episode => ("episode", &self.track_id),
            Link::Artist => ("artist", &self.artist_id),
            Link::Album => ("album", &self.album_id),
            _ => return None,
        };
        Some(format!("https://www.deezer.com/{path}/{}", public_id(id)?))
    }

    pub fn local(&self) -> Value {
        json!({"id":public_id(&self.track_id).map(|id|id.to_string()),"title":self.title,"artist":self.artist,"album":self.album,"cover":self.image(),
            "song":self.song_id().is_some(),
            "duration":self.duration,"position":self.position_ms,"playing":self.playing})
    }

    pub fn allowed(&self, p: &Presence) -> bool {
        let enabled = match self.kind {
            Kind::Live => p.radio,
            Kind::Episode => p.podcasts,
            Kind::Upload => p.uploads,
            Kind::Song => p.uploads || !self.track_id.starts_with('-'),
        };
        enabled
            && (p.exclusions.is_empty() || {
                let haystack =
                    format!("{}\n{}\n{}", self.artist, self.title, self.album).to_lowercase();
                !p.exclusions
                    .lines()
                    .map(str::trim)
                    .any(|s| !s.is_empty() && haystack.contains(&s.to_lowercase()))
            })
    }

    // Expand only tokens in the original template; a track title is never executable markup.
    fn format(&self, template: &str) -> String {
        let mut text = String::new();
        let mut rest = template;
        while let Some((before, after)) = rest.split_once('{') {
            text.push_str(before);
            match after.split_once('}') {
                Some(("titre" | "title", tail)) => {
                    text.push_str(&self.title);
                    rest = tail;
                }
                Some(("artiste" | "artist", tail)) => {
                    text.push_str(&self.artist);
                    rest = tail;
                }
                Some(("album", tail)) => {
                    text.push_str(&self.album);
                    rest = tail;
                }
                _ => {
                    text.push('{');
                    rest = after;
                }
            }
        }
        text.push_str(rest);
        label(&text)
    }

    pub fn activity(&self, display: Display, p: &Presence, now: u64) -> Activity {
        let name = match display {
            Display::Deezer => "Deezer".into(),
            Display::Custom => self.format(&p.name),
            Display::Title => label(&self.title),
            _ if self.artist.is_empty() => label(&self.title),
            Display::Artist => label(&self.artist),
            Display::ArtistTitle => self.format("{artiste} - {titre}"),
            Display::TitleArtist => self.format("{titre} - {artiste}"),
        };
        let details = self.format(&p.details);
        let state = self.format(&p.state);
        let mut fields =
            json!({"type":2, "name": if name.is_empty() {"Deezer"} else {&name}, "instance":false});
        if !details.is_empty() {
            fields["details"] = json!(details);
            if p.links
                && let Some(url) = self.link(Link::Track)
            {
                fields["details_url"] = json!(url);
            }
        }
        if !state.is_empty() {
            fields["state"] = json!(state);
            if p.links
                && let Some(url) = self.link(Link::Artist)
            {
                fields["state_url"] = json!(url);
            }
        }
        if p.cover
            && let Some(image) = self.image()
        {
            let text = self.format(&p.album);
            fields["assets"] = json!({"large_image":image});
            if !text.is_empty() {
                fields["assets"]["large_text"] = json!(text);
            }
            if p.links
                && let Some(url) = self.link(Link::Album)
            {
                fields["assets"]["large_url"] = json!(url);
            }
        }
        let mut buttons = Vec::new();
        for (link, text) in [(p.first, &p.first_label), (p.second, &p.second_label)] {
            let text = clean(text);
            if !text.is_empty()
                && let Some(url) = self.link(link)
            {
                buttons.push(json!({"label":text, "url":url}));
            }
        }
        if !buttons.is_empty() {
            fields["buttons"] = json!(buttons);
        }
        let timing = if p.clock {
            self.duration.zip(self.position_ms).and_then(|(d, ms)| {
                let start = now.checked_sub(ms / 1000)?;
                Some((start, start.checked_add(d)?))
            })
        } else {
            None
        };
        Activity { fields, timing }
    }
}

impl Activity {
    #[cfg(test)]
    pub fn parse(raw: &str, display: Display, now: u64) -> Option<Self> {
        Some(Track::read(raw)?.activity(display, &Presence::default(), now))
    }
    pub fn payload(&self) -> Value {
        let mut data = self.fields.clone();
        if let Some((start, end)) = self.timing {
            data["timestamps"] = json!({"start": start, "end": end});
        }
        data
    }

    pub fn equivalent(&self, other: &Self) -> bool {
        self.fields == other.fields
            && match (self.timing, other.timing) {
                (None, None) => true,
                (Some((a, b)), Some((c, d))) => a.abs_diff(c) <= 2 && b.abs_diff(d) <= 2,
                _ => false,
            }
    }

    pub fn tooltip(&self, artist_first: bool) -> String {
        let title = self.fields["details"].as_str().unwrap_or("").trim();
        match self.fields["state"].as_str().map(str::trim) {
            Some(artist) if artist_first => clean(&format!("{artist} - {title}")),
            Some(artist) => clean(&format!("{title} - {artist}")),
            None => title.into(),
        }
    }
}
