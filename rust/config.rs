use std::{
    fs::{self, File, TryLockError},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::{
    Result,
    player::{Display, Presence},
    session::Resume,
};

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    Deezer,
    #[default]
    Glass,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tooltip {
    #[default]
    Name,
    Version,
    NameVersion,
    ArtistTitle,
    TitleArtist,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LyricsOptions {
    pub karaoke: bool,
    pub lrclib: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub language: String,
    pub theme: Theme,
    pub auto_update: bool,
    // An existing file without a sharing preference stays private.
    #[serde(default)]
    pub share: bool,
    pub block_trackers: bool,
    pub quit_on_close: bool,
    pub display: Display,
    pub tooltip: Tooltip,
    pub presence: Presence,
    pub lyrics: LyricsOptions,
    pub restore: bool,
    pub last: Resume,
    width: u32,
    height: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: String::new(),
            theme: Theme::default(),
            auto_update: true,
            share: true,
            block_trackers: true,
            quit_on_close: false,
            display: Display::default(),
            tooltip: Tooltip::Name,
            presence: Presence::default(),
            lyrics: LyricsOptions {
                karaoke: true,
                lrclib: true,
            },
            restore: false,
            last: Resume::default(),
            width: 1200,
            height: 800,
        }
    }
}

impl Settings {
    pub fn size(&self) -> (u32, u32) {
        (self.width.clamp(740, 7680), self.height.clamp(520, 4320))
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width >= 740 && height >= 520 {
            self.width = width;
            self.height = height;
        }
    }

    fn read(path: &Path) -> Result<Self> {
        let file = match File::open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.into()),
        };
        let mut bytes = Vec::new();
        file.take(8193).read_to_end(&mut bytes)?;
        if bytes.len() <= 8192
            && let Ok(mut settings) = serde_json::from_slice::<Self>(&bytes)
            && settings.presence.valid()
        {
            if !crate::i18n::valid(&settings.language) {
                settings.language.clear();
            }
            settings.last.validate(settings.restore);
            return Ok(settings);
        }
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        fs::rename(path, path.with_extension(format!("invalid-{stamp}")))?;
        // A restart before the next save must not look like a first launch.
        let recovered = Self {
            share: false,
            lyrics: LyricsOptions {
                karaoke: true,
                lrclib: false,
            },
            ..Self::default()
        };
        File::create_new(path)?.write_all(&serde_json::to_vec_pretty(&recovered)?)?;
        Ok(recovered)
    }
}

pub struct Profile {
    _lock: File,
    dir: PathBuf,
    pub settings: Settings,
}

impl Profile {
    pub fn open() -> Result<Self> {
        let dirs = ProjectDirs::from("io", "", "DeezerDiscordRPC-Rust")
            .ok_or(crate::i18n::t("unavailable"))?;
        Self::at(dirs.data_local_dir())
    }

