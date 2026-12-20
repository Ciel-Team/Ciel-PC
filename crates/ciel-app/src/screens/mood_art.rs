//! Each mood's line drawing, as today's LiveMoodArt draws it: what stands still, what moves
//! and how. The window moves the parts; only a line being drawn or dashed is made anew here.

use std::{f64::consts::PI, fmt::Write};

use ciel_core::moods::Mood;
use slint::{Color, ComponentHandle, Image, SharedString};

use super::list;
use crate::{App, Browse, MoodLayer, MoodTile};

type Point = (f64, f64);

const HEART: &str = "M50 92 L12 43 C-7 14 27 -8 50 23 C73 -8 107 14 88 43 Z";
const SPARKLE: &str = "M50 6 Q55 45 94 50 Q55 55 50 94 Q45 55 6 50 Q45 45 50 6 Z";
const BOLT: &str = "M49 12 H89 L53 51 H88 L11 90 L41 61 H10 Z";
const MIDDLE: Point = (50.0, 50.0);
/// The drawing's place in its square of 140.
const INSET: f64 = 20.0;

/// One part of a drawing: how it moves, the point it moves about, and its shapes.
type Part = (&'static str, Point, String);

/// A path through the points, closed if asked.
fn path(points: impl Iterator<Item = Point>, close: bool) -> String {
    let end = if close { "Z" } else { "" };
    format!(r#"<path d="{}{end}"/>"#, through(points))
}

fn through(points: impl Iterator<Item = Point>) -> String {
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
    path(points, true)
}

fn rays(count: u32, inner: f64, outer: f64, start: f64, span: f64) -> String {
    let ray = |i| {
        let a = (start + (f64::from(i) + 0.5) * span / f64::from(count)).to_radians();
        let at = |r: f64| (50.0 + r * a.cos(), 50.0 + r * a.sin());
        path([at(inner), at(outer)].into_iter(), false)
    };
    (0..count).map(ray).collect()
}

fn each(values: &[f64], draw: impl Fn(f64) -> String) -> String {
    values.iter().map(|v| draw(*v)).collect()
}

fn shape(d: &str) -> String {
    format!(r#"<path d="{d}"/>"#)
}

fn circle(x: f64, r: f64) -> String {
    format!(r#"<circle cx="{x}" cy="50" r="{r}"/>"#)
}

fn parts(id: &str) -> Vec<Part> {
    let still = |d: &str| ("", MIDDLE, shape(d));
    match id {
        "ENERGY" => vec![("pulse", (49.5, 51.0), shape(BOLT))],
        "RELAX" => {
            let rings = each(&[0.0, 1.0, 2.0], |i| {
                let (y, rx, ry) = (20.0 + 30.0 * i, 18.0 + i * 9.0, 9.0 + i * 5.0);
                format!(r#"<ellipse cx="50" cy="{y}" rx="{rx}" ry="{ry}"/>"#)
            });
            vec![("sway", (50.0, 55.0), rings)]
        }
        "FEEL_GOOD" => vec![("pulse", MIDDLE, shape(SPARKLE))],
        "FOCUS" => vec![(
            "breathe",
            MIDDLE,
            each(&[12.0, 24.0, 36.0, 48.0], |r| circle(50.0, r)),
        )],
        "LOVE" => vec![("heartbeat", MIDDLE, shape(HEART))],
        "AFTER_HOURS" => vec![
            still("M62 15 A34 34 0 1 0 77 72 A30 30 0 0 1 62 15Z"),
            (
                "twinkle",
                MIDDLE,
                shape(concat!(
                    "M80 14 Q82 21 88 23 Q82 25 80 32 Q78 25 72 23 Q78 21 80 14Z ",
                    "M86 52 l3 6 6 3 -6 3 -3 6 -3 -6 -6 -3 6 -3Z M68 79 l3 4 4 3 -4 2 -3 5 -3 -5 -4 -2 4 -3Z"
                )),
            ),
        ],
        "ALONE_TIME" => {
            let rings = each(&[0.25, 0.5, 0.75, 1.0], |t| {
                format!(
                    r#"<ellipse cx="50" cy="55" rx="{}" ry="{}"/>"#,
                    45.0 * t,
                    19.0 * t
                )
            });
            vec![("breathe", (50.0, 55.0), rings)]
        }
        "CHILL" => {
            let waves = each(&[32.0, 50.0, 68.0], |y| {
                shape(&format!(
                    "M0 {y} Q8 {} 17 {y} T34 {y} T51 {y} T68 {y} T85 {y} T102 {y}",
                    y - 10.0
                ))
            });
            vec![("wave", MIDDLE, waves)]
        }
        "COMMUTING" => vec![still("M6 95 L44 14 H56 L94 95 M15 14 H85")],
        "EATING_COOKING" => {
            let steam = each(&[36.0, 50.0, 64.0], |x| {
                shape(&format!("M{x} 49 q-7 -7 0 -14 t0 -14"))
            });
            vec![
                still("M12 60 A38 35 0 0 0 88 60 M5 60 H95"),
                ("rise", MIDDLE, steam),
            ]
        }
        "EVENING" => vec![
            still("M4 62 H96 M20 73 H80 M36 84 H64"),
            ("sway", (50.0, 49.0), shape("M24 62 A26 26 0 0 1 76 62")),
        ],
        "FITNESS" => vec![(
            "",
            MIDDLE,
            r#"<path opacity=".3" d="M0 55 H28 L36 42 L44 76 L52 18 L60 84 L67 55 H100"/>"#.into(),
        )],
        "GAMING" => [(90.0, "spin"), (62.0, "spin-back"), (34.0, "spin")]
            .map(|(s, motion)| {
                let at = (100.0 - s) / 2.0;
                let square = format!(r#"<rect x="{at}" y="{at}" width="{s}" height="{s}"/>"#);
                (motion, MIDDLE, square)
            })
            .into(),
        "HOME" => vec![
            still("M6 50 L50 10 L94 50 H82 V92 H18 V50 Z M41 92 V66 H59 V92"),
            ("twinkle", MIDDLE, shape("M27 56 H37 V66 H27 Z")),
        ],
        "MORNING" => {
            let sun = shape("M30 70 A20 20 0 0 1 70 70") + &rays(9, 28.0, 38.0, 180.0, 180.0);
            vec![still("M4 72 H96"), ("sway", (50.0, 41.0), sun)]
        }
        "MOTIVATION" => {
            let arrows = each(&[25.0, 46.0, 67.0], |y| {
                shape(&format!("M22 {0} L50 {y} L78 {0}", y + 14.0))
            });
            vec![("rise", MIDDLE, arrows)]
        }
        "OUTDOORS" => vec![
            still("M2 86 L36 36 L55 62 L70 44 L98 86 Z"),
            (
                "twinkle",
                MIDDLE,
                r#"<circle cx="78" cy="20" r="9"/>"#.into(),
            ),
        ],
        "PARTY" => {
            let stars = [
                (24.0, 24.0, 14.0),
                (72.0, 18.0, 11.0),
                (52.0, 50.0, 17.0),
                (20.0, 72.0, 10.0),
                (80.0, 66.0, 13.0),
                (56.0, 88.0, 8.0),
            ];
            let stars = stars.map(|(x, y, r)| star(x, y, r)).concat();
            vec![("pulse", (51.4, 50.7), stars)]
        }
        "SLEEP" => {
            let eye = shape("M12 43 A38 23 0 0 0 88 43") + &rays(5, 35.0, 44.0, 30.0, 120.0);
            vec![("breathe", (50.0, 68.5), eye)]
        }
        "SOCIAL" => vec![("breathe", MIDDLE, circle(36.0, 27.0) + &circle(64.0, 27.0))],
        "SPORTS" => vec![
            ("", MIDDLE, circle(50.0, 44.0)),
            (
                "spin",
                MIDDLE,
                shape("M20 20 Q65 50 20 80 M80 20 Q35 50 80 80"),
            ),
        ],
        "SUMMERTIME" => vec![
            ("", MIDDLE, circle(50.0, 22.0)),
            ("spin", MIDDLE, rays(12, 31.0, 46.0, 0.0, 360.0)),
        ],
        "HOLIDAY" => {
            let flake = each(&[0.0, 60.0, 120.0, 180.0, 240.0, 300.0], |a| {
                format!(
                    r#"<path transform="rotate({a} 50 50)" d="M50 50 V4 M50 28 l-7 -7 M50 28 l7 -7 M50 16 l-7 -7 M50 16 l7 -7"/>"#
                )
            });
            vec![("spin", MIDDLE, flake)]
        }
        "WEEKEND" => vec![
            ("", MIDDLE, each(&[46.0, 16.0, 2.5], |r| circle(50.0, r))),
            (
                "spin",
                MIDDLE,
                shape(concat!(
                    "M16 38 A36 36 0 0 1 49 14 M84 62 A36 36 0 0 1 51 86 ",
                    "M25 42 A27 27 0 0 1 49 23 M75 58 A27 27 0 0 1 51 77"
                )),
            ),
        ],
        "WELLBEING" => {
            let petals = each(&[-62.0, -31.0, 0.0, 31.0, 62.0], |a| {
                format!(
                    r#"<path transform="rotate({a} 50 84)" d="M50 84 Q66 52 50 14 Q34 52 50 84Z"/>"#
                )
            });
            vec![("breathe", (50.0, 49.0), petals)]
        }
        "WORK" => vec![still(
            "M19 18 H81 A3 3 0 0 1 84 21 V63 A3 3 0 0 1 81 66 H19 A3 3 0 0 1 16 63 V21 A3 3 0 0 1 19 18 Z M16 66 L4 78 H96 L84 66 M28 36 H64",
        )],
        _ => Vec::new(),
    }
}

/// A line's points, and the length of a dash and its gap where it has them.
type Line = (Vec<Point>, Option<(f64, f64)>);

/// The line a mood draws or dashes.
fn line(id: &str) -> Option<Line> {
    Some(match id {
        "FEELING_BLUE" => {
            let spiral = (0..=240).map(|i| {
                let t = f64::from(i) / 240.0;
                let a = PI + t * PI * 11.0;
                let x = 50.0 + 38.0 * (1.0 - 0.72 * t) * a.cos();
                (x, 10.0 + 78.0 * t + 7.5 * (1.0 - 0.55 * t) * a.sin())
            });
            (spiral.collect(), None)
        }
        "FITNESS" => {
            let beat = [
                (0, 55),
                (28, 55),
                (36, 42),
                (44, 76),
                (52, 18),
                (60, 84),
                (67, 55),
                (100, 55),
            ];
            (beat.map(|(x, y)| (f64::from(x), f64::from(y))).into(), None)
        }
        "WORK" => (vec![(28.0, 48.0), (64.0, 48.0)], None),
        "COMMUTING" => (vec![(50.0, 19.0), (50.0, 95.0)], Some((5.0, 7.0))),
        "HEARTBREAK" => {
            // The heart above, its two curves as short lines.
            let curves = [
                [(12.0, 43.0), (-7.0, 14.0), (27.0, -8.0), (50.0, 23.0)],
                [(50.0, 23.0), (73.0, -8.0), (107.0, 14.0), (88.0, 43.0)],
            ];
            let mut points = vec![(50.0, 92.0)];
            for [a, b, c, d] in curves {
                points.extend((0..=24).map(|i| {
                    let t = f64::from(i) / 24.0;
                    let u = 1.0 - t;
                    let mix = |a: f64, b: f64, c: f64, d: f64| {
                        u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
                    };
                    (mix(a.0, b.0, c.0, d.0), mix(a.1, b.1, c.1, d.1))
                }));
            }
            points.push((50.0, 92.0));
            (points, Some((8.0, 6.0)))
        }
        _ => return None,
    })
}

/// The part of a line between two distances along it.
fn cut(points: &[Point], from: f64, to: f64) -> String {
    let mut walked = 0.0;
    let mut kept = Vec::new();
    for pair in points.windows(2) {
        let ((x1, y1), (x2, y2)) = (pair[0], pair[1]);
        let step = (x2 - x1).hypot(y2 - y1);
        let (a, b) = ((from - walked) / step, (to - walked) / step);
        if step > 0.0 && a < 1.0 && b > 0.0 {
            let at = |t: f64| (INSET + x1 + (x2 - x1) * t, INSET + y1 + (y2 - y1) * t);
            if kept.is_empty() {
                kept.push(at(a.max(0.0)));
            }
            kept.push(at(b.min(1.0)));
        }
        walked += step;
    }
    through(kept.into_iter())
}

/// A mood's moving line at a moment of its round, from 0 to 1.
fn line_at(id: &str, moment: f64) -> String {
    let Some((points, dash)) = line(id) else {
        return String::new();
    };
    let lengths = points
        .windows(2)
        .map(|p| (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1));
    let whole: f64 = lengths.sum();
    if let Some((dash, gap)) = dash {
        let moved = (28.0 * moment) % (dash + gap);
        let count = (whole / (dash + gap)) as i32 + 1;
        let starts = (-1..=count).map(|i| f64::from(i) * (dash + gap) + moved);
        return starts
            .filter(|start| start + dash > 0.0 && *start < whole)
            .map(|start| cut(&points, start.max(0.0), (start + dash).min(whole)))
            .collect();
    }
    // Drawn from its start, held, then wiped from its start.
    let ease = |t: f64| (1.0 - (t * PI).cos()) / 2.0;
    match moment {
        t if t < 0.55 => cut(&points, 0.0, whole * ease(t / 0.55)),
        t if t <= 0.8 => cut(&points, 0.0, whole),
        t => cut(&points, whole * ease((t - 0.8) / 0.2), whole),
    }
}

fn svg(mood: &Mood, shapes: &str) -> String {
    format!(
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 140 140" width="280" height="280">"##,
            r##"<g transform="translate({0} {0})" fill="none" stroke="#{1:06X}" stroke-width="2" "##,
            r##"stroke-linecap="round" stroke-linejoin="round">{2}</g></svg>"##
        ),
        INSET, mood.stroke, shapes
    )
}

fn colour(rgb: u32) -> Color {
    Color::from_argb_encoded(0xFF00_0000 | rgb)
}

pub fn tile(mood: &Mood) -> MoodTile {
    let layers = parts(mood.id)
        .into_iter()
        .map(|(motion, (x, y), shapes)| MoodLayer {
            art: Image::load_from_svg_data(svg(mood, &shapes).as_bytes()).unwrap_or_default(),
            motion: motion.into(),
            x: ((x + INSET) / 140.0) as f32,
            y: ((y + INSET) / 140.0) as f32,
        });
    MoodTile {
        id: mood.id.into(),
        title: mood.title.into(),
        fill: colour(mood.background),
        stroke: colour(mood.stroke),
        eyebrow: colour(mood.eyebrow),
        round: i64::from(mood.duration),
        layers: list(layers),
        lined: line(mood.id).is_some(),
    }
}

pub fn join(app: &App) {
    app.global::<Browse>()
        .on_mood_line(|id, moment| SharedString::from(line_at(&id, f64::from(moment))));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mood_has_a_drawing_slint_can_read() {
        for mood in ciel_core::moods::MOODS {
            let parts = parts(mood.id);
            assert!(!parts.is_empty() || line(mood.id).is_some(), "{}", mood.id);
            for (_, _, shapes) in parts {
                let drawn = Image::load_from_svg_data(svg(mood, &shapes).as_bytes());
                assert!(drawn.is_ok(), "{}", mood.id);
            }
        }
    }

    #[test]
    fn a_line_is_drawn_held_and_wiped() {
        assert!(line_at("WORK", 0.0).is_empty());
        assert_eq!(line_at("WORK", 0.7), "M48.00 68.00 L84.00 68.00 ");
        assert_eq!(line_at("WORK", 0.275), "M48.00 68.00 L66.00 68.00 ");
        assert_eq!(line_at("WORK", 0.9), "M66.00 68.00 L84.00 68.00 ");
        // Seven dashes in view down the road.
        assert_eq!(line_at("COMMUTING", 0.0).matches('M').count(), 7);
        assert!(line_at("LOVE", 0.5).is_empty());
    }
}
