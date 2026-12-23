//! Version 2's test cases, so both versions agree on what counts as the same song.

use super::*;

/// A title, its artist and a length written as "4:07".
type Song<'a> = (&'a str, &'a str, &'a str);

fn song((title, artist, length): Song) -> Recording {
    let parts = length.split(':').map(|part| part.parse::<f64>());
    let seconds = parts.fold(0.0, |total, part| total * 60.0 + part.unwrap_or(0.0));
    Recording {
        title: title.into(),
        artist: artist.into(),
        seconds: (seconds > 0.0).then_some(seconds),
        ..Recording::default()
    }
}

fn same(wanted: Song, found: Song) -> bool {
    song(wanted).score(&song(found)).is_some()
}

#[test]
fn knows_the_same_recording() {
    #[rustfmt::skip]
    let cases = [
        (("Bohemian Rhapsody", "Queen", ""), ("Bohemian Rhapsody (Remastered 2011)", "Queen", "")),
        (("Sunflower (feat. Swae Lee)", "Post Malone", ""), ("Sunflower", "Post Malone, Swae Lee", "")),
        (("Dont Stop Me Now", "Queen", ""), ("Don't Stop Me Now", "QUEEN", "")),
        (("夜 に 駆ける！", "YOASOBI", "4:21"), ("夜に駆ける", "YOASOBI", "4:20")),
        (("좋은날", "IU", ""), ("좋은 날", "IU", "")),
        (("Paniyon Sa (From \"Satyameva Jayate\")", "Atif Aslam", "4:07"), ("Paniyon Sa", "Atif Aslam, Tulsi Kumar", "4:07")),
        (("Paniyon Sa", "Atif Aslam, Tulsi Kumar", ""), ("Paniyon Sa (From \"Satyameva Jayate\")", "Atif Aslam", "")),
        (("Tum Hi Ho Full Song", "Arijit Singh", ""), ("Tum Hi Ho", "Arijit Singh", "")),
        (("Kesariya - Brahmastra | Official Video", "Arijit Singh", ""), ("Kesariya", "Arijit Singh", "")),
        (("Imagine Dragons - Believer", "Imagine Dragons", ""), ("Believer", "Imagine Dragons", "")),
        (("Numb / Encore", "Linkin Park", ""), ("Numb / Encore", "Jay-Z & Linkin Park", "")),
        (("Jhak Maar Ke", "Pritam", "3:53"), ("Jhak Maar Ke", "Neeraj Shridhar", "3:53")),
        (("Creep [Live]", "Radiohead", ""), ("Creep (Live)", "Radiohead", "")),
        (("Africa (Album Version)", "Toto", ""), ("Africa", "Toto", "")),
        (("Clocks (Radio Edit)", "Coldplay", ""), ("Clocks", "Coldplay", "")),
        (("Levitating", "Dua Lipa", "3:23"), ("Levitating", "Dua Lipa", "3:25")),
        (("Clair de Lune", "", ""), ("Clair de Lune", "Debussy", "")),
        (("愛(Love)", "Singer", "2:54"), ("Love", "Singer", "2:53")),
        (("愛", "Singer", "2:54"), ("Love (愛)", "Singer", "2:53")),
        (("Şımarık", "Tarkan", ""), ("Simarik", "Tarkan", "")),
        (("Simarik", "Tarkan", ""), ("Şımarık", "Tarkan", "")),
        (("Nilüfer", "Müslüm Gürses", ""), ("Nilüfer", "Muslum Gurses", "")),
        (("Go Easy (from GTAVI: The Album)", "Zoé", ""), ("Zoe - Go Easy", "Zoe", "")),
    ];
    for (wanted, found) in cases {
        assert!(same(wanted, found), "{wanted:?} is {found:?}");
    }
}

