//! Each mood's line drawing, as today's LiveMoodArt draws it.
//!
//! shortcut: the drawings hold still; today's sway, pulse and spin come with phase 5's motion.

use std::{f64::consts::PI, fmt::Write};

use ciel_core::moods::Mood;

const HEART: &str = "M50 92 L12 43 C-7 14 27 -8 50 23 C73 -8 107 14 88 43 Z";
const SPARKLE: &str = "M50 6 Q55 45 94 50 Q55 55 50 94 Q45 55 6 50 Q45 45 50 6 Z";
const BOLT: &str = "M49 12 H89 L53 51 H88 L11 90 L41 61 H10 Z";

/// A path through the points, closed if asked.
fn path(points: impl Iterator<Item = (f64, f64)>, close: bool) -> String {
    let mut d = String::new();
    for (i, (x, y)) in points.enumerate() {
        let _ = write!(d, "{}{x:.2} {y:.2} ", if i == 0 { 'M' } else { 'L' });
    }
    if close {
        d.push('Z');
    }
    format!(r#"<path d="{d}"/>"#)
}

fn star(x: f64, y: f64, r: f64) -> String {
    path(
        (0..10).map(|i| {
            let a = f64::from(i) * PI / 5.0 - PI / 2.0;
            let d = if i % 2 == 1 { r * 0.45 } else { r };
            (x + d * a.cos(), y + d * a.sin())
        }),
        true,
    )
}

fn rays(count: u32, inner: f64, outer: f64, start: f64, span: f64) -> String {
    (0..count)
        .map(|i| {
            let a = (start + (f64::from(i) + 0.5) * span / f64::from(count)) * PI / 180.0;
            let (c, s) = (a.cos(), a.sin());
            let (x1, y1, x2, y2) = (
                50.0 + inner * c,
                50.0 + inner * s,
                50.0 + outer * c,
                50.0 + outer * s,
            );
            format!(r#"<line x1="{x1:.2}" y1="{y1:.2}" x2="{x2:.2}" y2="{y2:.2}"/>"#)
        })
        .collect()
}

fn emblem(id: &str) -> String {
    let each = |values: &[f64], draw: &dyn Fn(f64) -> String| {
        values.iter().map(|v| draw(*v)).collect::<String>()
    };
    match id {
        "ENERGY" => format!(r#"<path d="{BOLT}"/>"#),
        "RELAX" => each(&[0.0, 1.0, 2.0], &|i| {
            let (y, rx, ry) = (20.0 + 30.0 * i, 18.0 + i * 9.0, 9.0 + i * 5.0);
            format!(r#"<ellipse cx="50" cy="{y}" rx="{rx}" ry="{ry}"/>"#)
        }),
        "FEELING_BLUE" => path(
            (0..=240).map(|i| {
                let t = f64::from(i) / 240.0;
                let a = PI + t * PI * 11.0;
                (50.0 + 38.0 * (1.0 - 0.72 * t) * a.cos(), 10.0 + 78.0 * t + 7.5 * (1.0 - 0.55 * t) * a.sin())
            }),
            false,
        ),
        "FEEL_GOOD" => format!(r#"<path d="{SPARKLE}"/>"#),
        "FOCUS" => each(&[12.0, 24.0, 36.0, 48.0], &|r| format!(r#"<circle cx="50" cy="50" r="{r}"/>"#)),
        "HEARTBREAK" => format!(r#"<path d="{HEART}" stroke-dasharray="8 6"/>"#),
        "LOVE" => format!(r#"<path d="{HEART}"/>"#),
        "AFTER_HOURS" => concat!(
            r#"<path d="M62 15 A34 34 0 1 0 77 72 A30 30 0 0 1 62 15Z"/>"#,
            r#"<path d="M80 14 Q82 21 88 23 Q82 25 80 32 Q78 25 72 23 Q78 21 80 14Z"/>"#,
            r#"<path d="M86 52 l3 6 6 3 -6 3 -3 6 -3 -6 -6 -3 6 -3Z M68 79 l3 4 4 3 -4 2 -3 5 -3 -5 -4 -2 4 -3Z"/>"#
        )
        .into(),
        "ALONE_TIME" => each(&[0.25, 0.5, 0.75, 1.0], &|t| {
            format!(r#"<ellipse cx="50" cy="55" rx="{}" ry="{}"/>"#, 45.0 * t, 19.0 * t)
        }),
        "CHILL" => each(&[32.0, 50.0, 68.0], &|y| {
            format!(r#"<path d="M0 {y} Q8 {} 17 {y} T34 {y} T51 {y} T68 {y} T85 {y} T102 {y}"/>"#, y - 10.0)
        }),
        "COMMUTING" => concat!(
            r#"<path d="M6 95 L44 14 H56 L94 95 M15 14 H85"/>"#,
            r#"<path stroke-dasharray="5 7" d="M50 19 V95"/>"#
        )
        .into(),
        "EATING_COOKING" => {
            let steam = each(&[36.0, 50.0, 64.0], &|x| format!(r#"<path d="M{x} 49 q-7 -7 0 -14 t0 -14"/>"#));
            format!(r#"<path d="M12 60 A38 35 0 0 0 88 60 M5 60 H95"/>{steam}"#)
        }
        "EVENING" => r#"<path d="M24 62 A26 26 0 0 1 76 62"/><path d="M4 62 H96 M20 73 H80 M36 84 H64"/>"#.into(),
        "FITNESS" => concat!(
            r#"<path opacity=".3" d="M0 55 H28 L36 42 L44 76 L52 18 L60 84 L67 55 H100"/>"#,
            r#"<path d="M0 55 H28 L36 42 L44 76 L52 18 L60 84 L67 55 H100"/>"#
        )
        .into(),
        "GAMING" => each(&[90.0, 62.0, 34.0], &|s| {
            let at = (100.0 - s) / 2.0;
            format!(r#"<rect x="{at}" y="{at}" width="{s}" height="{s}"/>"#)
        }),
        "HOME" => concat!(
            r#"<path d="M6 50 L50 10 L94 50 H82 V92 H18 V50 Z M41 92 V66 H59 V92"/>"#,
            r#"<rect x="27" y="56" width="10" height="10"/>"#
        )
        .into(),
        "MORNING" => format!(
            r#"<path d="M30 70 A20 20 0 0 1 70 70"/>{}<path d="M4 72 H96"/>"#,
            rays(9, 28.0, 38.0, 180.0, 180.0)
        ),
        "MOTIVATION" => each(&[25.0, 46.0, 67.0], &|y| {
            format!(r#"<path d="M22 {} L50 {y} L78 {}"/>"#, y + 14.0, y + 14.0)
        }),
        "OUTDOORS" => r#"<path d="M2 86 L36 36 L55 62 L70 44 L98 86 Z"/><circle cx="78" cy="20" r="9"/>"#.into(),
        "PARTY" => [(24.0, 24.0, 14.0), (72.0, 18.0, 11.0), (52.0, 50.0, 17.0), (20.0, 72.0, 10.0), (80.0, 66.0, 13.0), (56.0, 88.0, 8.0)]
            .iter()
            .map(|(x, y, r)| star(*x, *y, *r))
            .collect(),
        "SLEEP" => format!(r#"<path d="M12 43 A38 23 0 0 0 88 43"/>{}"#, rays(5, 35.0, 44.0, 30.0, 120.0)),
        "SOCIAL" => r#"<circle cx="36" cy="50" r="27"/><circle cx="64" cy="50" r="27"/>"#.into(),
        "SPORTS" => {
            r#"<circle cx="50" cy="50" r="44"/><path d="M20 20 Q65 50 20 80 M80 20 Q35 50 80 80"/>"#.into()
        }
        "SUMMERTIME" => format!(r#"<circle cx="50" cy="50" r="22"/>{}"#, rays(12, 31.0, 46.0, 0.0, 360.0)),
        "HOLIDAY" => each(&[0.0, 60.0, 120.0, 180.0, 240.0, 300.0], &|a| {
            format!(
                r#"<path transform="rotate({a} 50 50)" d="M50 50 V4 M50 28 l-7 -7 M50 28 l7 -7 M50 16 l-7 -7 M50 16 l7 -7"/>"#
            )
        }),
        "WEEKEND" => concat!(
            r#"<circle cx="50" cy="50" r="46"/><circle cx="50" cy="50" r="16"/><circle cx="50" cy="50" r="2.5"/>"#,
            r#"<path d="M16 38 A36 36 0 0 1 49 14 M84 62 A36 36 0 0 1 51 86 M25 42 A27 27 0 0 1 49 23 M75 58 A27 27 0 0 1 51 77"/>"#
        )
        .into(),
        "WELLBEING" => each(&[-62.0, -31.0, 0.0, 31.0, 62.0], &|a| {
            format!(r#"<path transform="rotate({a} 50 84)" d="M50 84 Q66 52 50 14 Q34 52 50 84Z"/>"#)
        }),
        "WORK" => concat!(
            r#"<rect x="16" y="18" width="68" height="48" rx="3"/>"#,
            r#"<path d="M16 66 L4 78 H96 L84 66 M28 36 H64"/><path d="M28 48 H64"/>"#
        )
        .into(),
        _ => String::new(),
    }
}

/// The square tile: the mood's colour with its drawing in the middle.
pub fn svg(mood: &Mood) -> String {
    format!(
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 140 140" width="280" height="280">"##,
            r##"<rect width="140" height="140" fill="#{:06X}"/>"##,
            r##"<g transform="translate(20 20)" fill="none" stroke="#{:06X}" stroke-width="2" "##,
            r##"stroke-linecap="round" stroke-linejoin="round">{}</g></svg>"##
        ),
        mood.background,
        mood.stroke,
        emblem(mood.id)
    )
}

/// Today's StationArt, held still: red wedges for Your Station, a blue and green fan for
/// Discovery Station.
pub fn station(discovery: bool) -> String {
    let mut svg = String::from(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 140" width="300" height="420" preserveAspectRatio="none">"#,
    );
    if !discovery {
        let colours = [
            ("FE5E83", "FA6196"),
            ("FE5065", "FC657C"),
            ("FB594C", "FC776D"),
            ("FB6729", "F98A48"),
        ];
        for (i, (from, to)) in colours.iter().enumerate() {
            svg += &format!(
                r##"<linearGradient id="g{i}"><stop stop-color="#{from}"/><stop offset="1" stop-color="#{to}"/></linearGradient>"##
            );
        }
        svg += r##"<rect width="100" height="140" fill="#F7334F"/>"##;
        for (i, tip) in [100, 66, 43, 21].iter().enumerate() {
            svg += &format!(r#"<polygon points="0,0 {tip},70 0,140" fill="url(#g{i})"/>"#);
        }
    } else {
        let edges = [0, 24, 44, 62, 78, 91, 102];
        let top = ["3A2496", "2F4FB0", "3B30A0", "2E7FB8", "27988A", "3C8DA8"];
        let bottom = ["3A2496", "333EA4", "2F62B6", "288B99", "3477BA", "42A296"];
        for (y, colours) in [(0, top), (140, bottom)] {
            for (i, colour) in colours.iter().enumerate() {
                let (edge, next) = (edges[i], edges[i + 1]);
                svg += &format!(
                    r##"<polygon fill="#{colour}" points="100,70 {edge},{y} {next},{y}"/>"##
                );
            }
        }
        svg += r##"<path d="M0 0 L100 70 L0 140Z" fill="#502798"/><path d="M0 12 L79 70 L0 128Z" fill="#3C1981" opacity=".55"/>"##;
    }
    svg + "</svg>"
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_mood_has_a_drawing_slint_can_read() {
        for mood in ciel_core::moods::MOODS {
            assert!(
                !super::emblem(mood.id).is_empty(),
                "{} has no drawing",
                mood.id
            );
            let svg = super::svg(mood);
            assert!(
                slint::Image::load_from_svg_data(svg.as_bytes()).is_ok(),
                "{}",
                mood.id
            );
        }
        for discovery in [false, true] {
            assert!(slint::Image::load_from_svg_data(super::station(discovery).as_bytes()).is_ok());
        }
    }
}
