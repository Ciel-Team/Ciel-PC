//! Asks the real YouTube Music, signed out. Not part of the usual checks, since it needs
//! the internet: `cargo test -p ciel-core --test youtube_live -- --ignored --nocapture`

use ciel_core::{
    moods,
    youtube::{Library, YouTube},
};

#[test]
#[ignore = "needs the internet"]
fn every_page_answers() {
    let youtube = YouTube::connect().unwrap();
    let countries = ["US".to_owned(), "JP".to_owned()];

    let home = youtube.home(&countries).unwrap();
    assert!(home.shelves.len() > 1 && home.has_more());
    assert!(!youtube.more_home(&home).unwrap().shelves.is_empty());
    assert!(!youtube.explore(&countries).unwrap().shelves.is_empty());
    assert!(!youtube.new_releases(&countries).unwrap().shelves.is_empty());

    let moods = youtube.categories().unwrap();
    let mood = youtube.browse(&moods[0].categories[0].link).unwrap().data;
    assert!(!mood.shelves.is_empty() || !mood.grid.is_empty());

    let found = youtube.search("radiohead").unwrap();
    assert!(!found.top.is_empty() && !found.albums.is_empty());
    assert!(!youtube.suggestions("radio").unwrap().queries.is_empty());
    assert!(youtube.search_songs("radiohead creep").unwrap().len() > 5);
    assert!(youtube.search_videos("radiohead creep").unwrap().len() > 5);
    assert!(
        youtube
            .search_site("radiohead let down live")
            .unwrap()
            .len()
            > 5
    );

    let album = youtube.album(&found.albums[0].id).unwrap();
    assert!(!album.tracks.is_empty() && !album.artists.is_empty());
    let artist = youtube.artist("UCr_iyUANcn9OX_yy9piYoLw").unwrap();
    assert_eq!(
        (artist.name.as_str(), artist.top_songs.len()),
        ("Radiohead", 20)
    );

    // A list long enough to come in parts.
    let songs = artist.top_songs_see_all.unwrap();
    let playlist = youtube.playlist(&songs.browse_id).unwrap();
    assert!(playlist.data.tracks.len() >= 100);
    let more = youtube.more_tracks(&playlist.next.unwrap()).unwrap().data;
    assert!(!more.is_empty() && more[0] != playlist.data.tracks[0]);

    let song = &artist.top_songs[0];
    let radio = youtube.radio(&song.video_id).unwrap();
    assert!(radio.candidates.len() > 20 && !radio.seed_is_video);
    let stream = youtube.stream(&song.video_id).unwrap();
    assert!(stream.seconds > 60.0 && stream.bytes > 1_000_000);

    let linked = youtube.links(&song.video_id).unwrap();
    assert!(linked.album.is_some() && linked.artists[0].id.is_some());
    let info = youtube.info(song);
    println!("{info:?}");
    assert!(!info.partial && info.views.is_some() && info.released.is_some());
    let named = youtube.artist_named("björk").unwrap().unwrap();
    assert!(named.starts_with("UC"));

    let chart = youtube.chart("US").unwrap();
    let found = chart
        .iter()
        .take(5)
        .filter_map(|song| youtube.chart_track(song).unwrap());
    let found = found.count();
    println!("{found} of 5 chart songs found");
    assert!(chart.len() > 20 && found > 2);
    let chill = moods::MOODS.iter().find(|mood| mood.title == "Chill");
    assert!(moods::mix(&youtube, chill.unwrap()).unwrap().len() > 20);
    // Two feed countries mix both, each from its own playlists.
    ciel_core::choices::set_feed_countries(vec!["IN".into(), "US".into()]);
    let both = moods::mix(&youtube, chill.unwrap());
    ciel_core::choices::set_feed_countries(Vec::new());
    assert!(both.unwrap().len() > 20);

    // Signed out, the library is empty rather than a fault.
    assert!(
        youtube
            .library(Library::Albums)
            .unwrap()
            .data
            .grid
            .is_empty()
    );
    assert!(youtube.set_like(&song.video_id, Some(true)).is_err());
}

