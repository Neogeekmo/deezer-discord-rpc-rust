use super::*;

fn track() -> Value {
    json!({
        "kind": "song", "title": "Ciel", "artist": "Alice, Bob", "album": "Été",
        "track_id": "42", "artist_id": "73", "album_id": "123",
        "cover": "abcdef0123456789abcdef0123456789", "duration": 120, "remaining": 60,
    })
}

fn parse(data: &Value) -> Activity {
    Activity::parse(&data.to_string(), Display::ArtistTitle, 1000).unwrap()
}

#[test]
fn mini_seek_is_bound_to_the_current_timed_song() {
    let mut t = Track::read(&track().to_string()).unwrap();
    assert!(t.seek("42", 0).is_some());
    assert!(t.seek("42", 120).unwrap().contains("119/d"));
    assert!(t.seek("42", 121).is_none());
    assert!(t.seek("43", 20).is_none());
    assert!(t.seek("42\");", 20).is_none());
    t.kind = Kind::Episode;
    assert!(t.seek("42", 20).is_none());
    t.kind = Kind::Song;
    t.position_ms = None;
    assert!(t.seek("42", 20).is_none());
}

#[test]
fn templates_are_single_pass_and_optional_fields_are_omitted() {
    let mut raw = track();
    raw["title"] = json!("{album}");
    let t = Track::read(&raw.to_string()).unwrap();
    let p = Presence {
        name: "{artiste} / {titre}".into(),
        details: "".into(),
        state: "Disque · {album}".into(),
        cover: false,
        clock: false,
        links: false,
        first: Link::Album,
        first_label: "Album".into(),
        second: Link::Artist,
        second_label: "Artiste".into(),
        ..Default::default()
    };
    let a = t.activity(Display::Custom, &p, 1000).payload();
    assert_eq!(a["name"], "Alice, Bob / {album}");
    assert_eq!(a["state"], "Disque · Été");
    for k in [
        "details",
        "details_url",
        "state_url",
        "assets",
        "timestamps",
    ] {
        assert!(a.get(k).is_none());
    }
    assert_eq!(
        a["buttons"][0],
        json!({"label":"Album","url":"https://www.deezer.com/album/123"})
    );
    assert_eq!(
        a["buttons"][1],
        json!({"label":"Artiste","url":"https://www.deezer.com/artist/73"})
    );
}

#[test]
fn filters_match_each_media_type_and_unicode_keywords() {
    let p = Presence {
        radio: false,
        uploads: false,
        podcasts: false,
        exclusions: "\n hiver \n ÉTÉ\n".into(),
        ..Default::default()
    };
    let mut t = Track::read(&track().to_string()).unwrap();
    assert!(!t.allowed(&p));
    t.album.clear();
    assert!(t.allowed(&p));
    t.track_id = "-1".into();
    assert!(!t.allowed(&p));
    assert!(t.bookmark().is_none());
    for kind in [Kind::Episode, Kind::Live, Kind::Upload] {
        t.kind = kind;
        assert!(!t.allowed(&p));
        assert!(t.bookmark().is_none());
    }
}

#[test]
fn position_must_be_in_range_and_settings_are_bounded() {
    let mut data = track();
    data["playing"] = json!(false);
    data["position_ms"] = json!(65_200);
    let t = Track::read(&data.to_string()).unwrap();
    assert_eq!(t.bookmark(), Some((42, 65)));
    assert!(!t.playing);
    data["position_ms"] = json!(121_000);
    assert_eq!(
        Track::read(&data.to_string()).unwrap().bookmark(),
        Some((42, 60))
    );
    let mut p = Presence {
        delay: 61,
        ..Default::default()
    };
    assert!(!p.valid());
    p.delay = 60;
    assert!(p.valid());
    p.first_label = "x".repeat(33);
    assert!(!p.valid());
}

#[test]
fn track_with_timestamps_and_deezer_links() {
    let activity = parse(&track());
    let data = activity.payload();
    assert_eq!(data["type"], 2);
    assert_eq!(data["name"], "Alice, Bob - Ciel");
    assert_eq!(data["details_url"], "https://www.deezer.com/track/42");
    assert_eq!(data["buttons"][0]["url"], data["details_url"]);
    assert_eq!(data["state_url"], "https://www.deezer.com/artist/73");
    assert_eq!(
        data["assets"]["large_url"],
        "https://www.deezer.com/album/123"
    );
    assert_eq!(data["timestamps"], json!({"start":940, "end":1060}));
    assert_eq!(activity.tooltip(false), "Ciel - Alice, Bob");
}

