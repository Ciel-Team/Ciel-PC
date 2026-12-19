use ciel_core::{
    model::{Item, Kind, Layout, Shelf},
    moods::{self, When},
};

fn at(year: i32, month: u32, day: u32, weekday: u32, hour: u32) -> When {
    When {
        year,
        month,
        day,
        weekday,
        hour,
    }
}

fn ids(now: When, activity: &str) -> Vec<&'static str> {
    moods::suggested(now, activity)
        .iter()
        .map(|mood| mood.id)
        .collect()
}

#[test]
fn days_are_counted_as_javascript_counts_them() {
    assert_eq!(at(1970, 1, 1, 4, 0).day_number(), 0);
    assert_eq!(at(2026, 12, 19, 6, 0).day_number(), 20806);
    assert_eq!(at(1999, 2, 28, 0, 0).day_number(), 10650);
    assert_eq!(at(2000, 3, 1, 3, 0).day_number(), 11017);
}

#[test]
fn seven_moods_for_the_hour_and_none_out_of_season() {
    // A Tuesday night in March: no weekend, holiday or summer.
    let night = ids(at(2027, 3, 9, 2, 1), "Automatic");
    assert_eq!(night.len(), 7);
    let hour = [
        "SLEEP",
        "AFTER_HOURS",
        "ALONE_TIME",
        "FEELING_BLUE",
        "RELAX",
    ];
    assert!(night[..5].iter().all(|id| hour.contains(id)));
    assert!(
        !night
            .iter()
            .any(|id| ["WEEKEND", "HOLIDAY", "SUMMERTIME"].contains(id))
    );
}

#[test]
fn the_activity_and_the_day_come_first() {
    let workout = ids(at(2027, 3, 9, 2, 10), "Working out");
    assert_eq!(workout[..3], ["FITNESS", "MOTIVATION", "ENERGY"]);
    // A Saturday afternoon in the holidays.
    let saturday = ids(at(2026, 12, 26, 6, 14), "Automatic");
    assert_eq!(saturday[..2], ["WEEKEND", "HOLIDAY"]);
    assert_eq!(ids(at(2026, 12, 26, 6, 14), "SLEEP")[0], "SLEEP");
}

#[test]
fn a_mood_plays_from_the_shelf_that_suits_it_best() {
    let list = |id: &str| Item {
        kind: Kind::Playlist,
        id: id.into(),
        title: id.into(),
        subtitle: String::new(),
        artists: Vec::new(),
        album: None,
        thumbnail: None,
        wide: false,
        duration_sec: None,
        explicit: false,
    };
    let shelf = |title: &str, items| Shelf {
        title: title.into(),
        strapline: None,
        layout: Layout::Square,
        items,
        see_all: None,
    };
    let shelves = [
        shelf("Popular", vec![list("VLpopular")]),
        shelf("Sad songs", vec![list("MPREb_album"), list("VLsad")]),
    ];
    let blue = moods::mood("FEELING_BLUE").unwrap();
    let chosen: Vec<_> = moods::playlists(&shelves, blue)
        .iter()
        .map(|i| &i.id)
        .collect();
    assert_eq!(chosen, ["VLsad"]);
    let energy = moods::mood("ENERGY").unwrap();
    assert_eq!(moods::playlists(&shelves, energy)[0].id, "VLpopular");
}
