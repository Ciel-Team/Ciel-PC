use ciel_core::{christmas, moods::When};

fn on(year: i32, month: u32, day: u32) -> bool {
    christmas::is_on(When {
        year,
        month,
        day,
        weekday: 0,
        hour: 12,
    })
}

#[test]
fn the_season_ends_after_5_january_2027() {
    assert!(on(2026, 12, 24));
    assert!(on(2027, 1, 5));
    assert!(!on(2027, 1, 6));
    assert!(!on(2027, 12, 25));
}