#[test]
fn refuses_other_songs_and_other_takes() {
    #[rustfmt::skip]
    let cases = [
        (("愛", "Artist", ""), ("愛情", "Artist", "")),
        (("봄", "Artist", ""), ("봄날", "Artist", "")),
        (("Bohemian Rhapsody", "Queen", ""), ("The Show Must Go On", "Queen", "")),
        (("Hurt", "Nine Inch Nails", ""), ("Hurt", "Johnny Cash", "")),
        (("Jhak Maar Ke", "Pritam", "3:53"), ("Jhak Maar Ke", "Leo Lz Mix", "4:01")),
        (("Jhak Maar Ke", "Pritam", "3:53"), ("Jhak Maar Ke", "Neeraj Shridhar", "")),
        (("Jhak Maar Ke", "Pritam", ""), ("Jhak Maar Ke", "Neeraj Shridhar", "3:53")),
        (("No One Knows", "Queen", ""), ("No One Knows", "Queens of the Stone Age", "")),
        (("Shape of You", "Ed Sheeran", ""), ("Shape of You (Acoustic)", "Ed Sheeran", "")),
        (("Shape of You (Acoustic)", "Ed Sheeran", ""), ("Shape of You", "Ed Sheeran", "")),
        (("Creep", "Radiohead", ""), ("Creep (Live)", "Radiohead", "")),
        (("Faded (Slowed + Reverb)", "Alan Walker", ""), ("Faded", "Alan Walker", "")),
        (("Apna Bana Le (From \"Bhediya\")", "Arijit Singh", ""), ("Apna Bana Le - Arijit Singh Vocals Only", "Arijit Singh, Sachin-Jigar", "")),
        (("Kesariya", "Arijit Singh", ""), ("Kesariya (Instrumental)", "Arijit Singh", "")),
        (("Levitating", "Dua Lipa", "3:23"), ("Levitating", "Dua Lipa", "1:00:12")),
        (("Clair de Lune", "", ""), ("Reverie", "Debussy", "")),
        (("Song Name (From \"Film Name\")", "Singer", "4:07"), ("Film Name", "Some Artist", "4:07")),
        (("夜に駆ける (Racing Into The Night)", "Singer", "4:20"), ("Night", "Singer", "4:20")),
        (("Şımarık", "Tarkan", ""), ("Kuzu Kuzu", "Tarkan", "")),
    ];
    for (wanted, found) in cases {
        assert!(!same(wanted, found), "{wanted:?} is not {found:?}");
    }
    // Vowel signs make it another word.
    assert_ne!(fold("दिल"), fold("दल"));
}

#[test]
fn picks_the_closest() {
    let best = |wanted: &Recording, found: &[Recording]| {
        let ranked = wanted.ranked(found.iter().collect(), |one| (*one).clone());
        ranked
            .first()
            .map(|one| one.artist.clone() + one.album.as_deref().unwrap_or_default())
    };
    let wanted = song(("Paniyon Sa", "Atif Aslam", "4:07"));
    let long = song(("Paniyon Sa", "Atif Aslam", "4:32"));
    let right = song(("Paniyon Sa", "Atif Aslam, Tulsi Kumar", "4:06"));
    assert_eq!(best(&wanted, &[long, right.clone()]), Some(right.artist));

    // A named artist goes before a length that happens to fit.
    let wanted = song(("Jhak Maar Ke", "Pritam, Neeraj Shridhar", "3:53"));
    let stranger = song(("Jhak Maar Ke", "Some Uploader", "3:53"));
    let named = song(("Jhak Maar Ke", "Neeraj Shridhar", "3:53"));
    assert_eq!(
        best(&wanted, &[stranger, named.clone()]),
        Some(named.artist)
    );

    let on = |album: &str, length| Recording {
        album: Some(album.into()),
        ..song(("Brown Rang", "Honey", length))
    };
    let wanted = on("International Villager", "2:55");
    let found = [
        on("Chaar Ikke", "2:54"),
        on("International Villager", "2:59"),
    ];
    assert_eq!(
        best(&wanted, &found).unwrap(),
        "HoneyInternational Villager"
    );
}

#[test]
fn asks_in_both_scripts() {
    let asked = |title, artist| song((title, artist, "")).queries();
    let kana = ["コイコガレ milet", "コイコガレ", "koikogare"];
    assert_eq!(asked("コイコガレ", "milet"), kana);
    let film = "Paniyon Sa (From \"Satyameva Jayate\")";
    let plain = ["paniyon sa atif aslam", "paniyon sa"];
    assert_eq!(asked(film, "Atif Aslam, Tulsi Kumar"), plain);
    assert!(asked("", "Queen").is_empty());
}
