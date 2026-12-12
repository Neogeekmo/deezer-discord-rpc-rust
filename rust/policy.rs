use url::Url;

pub const START: &str = "https://account.deezer.com/login/";

fn origin(raw: &str) -> Option<Url> {
    if raw
        .chars()
        .any(|c| c.is_control() || c == '\\' || c.is_whitespace())
    {
        return None;
    }
    // URL parsers can repair a missing separator or collapse empty userinfo.
    // Require the literal authority to agree with the parsed host.
    let (scheme, tail) = raw.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let authority = tail.split(['/', '?', '#']).next()?;
    let host = authority.strip_suffix(":443").unwrap_or(authority);
    let url = Url::parse(raw).ok()?;
    host.eq_ignore_ascii_case(url.domain()?).then_some(url)
}

pub fn navigation(raw: &str) -> bool {
    origin(raw).is_some_and(|url| {
        matches!(
            url.domain(),
            Some("deezer.com" | "www.deezer.com" | "account.deezer.com" | "connect.deezer.com")
        )
    })
}

pub fn player(raw: &str) -> bool {
    origin(raw).is_some_and(|url| url.domain() == Some("www.deezer.com"))
}

#[cfg(any(windows, test))]
pub fn block_reason(raw: &str, trackers: bool) -> Option<(String, crate::privacy::Reason)> {
    use crate::privacy::Reason;
    let unknown = || Some(("Adresse masquée".into(), Reason::Security));
    const TRACKERS: &[&str] = &[
        "doubleclick.net",
        "google-analytics.com",
        "googlesyndication.com",
        "googletagmanager.com",
        "sentry.io",
        "sentry-cdn.com",
    ];
    let Ok(url) = Url::parse(raw) else {
        return unknown();
    };
    if matches!(url.scheme(), "data" | "blob" | "about") {
        return None;
    }
    let Some(domain) = url.domain() else {
        return unknown();
    };
    let domain = domain.trim_end_matches('.');
    let block = |reason| Some((domain.chars().take(180).collect(), reason));
    if !matches!(url.scheme(), "https" | "wss")
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return block(Reason::Security);
    }
    let matches = |suffix: &&str| {
        domain == *suffix
            || domain
                .strip_suffix(*suffix)
                .is_some_and(|prefix| prefix.ends_with('.'))
    };
    if !domain.contains('.')
        || [
            "github.com",
            "githubusercontent.com",
            "github.io",
            "localhost",
            "local",
            "internal",
            "home.arpa",
        ]
        .iter()
        .any(matches)
    {
        return block(Reason::Security);
    }
    if trackers && TRACKERS.iter().any(matches) {
        return block(Reason::Tracker);
    }
    if domain == "www.deezer.com"
        && url.path() == "/ajax/gw-light.php"
        && url
            .query_pairs()
            .any(|(key, value)| key == "method" && value == "deezer.adConfig")
    {
        return block(Reason::Ad);
    }
    None
}

#[cfg(test)]
fn block_resource(raw: &str, trackers: bool) -> bool {
    block_reason(raw, trackers).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_deezer_can_navigate_and_only_the_player_can_be_polled() {
        assert!(navigation(START));
        assert!(!player(START));
        assert!(player("https://WWW.DEEZER.COM:443/fr/track/1"));
        for url in [
            "http://www.deezer.com",
            "https://www.deezer.com:8443",
            "https://www.deezer.com.example.org",
            "https://www.deezer.com@other.org",
            "https://u:p@www.deezer.com",
            "https://other.deezer.com",
            "file:///test",
            "https://www.deezer.com\\@other.org",
            "javascript:void(0)",
            "data:text/html,test",
            "https://www.deezer.com./",
            "discord://open",
            "https://github.com",
        ] {
            assert!(!navigation(url) && !player(url), "{url}");
        }
    }

    #[test]
    fn navigation_requires_an_explicit_unambiguous_https_authority() {
        for value in [
            "https:www.deezer.com",
            "https:///www.deezer.com",
            "https://@www.deezer.com",
            "https://www.deezer.com:",
        ] {
            assert!(!navigation(value) && !player(value));
        }
    }

    #[test]
    fn local_search_names_stay_blocked_when_tracker_filter_is_off() {
        for value in [
            "https://printer/",
            "https://device.home.arpa/",
            "https://intranet.internal/",
        ] {
            assert!(block_resource(value, false));
        }
    }

    #[test]
    fn disabling_tracker_filter_does_not_authorize_updates_or_local_requests() {
        for url in [
            "https://api.github.com/repos/a/releases/latest",
            "https://github.com/a",
            "https://raw.githubusercontent.com/a",
            "https://cdn.github.com./a",
            "https://localhost/",
            "https://127.0.0.1/",
            "http://www.deezer.com",
            "https://www.deezer.com/ajax/gw-light.php?method=deezer.adConfig",
        ] {
            assert!(block_resource(url, false), "{url}");
        }
        let tracker = "https://foo.google-analytics.com/collect";
        assert!(block_resource(tracker, true));
        assert!(!block_resource(tracker, false));
        assert!(!block_resource("https://notgoogle-analytics.com/foo", true));
        assert!(!block_resource(
            "https://e-cdns-images.dzcdn.net/images/",
            true
        ));
    }
}
