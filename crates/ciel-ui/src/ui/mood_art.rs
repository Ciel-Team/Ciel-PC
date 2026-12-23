//! The drawings on mood tiles and station cards, as animated SVG.

use std::{f64::consts::PI, fmt::Write};

const HEART: &str = "M50 92 L12 43 C-7 14 27 -8 50 23 C73 -8 107 14 88 43 Z";
const SPARKLE: &str = "M50 6 Q55 45 94 50 Q55 55 50 94 Q45 55 6 50 Q45 45 50 6 Z";
const BOLT: &str = "M49 12 H89 L53 51 H88 L11 90 L41 61 H10 Z";

fn path(d: &str) -> String {
    format!(r#"<path d="{d}"/>"#)
}

fn group(class: &str, inner: impl AsRef<str>) -> String {
    format!(r#"<g class="{class}">{}</g>"#, inner.as_ref())
}

fn circle(x: f64, r: f64) -> String {
    format!(r#"<circle cx="{x}" cy="50" r="{r}"/>"#)
}

fn each(values: &[f64], draw: impl Fn(f64) -> String) -> String {
    values.iter().map(|v| draw(*v)).collect()
}

fn through(points: impl Iterator<Item = (f64, f64)>) -> String {
    let mut d = String::new();
    for (i, (x, y)) in points.enumerate() {
        let _ = write!(d, "{}{x:.2} {y:.2} ", if i == 0 { 'M' } else { 'L' });
    }
    d
}

fn star(x: f64, y: f64, r: f64) -> String {
    let points = (0..10).map(|i| {
        let a = f64::from(i) * PI / 5.0 - PI / 2.0;
        let d = if i % 2 == 1 { r * 0.45 } else { r };
        (x + d * a.cos(), y + d * a.sin())
    });
    path(&(through(points) + "Z"))
}

fn rays(count: u32, inner: f64, outer: f64, start: f64, span: f64) -> String {
    let ray = |i| {
        let a = (start + (f64::from(i) + 0.5) * span / f64::from(count)).to_radians();
        let (cos, sin) = (a.cos(), a.sin());
        format!(
            r#"<line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}"/>"#,
            50.0 + inner * cos,
            50.0 + inner * sin,
            50.0 + outer * cos,
            50.0 + outer * sin
        )
    };
    (0..count).map(ray).collect()
}

fn draw(d: &str) -> String {
    format!(r#"<path class="mood-draw" pathLength="1" d="{d}"/>"#)
}

fn dashes(d: &str, pattern: &str) -> String {
    format!(r#"<path class="mood-dashes" stroke-dasharray="{pattern}" d="{d}"/>"#)
}

/// What a mood's tile shows, inside its square of 100.
pub fn emblem(id: &str) -> String {
    match id {
        "ENERGY" => format!(r#"<path class="mood-pulse" d="{BOLT}"/>"#),
        "RELAX" => group(
            "mood-sway",
            each(&[0.0, 1.0, 2.0], |i| {
                let (y, rx, ry) = (20.0 + 30.0 * i, 18.0 + i * 9.0, 9.0 + i * 5.0);
                format!(r#"<ellipse cx="50" cy="{y}" rx="{rx}" ry="{ry}"/>"#)
            }),
        ),
        "FEELING_BLUE" => {
            let spiral = (0..=240).map(|i| {
                let t = f64::from(i) / 240.0;
                let a = PI + t * PI * 11.0;
                let x = 50.0 + 38.0 * (1.0 - 0.72 * t) * a.cos();
                (x, 10.0 + 78.0 * t + 7.5 * (1.0 - 0.55 * t) * a.sin())
            });
            draw(&through(spiral))
        }
        "FEEL_GOOD" => format!(r#"<path class="mood-pulse" d="{SPARKLE}"/>"#),
        "FOCUS" => group(
            "mood-breathe",
            each(&[12.0, 24.0, 36.0, 48.0], |r| circle(50.0, r)),
        ),
        "HEARTBREAK" => dashes(HEART, "8 6"),
        "LOVE" => format!(r#"<path class="mood-heartbeat" d="{HEART}"/>"#),
        "AFTER_HOURS" => {
            path("M62 15 A34 34 0 1 0 77 72 A30 30 0 0 1 62 15Z")
                + &group(
                    "mood-twinkle",
                    path("M80 14 Q82 21 88 23 Q82 25 80 32 Q78 25 72 23 Q78 21 80 14Z")
                        + &path(
                            "M86 52 l3 6 6 3 -6 3 -3 6 -3 -6 -6 -3 6 -3Z M68 79 l3 4 4 3 -4 2 -3 5 -3 -5 -4 -2 4 -3Z",
                        ),
                )
        }
        "ALONE_TIME" => group(
            "mood-breathe",
            each(&[0.25, 0.5, 0.75, 1.0], |t| {
                let (rx, ry) = (45.0 * t, 19.0 * t);
                format!(r#"<ellipse cx="50" cy="55" rx="{rx}" ry="{ry}"/>"#)
            }),
        ),
        "CHILL" => group(
            "mood-wave",
            each(&[32.0, 50.0, 68.0], |y| {
                let up = y - 10.0;
                path(&format!(
                    "M0 {y} Q8 {up} 17 {y} T34 {y} T51 {y} T68 {y} T85 {y} T102 {y}"
                ))
            }),
        ),
        "COMMUTING" => path("M6 95 L44 14 H56 L94 95 M15 14 H85") + &dashes("M50 19 V95", "5 7"),
        "EATING_COOKING" => {
            path("M12 60 A38 35 0 0 0 88 60 M5 60 H95")
                + &group(
                    "mood-rise",
                    each(&[36.0, 50.0, 64.0], |x| {
                        path(&format!("M{x} 49 q-7 -7 0 -14 t0 -14"))
                    }),
                )
        }
        "EVENING" => {
            r#"<path class="mood-sway" d="M24 62 A26 26 0 0 1 76 62"/>"#.to_owned()
                + &path("M4 62 H96 M20 73 H80 M36 84 H64")
        }
        "FITNESS" => {
            let beat = "M0 55 H28 L36 42 L44 76 L52 18 L60 84 L67 55 H100";
            format!(r#"<path opacity=".3" d="{beat}"/>"#) + &draw(beat)
        }
        "GAMING" => [
            (90.0, "mood-spin"),
            (62.0, "mood-spin-reverse"),
            (34.0, "mood-spin"),
        ]
        .iter()
        .map(|(s, class)| {
            let at = (100.0 - s) / 2.0;
            format!(r#"<rect class="{class}" x="{at}" y="{at}" width="{s}" height="{s}"/>"#)
        })
        .collect(),
        "HOME" => {
            path("M6 50 L50 10 L94 50 H82 V92 H18 V50 Z M41 92 V66 H59 V92")
                + r#"<rect class="mood-twinkle" x="27" y="56" width="10" height="10"/>"#
        }
        "MORNING" => {
            group(
                "mood-sway",
                path("M30 70 A20 20 0 0 1 70 70") + &rays(9, 28.0, 38.0, 180.0, 180.0),
            ) + &path("M4 72 H96")
        }
        "MOTIVATION" => group(
            "mood-rise",
            each(&[25.0, 46.0, 67.0], |y| {
                path(&format!("M22 {0} L50 {y} L78 {0}", y + 14.0))
            }),
        ),
        "OUTDOORS" => {
            path("M2 86 L36 36 L55 62 L70 44 L98 86 Z")
                + r#"<circle class="mood-twinkle" cx="78" cy="20" r="9"/>"#
        }
        "PARTY" => group(
            "mood-pulse",
            [
                (24.0, 24.0, 14.0),
                (72.0, 18.0, 11.0),
                (52.0, 50.0, 17.0),
                (20.0, 72.0, 10.0),
                (80.0, 66.0, 13.0),
                (56.0, 88.0, 8.0),
            ]
            .map(|(x, y, r)| star(x, y, r))
            .concat(),
        ),
        "SLEEP" => group(
            "mood-breathe",
            path("M12 43 A38 23 0 0 0 88 43") + &rays(5, 35.0, 44.0, 30.0, 120.0),
        ),
        "SOCIAL" => group("mood-breathe", circle(36.0, 27.0) + &circle(64.0, 27.0)),
        "SPORTS" => {
            circle(50.0, 44.0)
                + &group("mood-spin", path("M20 20 Q65 50 20 80 M80 20 Q35 50 80 80"))
        }
        "SUMMERTIME" => circle(50.0, 22.0) + &group("mood-spin", rays(12, 31.0, 46.0, 0.0, 360.0)),
        "HOLIDAY" => group(
            "mood-spin",
            each(&[0.0, 60.0, 120.0, 180.0, 240.0, 300.0], |a| {
                format!(
                    r#"<g transform="rotate({a} 50 50)"><path d="M50 50 V4 M50 28 l-7 -7 M50 28 l7 -7 M50 16 l-7 -7 M50 16 l7 -7"/></g>"#
                )
            }),
        ),
        "WEEKEND" => {
            each(&[46.0, 16.0, 2.5], |r| circle(50.0, r))
                + &group(
                    "mood-spin",
                    path(
                        "M16 38 A36 36 0 0 1 49 14 M84 62 A36 36 0 0 1 51 86 M25 42 A27 27 0 0 1 49 23 M75 58 A27 27 0 0 1 51 77",
                    ),
                )
        }
        "WELLBEING" => group(
            "mood-breathe",
            each(&[-62.0, -31.0, 0.0, 31.0, 62.0], |a| {
                format!(
                    r#"<path transform="rotate({a} 50 84)" d="M50 84 Q66 52 50 14 Q34 52 50 84Z"/>"#
                )
            }),
        ),
        "WORK" => {
            r#"<rect x="16" y="18" width="68" height="48" rx="3"/>"#.to_owned()
                + &path("M16 66 L4 78 H96 L84 66 M28 36 H64")
                + &draw("M28 48 H64")
        }
        _ => String::new(),
    }
}

/// A shape morph between two sets of corners, repeating every nine seconds.
fn morph(there: &str, away: &str) -> String {
    format!(
        r#"<animate attributeName="points" dur="9s" repeatCount="indefinite" values="{there};{away};{there}"/>"#
    )
}

/// Animated shapes on the Your Station and Discovery cards (100 x 140).
pub fn station(discovery: bool, moving: bool) -> String {
    if !discovery {
        let ends = ["#FA6196", "#FC657C", "#FC776D", "#F98A48"];
        let gradients: String = ["#FE5E83", "#FE5065", "#FB594C", "#FB6729"]
            .iter()
            .enumerate()
            .map(|(i, start)| {
                let end = ends[i];
                format!(
                    r#"<linearGradient id="ciel-station-{i}"><stop stop-color="{start}"/><stop offset="1" stop-color="{end}"/></linearGradient>"#
                )
            })
            .collect();
        let blades: String = [100, 66, 43, 21]
            .iter()
            .enumerate()
            .map(|(i, tip)| {
                let there = format!("0,0 {tip},70 0,140");
                let animate = match moving && i > 0 {
                    true => morph(&there, &format!("0,0 {},70 0,140", tip + 7)),
                    false => String::new(),
                };
                format!(
                    r#"<polygon points="{there}" fill="url(#ciel-station-{i})">{animate}</polygon>"#
                )
            })
            .collect();
        return format!(
            r##"<defs>{gradients}</defs><rect width="100" height="140" fill="#F7334F"/>{blades}"##
        );
    }
    let edges = [0, 24, 44, 62, 78, 91, 102];
    let rows = [
        (
            0,
            [
                "#3A2496", "#2F4FB0", "#3B30A0", "#2E7FB8", "#27988A", "#3C8DA8",
            ],
        ),
        (
            140,
            [
                "#3A2496", "#333EA4", "#2F62B6", "#288B99", "#3477BA", "#42A296",
            ],
        ),
    ];
    let mut wedges = String::new();
    for (y, colors) in rows {
        for (i, pair) in edges.windows(2).enumerate() {
            let (edge, next) = (pair[0], pair[1]);
            let there = format!("100,70 {edge},{y} {next},{y}");
            let animate = match moving && i > 0 && i < 5 {
                true => morph(&there, &format!("100,70 {},{y} {},{y}", edge + 4, next - 3)),
                false => String::new(),
            };
            let color = colors[i];
            let _ = write!(
                wedges,
                r#"<polygon fill="{color}" points="{there}">{animate}</polygon>"#
            );
        }
    }
    wedges
        + r##"<path d="M0 0 L100 70 L0 140Z" fill="#502798"/><path d="M0 12 L79 70 L0 128Z" fill="#3C1981" opacity=".55"/>"##
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mood_has_a_drawing() {
        for mood in ciel_core::moods::MOODS {
            assert!(!emblem(mood.id).is_empty(), "{}", mood.id);
        }
    }
}
