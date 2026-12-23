//! Tests with damaged replies from the word-timed providers.

use super::*;
use crate::stress::{damage, shake, survives};

fn sample(name: &str) -> String {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/lyrics/");
    std::fs::read_to_string(format!("{folder}{name}")).unwrap()
}

#[test]
fn word_timed_readers_survive_damage() {
    let ttml = sample("lrc-red-document.ttml");
    survives(
        "ttml",
        &ttml,
        3000,
        |t, rng| *t = shake(t, rng),
        |t| drop(ttml::read(t)),
    );
    for name in ["betterlyrics.json", "betterlyrics-portato.json"] {
        let text = sample(name);
        survives(
            name,
            &text,
            1500,
            |t, rng| *t = shake(t, rng),
            |t| drop(envelope::open(t)),
        );
        let value: Value = serde_json::from_str(&text).unwrap();
        survives(name, &value, 1500, damage, |v| {
            drop(envelope::open(&v.to_string()))
        });
    }
    let unison: Value = serde_json::from_str(&sample("unison.json")).unwrap();
    survives("unison", &unison, 2000, damage, |v| drop(read_unison(v)));
    let plus: Value =
        serde_json::from_str(&sample("lyricsplus-lyricsplus.prjktla.my.id.json")).unwrap();
    survives("lyricsplus", &plus, 2000, damage, |v| {
        if let Ok(plus) = serde_json::from_value(v.clone()) {
            drop(read_plus(plus));
        }
    });
    let hits: Value = serde_json::from_str(&sample("lrc-red-search.json")).unwrap();
    let query = Query {
        title: "Let Down".into(),
        artist: "Radiohead".into(),
        seconds: 299.0,
        ..Query::default()
    };
    survives("lrc.red search", &hits, 2000, damage, |v| {
        if let Ok(hits) = serde_json::from_value::<Vec<Hit>>(v["hits"].clone()) {
            drop(best(hits, &query));
        }
    });
}
