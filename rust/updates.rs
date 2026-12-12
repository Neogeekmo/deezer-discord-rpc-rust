use crate::{Result, app::Action};
use semver::Version;
use serde::Deserialize;
use std::time::{Duration, Instant};
use tao::event_loop::EventLoopProxy;

const API: &str = "https://api.github.com/repos/Neogeekmo/deezer-discord-rpc-rust/releases/latest";
const INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
}

fn filename(version: &Version) -> String {
    format!("Deezer-Discord-RPC-{version}-x64-Setup.exe")
}

fn candidate(raw: &[u8], current: &str) -> Result<Option<Version>> {
    let release: Release = serde_json::from_slice(raw)?;
    if release.draft || release.prerelease {
        return Ok(None);
    }
    let version = Version::parse(release.tag_name.strip_prefix('v').ok_or("tag")?)?;
    if !version.pre.is_empty() || !version.build.is_empty() || version <= Version::parse(current)? {
        return Ok(None);
    }
    let expected = filename(&version);
    if !release
        .assets
        .iter()
        .any(|a| a.state == "uploaded" && a.name == expected)
    {
        return Err("missing installer".into());
    }
    Ok(Some(version))
}

fn check() -> Result<Option<Version>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(12)))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    let mut response = agent
        .get(API)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "Deezer-Discord-RPC")
        .call()?;
    match response.status().as_u16() {
        404 => Ok(None), // no public stable release yet
        200 => {
            let bytes = response
                .body_mut()
                .with_config()
                .limit(512 * 1024)
                .read_to_vec()?;
            candidate(&bytes, env!("CARGO_PKG_VERSION"))
        }
        _ => Err("unexpected status".into()),
    }
}

#[derive(Default)]
pub struct Updates {
    next: Option<Instant>,
    checking: bool,
    status: &'static str,
    pub available: Option<Version>,
}

impl Updates {
    pub fn deadline(&self, auto: bool) -> Option<Instant> {
        if auto { self.next } else { None }
    }

    pub fn start(&mut self, events: EventLoopProxy<Action>) {
        if self.checking {
            return;
        }
        self.next = Some(Instant::now() + INTERVAL);
        self.checking = true;
        self.status = "checking";
        if std::thread::Builder::new()
            .name("release-check".into())
            .spawn(move || {
                let _ = events.send_event(Action::Checked(check().map_err(|_| ())));
            })
            .is_err()
        {
            self.finish(Err(()));
        }
    }

    pub fn finish(&mut self, result: std::result::Result<Option<Version>, ()>) {
        self.checking = false;
        match result {
            Ok(version) => {
                self.status = if version.is_some() {
                    "available"
                } else {
                    "current"
                };
                self.available = version;
            }
            Err(_) => self.status = "checkFailed",
        }
    }

    pub fn data(&self) -> serde_json::Value {
        serde_json::json!({"status":self.status,"version":self.available.as_ref().map(Version::to_string)})
    }

    // Only the local settings document can request a download. Never use a URL
    // supplied by the API, the player, or an IPC message.
    #[cfg(windows)]
    pub fn download(&self) -> bool {
        use windows::{
            Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
            core::{HSTRING, w},
        };
        let Some(v) = &self.available else {
            return false;
        };
        let url = HSTRING::from(format!(
            "{}/releases/download/v{v}/{}",
            env!("CARGO_PKG_REPOSITORY"),
            filename(v)
        ));
        // SAFETY: the URI and verb are valid UTF-16 for the whole call.
        unsafe { ShellExecuteW(None, w!("open"), &url, None, None, SW_SHOWNORMAL).0 as usize > 32 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    #[ignore = "Checks the public release endpoint without downloading any asset"]
    fn public_release() -> Result<()> {
        check()?;
        Ok(())
    }

    #[test]
    fn disabled_schedule_and_transient_errors() {
        let mut updates = Updates {
            next: Some(Instant::now() + INTERVAL),
            ..Default::default()
        };
        assert!(updates.deadline(false).is_none());
        assert!(updates.deadline(true).unwrap() > Instant::now());
        updates.finish(Ok(Some(Version::new(0, 10, 0))));
        assert_eq!(updates.data()["status"], "available");
        updates.finish(Err(()));
        assert_eq!(updates.data()["status"], "checkFailed");
        assert_eq!(updates.data()["version"], "0.10.0");
        updates.finish(Ok(None));
        assert!(updates.available.is_none());
    }

    #[test]
    fn stable_tags_and_matching_windows_asset_only() {
        let mut release = json!({"tag_name":"v0.10.0","draft":false,"prerelease":false,
            "assets":[{"name":"Deezer-Discord-RPC-0.10.0-x64-Setup.exe","state":"uploaded","browser_download_url":"https://invalid.example/"}]});
        let parse = |r: &serde_json::Value, v| candidate(r.to_string().as_bytes(), v);
        assert_eq!(
            parse(&release, "0.9.9").unwrap().unwrap().to_string(),
            "0.10.0"
        );
        for v in ["0.10.0", "1.0.0"] {
            assert!(parse(&release, v).unwrap().is_none());
        }
        for key in ["draft", "prerelease"] {
            release[key] = json!(true);
            assert!(parse(&release, "0.1.0").unwrap().is_none());
            release[key] = json!(false);
        }
        release["assets"] = json!([]);
        assert!(parse(&release, "0.1.0").is_err());
        for tag in ["v2.0.0-rc.1", "v2.0.0+build"] {
            release["tag_name"] = json!(tag);
            assert!(parse(&release, "0.1.0").unwrap().is_none());
        }
        release["tag_name"] = json!("v1.0.0/../../external");
        assert!(parse(&release, "0.1.0").is_err());
    }
}