/// A list of 20 songs from version 2's debug page.
const SONGS: [&str; 20] = [
    "ZEcqHA7dbwM",
    "xUNqsfFUwhY",
    "h4R4aSIAG0A",
    "BSTsnWoslP4",
    "7CTJcHjkq0E",
    "ZVgHPSyEIqk",
    "J7p4bzqLvCw",
    "3YgtjHZyCIQ",
    "kIft-LUHHVA",
    "NJAv_7lHUIU",
    "FM2ykrYbzqg",
    "HaEYUJ2aRHs",
    "juRFjpB5Ppg",
    "RHR0tKRxiyY",
    "gI7hyn18Xn8",
    "4wOLVrGHiIU",
    "H4RELGc9su8",
    "Y3SKjM_2M5k",
    "Tq92D6wQ1mg",
    "HtVdAasjOgU",
];

#[test]
#[ignore = "needs the internet"]
fn every_song_plays_or_says_why_not() {
    let youtube = YouTube::connect().unwrap();
    let mut plays = 0;
    for id in SONGS {
        match youtube.stream(id) {
            Ok(_) => plays += 1,
            Err(refusal) => {
                println!("{id}: {refusal}");
                assert!(refusal.reason.contains("age-restricted"), "{refusal}");
            }
        }
    }
    println!("{plays} of {} play", SONGS.len());
    assert!(plays >= 15);
}

#[test]
#[ignore = "needs the internet"]
fn a_music_video_has_a_picture() {
    let youtube = YouTube::connect().unwrap();
    // Radiohead, "Creep", the music video.
    let video = youtube.video("XFkzRNyygfk", 720).unwrap();
    assert!(video.bytes > 1_000_000 && video.seconds > 60.0);
    let heights = youtube.video_heights("XFkzRNyygfk");
    println!("heights: {heights:?}");
    assert!(heights.contains(&360));
    // A smaller choice is a smaller file.
    let small = youtube.video("XFkzRNyygfk", 360).unwrap();
    assert!(small.bytes < video.bytes);
}

#[test]
#[ignore = "needs the internet"]
fn artists_can_be_picked() {
    let youtube = YouTube::connect().unwrap();
    let top = youtube.top_artists().unwrap();
    let found = youtube.search_artists("Daft Punk").unwrap();
    println!(
        "top {}: {:?}",
        top.len(),
        top.iter()
            .take(5)
            .map(|a| (&a.title, &a.id, a.thumbnail.is_some()))
            .collect::<Vec<_>>()
    );
    println!(
        "found {}: {:?}",
        found.len(),
        found
            .iter()
            .take(3)
            .map(|a| (&a.title, &a.id))
            .collect::<Vec<_>>()
    );
    assert!(top.len() >= 10, "the charts list artists");
    assert!(
        found
            .first()
            .is_some_and(|artist| artist.title == "Daft Punk" && artist.id.starts_with("UC"))
    );
}

#[test]
#[ignore = "needs the internet"]
fn studio_makes_a_playlist() {
    use ciel_core::studio;
    let youtube = YouTube::connect().unwrap();
    let brief = studio::parse(
        "20 songs for a rainy late-night drive, alternative r&b and uk garage, start mellow and build",
    );
    let started = std::time::Instant::now();
    let progress = |p: studio::Progress| {
        println!(
            "searched {} of {}, {} found",
            p.searched, p.searches, p.found
        )
    };
    let draft = studio::generate(
        &youtube,
        &brief,
        &studio::Taste::default(),
        None,
        &[],
        &Default::default(),
        &progress,
    );
    println!("{} songs in {:?}", draft.len(), started.elapsed());
    for d in draft.iter().take(8) {
        println!(
            "  {:.2} {} – {} ({})",
            d.score,
            d.track.title,
            d.track.artist_line(),
            d.reasons.join("; ")
        );
    }
    assert!(draft.len() >= 15, "{}", draft.len());
}

#[test]
#[ignore = "needs the internet"]
fn the_christmas_mix_has_songs() {
    let youtube = YouTube::connect().unwrap();
    let tracks = ciel_core::christmas::mix(&youtube).unwrap();
    for track in tracks.iter().take(5) {
        println!("{track:?}");
    }
    assert!(tracks.len() > 10, "{}", tracks.len());
}