#[test]
fn restricts_addresses_to_valid_deezer_identifiers() {
    for value in [
        "123?ref=123",
        "001@host",
        "-321",
        "0",
        "11/..",
        "+1",
        "18446744073709551616",
    ] {
        let mut input = track();
        for key in ["track_id", "artist_id", "album_id"] {
            input[key] = json!(value);
        }
        let data = parse(&input).payload();
        for key in ["details_url", "buttons", "state_url"] {
            assert!(data.get(key).is_none());
        }
        assert!(data["assets"].get("large_url").is_none());
    }
    let mut input = track();
    input["cover"] = json!("https://example.net/image.jpg");
    assert!(parse(&input).payload().get("assets").is_none());
}

#[test]
fn episodes_livestreams_and_private_files() {
    let mut data = track();
    data["kind"] = json!("episode");
    let episode = parse(&data).payload();
    assert_eq!(episode["details_url"], "https://www.deezer.com/episode/42");
    assert!(
        episode["assets"]["large_image"]
            .as_str()
            .unwrap()
            .contains("/talk/")
    );
    data["kind"] = json!("live");
    let live = parse(&data).payload();
    assert!(live.get("timestamps").is_none() && live.get("buttons").is_none());
    data["kind"] = json!("upload");
    assert!(parse(&data).payload().get("buttons").is_none());
}

#[test]
fn ignores_rounding_but_updates_on_seek_and_metadata_changes() {
    let original = parse(&track());
    let mut sample = track();
    sample["remaining"] = json!(59);
    assert!(parse(&sample).equivalent(&original));
    sample["remaining"] = json!(12);
    assert!(!parse(&sample).equivalent(&original));
    sample["remaining"] = json!(61);
    sample["album"] = json!("Hiver");
    assert!(!parse(&sample).equivalent(&original));
    sample["remaining"] = json!(123);
    assert!(parse(&sample).payload().get("timestamps").is_none());
}

#[test]
fn generated_metadata_stays_bounded_and_links_use_only_valid_public_ids() {
    let alphabet = [
        '0', '1', '9', '/', ':', '@', '%', ' ', '.', 'é', '🎶', '\u{202e}', '\n', '?', '+', '\0',
    ];
    let mut sample = track();
    for a in alphabet {
        for b in alphabet {
            for c in alphabet {
                let id = String::from_iter([a, b, c]);
                sample["title"] = json!(format!("Titre {}", id.repeat(55)));
                sample["track_id"] = json!(id);
                let payload = parse(&sample).payload();
                let title = payload["details"].as_str().unwrap();
                assert!(title.len() <= 128 && !title.chars().any(char::is_control));
                let expected = id.chars().all(|c| c.is_ascii_digit()) && id != "000";
                assert_eq!(payload.get("details_url").is_some(), expected);
                assert_eq!(payload.get("buttons").is_some(), expected);
                if expected {
                    let number = id.parse::<u64>().unwrap();
                    assert_eq!(
                        payload["buttons"][0]["url"],
                        format!("https://www.deezer.com/track/{number}")
                    );
                }
            }
        }
    }
}

#[test]
fn discards_malformed_or_oversized_samples_and_cleans_labels() {
    for value in ["null", "[]", "true", "{}", "bad", &" ".repeat(8193)] {
        assert!(Activity::parse(value, Display::Title, 0).is_none());
    }
    for (field, invalid) in [
        ("title", json!("\u{202e}\n")),
        ("title", json!(1)),
        ("kind", json!("ad")),
        ("duration", json!(-1)),
        ("url", json!("https://example.org")),
    ] {
        let mut sample = track();
        sample[field] = invalid;
        assert!(Activity::parse(&sample.to_string(), Display::Title, 1000).is_none());
    }
    let mut sample = track();
    sample["title"] = json!("🎶".repeat(90));
    sample["artist"] = json!("A\n\u{202e}");
    let payload = parse(&sample).payload();
    assert_eq!(payload["details"].as_str().unwrap().len(), 128);
    assert_eq!(payload["state"], "A ");
}
