//! Stress tests: real replies, randomly damaged, are fed to everything that reads outside
//! data. Whatever a server or phone sends, Ciel may show nothing but must never crash.

use std::{
    fmt::Debug,
    panic::{AssertUnwindSafe, catch_unwind},
};

use fastrand::Rng;
use serde_json::{Value, json};

/// Text made to trip readers: numbers, brackets, colons, other scripts and emoji.
pub(crate) fn junk(rng: &mut Rng) -> String {
    const PIECES: [&str; 24] = [
        "[",
        "]",
        "<",
        ">",
        ":",
        ".",
        "-",
        "0",
        "9",
        "99999999999999999999",
        "-1",
        " ",
        "\n",
        "\u{0}",
        "é",
        "日本",
        "🎵",
        "\u{200d}",
        "&amp;",
        "\"",
        "\\",
        "{",
        "}",
        "feat.",
    ];
    (0..rng.usize(0..24))
        .map(|_| PIECES[rng.usize(..PIECES.len())])
        .collect()
}

/// A value of any kind, as a changed server might answer.
fn odd(rng: &mut Rng) -> Value {
    match rng.u8(..8) {
        0 => Value::Null,
        1 => json!(rng.i64(..)),
        2 => json!(-1),
        3 => json!(rng.f64() * 1e12),
        4 => json!([]),
        5 => json!({}),
        6 => json!(rng.bool()),
        _ => json!(junk(rng)),
    }
}

/// Damages one place in the tree: a node swapped, removed, emptied or shuffled.
pub(crate) fn damage(here: &mut Value, rng: &mut Rng) {
    if rng.u8(..10) < 8 {
        match here {
            Value::Object(map) if !map.is_empty() => {
                let key = map.keys().nth(rng.usize(..map.len())).unwrap().clone();
                return damage(map.get_mut(&key).unwrap(), rng);
            }
            Value::Array(list) if !list.is_empty() => {
                let at = rng.usize(..list.len());
                return damage(&mut list[at], rng);
            }
            _ => {}
        }
    }
    match (rng.u8(..4), &mut *here) {
        (0, Value::Array(list)) => {
            let keep = rng.usize(..=list.len());
            list.truncate(keep);
        }
        (1, Value::Array(list)) => rng.shuffle(list),
        (2, Value::Object(map)) if !map.is_empty() => {
            let key = map.keys().nth(rng.usize(..map.len())).unwrap().clone();
            map.remove(&key);
        }
        _ => *here = odd(rng),
    }
}

/// Text cut short, or with junk put in, as a broken download would be.
pub(crate) fn shake(text: &str, rng: &mut Rng) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out: String = chars.iter().collect();
    for _ in 0..rng.usize(1..6) {
        let mut chars: Vec<char> = out.chars().collect();
        let at = rng.usize(..=chars.len());
        match rng.u8(..3) {
            0 => chars.truncate(at),
            1 => chars.splice(at..at, junk(rng).chars()).for_each(drop),
            _ => {
                let end = rng.usize(at..=chars.len().min(at + 40));
                chars.drain(at..end);
            }
        }
        out = chars.into_iter().collect();
    }
    out
}

