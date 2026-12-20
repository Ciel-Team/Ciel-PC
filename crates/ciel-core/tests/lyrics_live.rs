//! Asks every real provider for one well-known song. Run by hand:
//! cargo test -p ciel-core --test lyrics_live -- --ignored --nocapture

use std::sync::Arc;

use ciel_core::{
    lyrics::{Change, Finder, Query, Source, change},
    youtube::YouTube,
};

#[test]
#[ignore = "uses the internet"]
fn every_provider_answers() {
    let youtube = YouTube::connect().unwrap();
    let track = youtube
        .search_songs("Radiohead Let Down")
        .unwrap()
        .remove(0);
    let query = Query::new(&track);
    println!("{query:?}");
    for source in Source::ALL {
        let finder = Finder::default();
        let found = finder.find(
            Some(&youtube),
            query.clone(),
            vec![source],
            false,
            Arc::new(|_, _| {}),
        );
        let about = found.map(|f| (f.lines.len(), f.by_words(), f.timed()));
        println!("{:<22} lines, words, timed: {about:?}", source.about().0);
    }
    println!("{:?}", change(&["Hola".into()], Change::Translate));
}
