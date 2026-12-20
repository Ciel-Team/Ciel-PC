//! The tray's tooltip.

use super::*;

#[test]
fn the_tray_names_the_song_and_cuts_long_ones() {
    assert_eq!(tip("", ""), "Ciel");
    assert_eq!(tip("Halo", "Beyoncé"), "Halo — Beyoncé • Ciel");
    assert_eq!(tip("Halo", ""), "Halo • Ciel");
    let long = tip(&"é".repeat(200), "");
    assert_eq!(long, format!("{}… • Ciel", "é".repeat(96)));
}