/// Runs `read` on each damaged copy; a panic fails with the input that caused it.
#[track_caller]
pub(crate) fn survives<T: Clone + Debug>(
    name: &str,
    original: &T,
    rounds: usize,
    hurt: impl Fn(&mut T, &mut Rng),
    read: impl Fn(&T),
) {
    let mut rng = Rng::with_seed(7);
    for round in 0..rounds {
        let mut copy = original.clone();
        for _ in 0..rng.usize(1..4) {
            hurt(&mut copy, &mut rng);
        }
        if catch_unwind(AssertUnwindSafe(|| read(&copy))).is_err() {
            let shown = format!("{copy:?}");
            let shown: String = shown.chars().take(3000).collect();
            panic!("{name} panicked on round {round}: {shown}");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;

    use flate2::read::GzDecoder;

    use super::*;
    use crate::{connect, links, matching, migration, party, studio, youtube};

    fn reply(name: &str) -> Value {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/innertube/");
        let file = File::open(format!("{folder}{name}.json.gz")).unwrap();
        serde_json::from_reader(GzDecoder::new(file)).unwrap()
    }

    #[test]
    fn youtube_pages_survive_damaged_replies() {
        use youtube::{pages, panel};
        type Reader = (&'static str, fn(&Value));
        let readers: [Reader; 7] = [
            ("browse-album", |v| drop(pages::album("MPREb_x", v))),
            ("browse-artist", |v| drop(pages::artist("UCx", v))),
            ("browse-playlist", |v| {
                drop(pages::playlist("VLx", v));
                drop(pages::more_tracks(v));
            }),
            ("search-all", |v| {
                drop(pages::search(v));
                drop(pages::found_items(v));
                drop(pages::found_tracks(v));
            }),
            ("search-suggestions", |v| drop(pages::suggestions(v))),
            ("next-radio", |v| {
                drop(panel::radio("x", v));
                drop(panel::watched("x", v));
            }),
            ("browse-moods-and-genres", |v| drop(pages::categories(v))),
        ];
        for (name, read) in readers {
            survives(name, &reply(name), 400, damage, read);
        }
        for name in [
            "browse-home",
            "browse-explore",
            "browse-new-releases",
            "search-songs",
            "search-albums",
        ] {
            survives(name, &reply(name), 300, damage, |v| {
                drop(pages::shelves(v));
                drop(pages::next_shelves(v));
                drop(pages::browse(v));
                drop(pages::next_browse(v));
                drop(pages::search(v));
                drop(pages::site_videos(v));
            });
        }
    }

    #[test]
    fn words_from_anyone_are_read_safely() {
        let mut rng = Rng::with_seed(11);
        let samples = [
            "rainy night drive, 90s japanese city pop, no ballads, 40 songs",
            "Song (feat. Someone) [Remastered 2011] - Live at Wembley",
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ&list=RDAMVM",
            "https://listen.ciel.party/join/ABC123?k=x",
            "0.0.0.0 192.168.1.1 255.255.255.0",
        ];
        for sample in samples {
            for _ in 0..3000 {
                let text = shake(sample, &mut rng);
                let other = junk(&mut rng);
                let check = || {
                    drop(studio::parse(&text));
                    drop(matching::normalize(&text));
                    drop(matching::fold(&text));
                    let _ = matching::shares_artist(&text, &other);
                    drop(links::resolve(&text));
                    drop(links::searched(&text));
                    drop(links::public_art(&text));
                    drop(party::read_invite(&text));
                    drop(connect::discovery::read_gateways(&text));
                    let _ = connect::protocol::is_portable(&text);
                    drop(crate::lyrics::lrc::read(&text));
                    drop(crate::lyrics::lrc::read_karaoke(&text));
                    drop(crate::lyrics::lrc::read_plain(&text));
                };
                if catch_unwind(AssertUnwindSafe(check)).is_err() {
                    panic!("panicked on {text:?} / {other:?}");
                }
            }
        }
    }

    #[test]
    fn phone_messages_survive_damage() {
        let messages = [
            json!({"t":"state","state":{"playing":true,"positionMs":5,"track":{"videoId":"dQw4w9WgXcQ","title":"x"}}}),
            json!({"t":"queue","ids":["a","b"],"index":1,"tracks":[{"videoId":"a"}]}),
            json!({"t":"lyrics","id":"dQw4w9WgXcQ","found":true,"source":"lrclib","lines":[{"timeMs":1,"text":"Hi","words":[{"startMs":1,"endMs":2,"text":"Hi","syllables":[{"startChar":0,"endChar":2}]}],"alignment":"end"}]}),
            json!({"t":"addons","addons":[{"url":"https://a.b/c","name":"n","kind":"stream","relayEnabled":true}],"relayVersion":1}),
            json!({"t":"addonRelayResponse","id":"1","status":200,"body":"{}"}),
            json!({"t":"control","action":"seek","positionMs":10}),
        ];
        for message in messages {
            survives("phone message", &message, 2000, damage, |v| {
                if let Ok(connect::protocol::Message::Lyrics { source, lines, .. }) =
                    serde_json::from_value(v.clone())
                {
                    drop(connect::lyrics::found(source.as_deref(), lines));
                }
                let text = serde_json::to_string(v).unwrap();
                drop(serde_json::from_str::<connect::protocol::Message>(&text));
            });
        }
    }

    #[test]
    fn a_damaged_2x_export_is_carried_safely() {
        let mut rng = Rng::with_seed(3);
        let keys = [
            "ciel-theme",
            "ciel-player",
            "ciel-settings",
            "ciel-library",
            "ciel-ui",
            "ciel-lyrics",
        ];
        for _ in 0..3000 {
            let local = keys
                .iter()
                .map(|key| {
                    let mut value = json!({"state": {"volume": 0.5, "crossfadeSec": 4, "liked": ["a"], "theme": "dark"}, "version": 1});
                    damage(&mut value, &mut rng);
                    let text = if rng.bool() { value.to_string() } else { shake(&value.to_string(), &mut rng) };
                    (key.to_string(), text)
                })
                .collect();
            if catch_unwind(|| drop(migration::settings(&local))).is_err() {
                panic!("migration panicked on {local:?}");
            }
        }
    }

    #[test]
    fn a_broken_settings_file_does_not_panic() {
        let folder = std::env::temp_dir().join(format!("ciel-stress-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut rng = Rng::with_seed(5);
        let path = folder.join("settings.json");
        for _ in 0..300 {
            let text = shake(r#"{"theme":"dark","volume":0.5,"list":[1,2,3]}"#, &mut rng);
            std::fs::write(&path, &text).unwrap();
            let opened = catch_unwind(|| {
                crate::store::JsonFile::open(path.clone(), crate::store::Layout::Pretty).is_ok()
            });
            assert!(opened.is_ok(), "JsonFile panicked on {text:?}");
        }
        let _ = std::fs::remove_dir_all(folder);
    }
}