    fn at(dir: &Path) -> Result<Self> {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(dir)?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("app.lock"))?;
        match lock.try_lock() {
            Ok(()) => (),
            Err(TryLockError::WouldBlock) => {
                return Err(crate::i18n::t("running").into());
            }
            Err(TryLockError::Error(e)) => return Err(e.into()),
        }
        Ok(Self {
            _lock: lock,
            dir: dir.to_owned(),
            settings: Settings::read(&dir.join("settings.json"))?,
        })
    }

    pub fn browser_dir(&self) -> PathBuf {
        self.dir.join("webview")
    }

    pub fn update_path(&self) -> PathBuf {
        self.dir.join("update.exe")
    }

    pub fn save(&self) -> Result<()> {
        let data = serde_json::to_vec_pretty(&self.settings)?;
        if data.len() > 8192 {
            return Err(crate::i18n::t("failed").into());
        }
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let tmp = self.dir.join(format!("settings-{stamp}.tmp"));
        let mut file = File::create_new(&tmp)?;
        file.write_all(&data)?;
        file.sync_all()?;
        drop(file);
        fs::rename(tmp, self.dir.join("settings.json"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambiguous_and_invalid_settings_never_grant_sharing() -> Result<()> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let dir = std::env::temp_dir().join(format!("deezer-settings-test-{stamp}"));
        fs::create_dir(&dir)?;
        let path = dir.join("settings.json");
        for data in [
            r#"{"share":true,"share":false}"#.to_owned(),
            r#"{"share":true,"unknown":true}"#.to_owned(),
            r#"{"share":"true"}"#.to_owned(),
            r#"{"share":true,"width":-1}"#.to_owned(),
            r#"{"share":true,"presence":{"delay":61}}"#.to_owned(),
            r#"{"share":true,"presence":{"first":"custom_url"}}"#.to_owned(),
            format!("{}{}", r#"{"share":true}"#, " ".repeat(8192)),
            "{}".to_owned(),
        ] {
            fs::write(&path, data)?;
            let settings = Settings::read(&path)?;
            assert!(!settings.share && settings.block_trackers);
        }
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn existing_preferences_migrate_and_session_opt_out_clears_the_file() -> Result<()> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let dir = std::env::temp_dir().join(format!("deezer-restore-test-{stamp}"));
        fs::create_dir(&dir)?;
        let file = dir.join("settings.json");
        fs::write(
            &file,
            r#"{"share":true,"display":"artist_title","width":900,"height":600}"#,
        )?;
        let mut profile = Profile::at(&dir)?;
        assert!(profile.settings.share && profile.settings.display == Display::ArtistTitle);
        assert!(profile.settings.theme == Theme::Glass);
        profile.settings.theme = Theme::Deezer;
        assert!(profile.settings.lyrics.karaoke && profile.settings.lyrics.lrclib);
        profile.settings.lyrics.karaoke = false;
        profile.settings.lyrics.lrclib = false;
        assert!(!profile.settings.restore && profile.settings.last.id.is_none());
        profile.settings.restore = true;
        profile.settings.presence.delay = 8;
        profile.settings.last = Resume {
            page: Some("https://www.deezer.com/fr/album/231".to_string()),
            id: Some(1234),
            position: 28,
        };
        profile.save()?;
        drop(profile);
        let mut profile = Profile::at(&dir)?;
        assert_eq!(
            profile.settings.last.start(),
            "https://www.deezer.com/fr/album/231"
        );
        assert_eq!(profile.settings.last.position, 28);
        assert!(profile.settings.theme == Theme::Deezer);
        assert_eq!(profile.settings.presence.delay, 8);
        assert!(!profile.settings.lyrics.karaoke && !profile.settings.lyrics.lrclib);
        let crate::panels::Message::Save(edit)=crate::panels::Message::decode(crate::panels::Kind::Settings,
            r#"{"action":"save","value":{"display":"deezer","share":false,"block_trackers":true,"restore":false,"quit_on_close":false,"tooltip":"name","presence":{}}}"#).unwrap() else {panic!()};
        edit.apply(&mut profile.settings);
        profile.save()?;
        drop(profile);
        let raw = fs::read_to_string(&file)?;
        assert!(!raw.contains("1234") && !raw.contains("/album/231"));
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn new_profile_shares_title_then_artist_and_remembers_opt_out() -> Result<()> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let dir = std::env::temp_dir().join(format!("deezer-test-{stamp}"));
        let mut profile = Profile::at(&dir)?;
        assert!(Profile::at(&dir).is_err());
        let settings = &profile.settings;
        assert!(settings.share && settings.block_trackers);
        let activity =
            crate::player::Track::example().activity(settings.display, &settings.presence, 1000);
        assert_eq!(activity.payload()["name"], "Nuit claire - Lou Rivage");
        profile.settings.share = false;
        profile.settings.display = Display::Deezer;
        profile.save()?;
        profile.settings.resize(900, 600);
        profile.save()?;
        drop(profile);
        let reopened = Profile::at(&dir)?;
        assert!(!reopened.settings.share && reopened.settings.display == Display::Deezer);
        assert_eq!(reopened.settings.size(), (900, 600));
        drop(reopened);
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn recovered_profile_stays_private_across_restarts() -> Result<()> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let dir = std::env::temp_dir().join(format!("deezer-recovery-test-{stamp}"));
        fs::create_dir(&dir)?;
        fs::write(dir.join("settings.json"), b"{invalid")?;
        let recovered = Profile::at(&dir)?;
        assert!(!recovered.settings.share);
        assert!(
            fs::read_dir(&dir)?
                .flatten()
                .any(|e| e.file_name().to_string_lossy().contains("invalid-"))
        );
        drop(recovered);
        assert!(!Profile::at(&dir)?.settings.share);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
