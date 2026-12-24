//! The phone app's gradient, mesh and multi-colour accents (its `ui/theme/Accent.kt`), drawn as an SVG
//! that animates itself, so a button of any size gets the same moving picture.

use std::f64::consts::TAU;

/// Points sampled along the nine second loop.
const STEPS: u32 = 48;
/// SVG measures a radius against the box's diagonal and the phone against its longer
/// side; this is the difference for a button's usual shape.
const REACH: f64 = 133.0;
const LOOP: &str = "dur='9s'";
/// The glow swells and settles, 3.4 seconds each way, with the phone's easing.
const BREATHE: &str =
    "dur='6.8s' calcMode='spline' keyTimes='0;0.5;1' keySplines='0.4 0 0.2 1;0.8 0 0.6 1'";

/// One moving attribute: where it rests with motion reduced, and its animation.
fn moving(still: bool, name: &str, values: &[f64], rest: f64, timing: &str) -> (String, String) {
    let at = if still { rest } else { values[0] };
    let animate = if still {
        String::new()
    } else {
        let all: Vec<String> = values.iter().map(|v| format!("{v:.1}%")).collect();
        format!(
            "<animate attributeName='{name}' values='{}' {timing} repeatCount='indefinite'/>",
            all.join(";")
        )
    };
    (format!("{name}='{at:.1}%'"), animate)
}

/// An attribute that follows the angle round the loop.
fn orbit(still: bool, name: &str, at: impl Fn(f64) -> f64) -> (String, String) {
    let values: Vec<f64> = (0..=STEPS)
        .map(|step| at(TAU * f64::from(step) / f64::from(STEPS)))
        .collect();
    moving(still, name, &values, at(TAU / 8.0), LOOP)
}

fn stop(at: f64, colour: [u8; 3], opacity: f64) -> String {
    let [r, g, b] = colour;
    format!("<stop offset='{at}' stop-color='#{r:02x}{g:02x}{b:02x}' stop-opacity='{opacity}'/>")
}

/// A round glow that fades out, as the phone fades to clear black. `bright` fades to the clear
/// colour instead: on an icon, the black on the way there reads as a dim one.
fn glow(
    id: &str,
    parts: &[(String, String)],
    colour: [u8; 3],
    opacity: f64,
    bright: bool,
) -> String {
    let (at, animate): (Vec<_>, Vec<_>) = parts.iter().cloned().unzip();
    format!(
        "<radialGradient id='{id}' gradientUnits='userSpaceOnUse' {}>{}{}{}</radialGradient>",
        at.join(" "),
        animate.concat(),
        stop(0.0, colour, opacity),
        stop(1.0, if bright { colour } else { [0; 3] }, 0.0),
    )
}

/// The light that wanders over both styles.
fn shine(base: [u8; 3], still: bool, bright: bool) -> String {
    let (left, right) = (15.0, 85.0);
    let across = moving(still, "cx", &[left, right, left], 50.0, BREATHE);
    let fixed = |text: String| (text, String::new());
    glow(
        "ink-s",
        &[
            across,
            fixed("cy='25%'".into()),
            fixed(format!("r='{:.1}%'", 0.6 * REACH)),
        ],
        blend(base, [255; 3], 0.75),
        0.33,
        bright,
    )
}

/// The inside of the picture's <svg>: `ids` are filled over the whole box in turn.
fn picture(defs: &str, under: &str, ids: &[&str]) -> String {
    let layers: String = ids
        .iter()
        .map(|id| format!("<rect width='100%' height='100%' fill='url(#{id})'/>"))
        .collect();
    format!("<defs>{defs}</defs>{under}{layers}")
}

/// A picture as a CSS background.
pub fn css(inside: &str) -> String {
    let svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='100%' height='100%'>{inside}</svg>"
    );
    let escaped = svg
        .replace('%', "%25")
        .replace('#', "%23")
        .replace('<', "%3C")
        .replace('>', "%3E");
    format!("url(\"data:image/svg+xml,{escaped}\")")
}

/// A picture for an SVG pattern with a 0 0 100 100 view box. Per cent would measure the hidden
/// <svg> that holds the pattern, so the numbers stand alone.
pub fn tile(inside: &str) -> String {
    inside.replace('%', "")
}

/// Dark, base, light, mid and dark again, on a line that turns round the middle. `bright` leaves
/// out the darkest shade, which would lose an icon against the window.
pub fn gradient(base: [u8; 3], still: bool, bright: bool) -> String {
    let ends = [
        orbit(still, "x1", |a| 50.0 + 60.0 * a.cos()),
        orbit(still, "y1", |a| 50.0 + 90.0 * a.sin()),
        orbit(still, "x2", |a| 50.0 - 60.0 * a.cos()),
        orbit(still, "y2", |a| 50.0 - 90.0 * a.sin()),
    ];
    let (at, animate): (Vec<_>, Vec<_>) = ends.into_iter().unzip();
    let [dark, base_, light, mid] = shades(base, bright);
    let stops: String = [dark, base_, light, mid, dark]
        .iter()
        .zip([0.0, 0.25, 0.5, 0.75, 1.0])
        .map(|(colour, at)| stop(at, *colour, 1.0))
        .collect();
    let line = format!(
        "<linearGradient id='ink-f' gradientUnits='userSpaceOnUse' spreadMethod='reflect' {}>{}{stops}</linearGradient>",
        at.join(" "),
        animate.concat(),
    );
    picture(
        &(line + &shine(base, still, bright)),
        "",
        &["ink-f", "ink-s"],
    )
}

/// Your colours on a slanted line that slides along, mirrored so the loop has no seam.
pub fn multi(colours: &[[u8; 3]], base: [u8; 3], still: bool, bright: bool) -> String {
    // The phone's line runs two widths long and travels that far each loop.
    let ends = [
        moving(still, "x1", &[0.0, -200.0], -25.0, LOOP),
        moving(still, "x2", &[200.0, 0.0], 175.0, LOOP),
    ];
    let (at, animate): (Vec<_>, Vec<_>) = ends.into_iter().unzip();
    let last = (colours.len().max(2) - 1) as f64;
    let stops: String = colours
        .iter()
        .enumerate()
        .map(|(place, colour)| stop(place as f64 / last, *colour, 1.0))
        .collect();
    let line = format!(
        "<linearGradient id='ink-f' gradientUnits='userSpaceOnUse' spreadMethod='reflect' y1='0%' y2='100%' {}>{}{stops}</linearGradient>",
        at.join(" "),
        animate.concat(),
    );
    picture(
        &(line + &shine(base, still, bright)),
        "",
        &["ink-f", "ink-s"],
    )
}

/// Three soft blobs drifting over a near-black shade, or over the colour itself when `bright`.
pub fn mesh(base: [u8; 3], still: bool, bright: bool) -> String {
    let [_, base_, light, mid] = shades(base, bright);
    let size = |part: f64| part * REACH;
    let blobs: String = [
        ("ink-a", base_, 0.0),
        ("ink-b", light, 2.1),
        ("ink-c", mid, 4.2),
    ]
    .into_iter()
    .map(|(id, colour, phase): (&str, [u8; 3], f64)| {
        let (small, large) = (size(0.45), size(0.6));
        let parts = [
            orbit(still, "cx", |a| 50.0 + 42.0 * (a + phase).cos()),
            orbit(still, "cy", |a| 50.0 + 50.0 * (2.0 * a + phase).sin()),
            moving(still, "r", &[small, large, small], size(0.525), BREATHE),
        ];
        glow(id, &parts, colour, 1.0, bright)
    })
    .collect();
    let [r, g, b] = blend(base, [0; 3], if bright { 0.0 } else { 0.8 });
    let under = format!("<rect width='100%' height='100%' fill='#{r:02x}{g:02x}{b:02x}'/>");
    picture(
        &(blobs + &shine(base, still, bright)),
        &under,
        &["ink-a", "ink-b", "ink-c", "ink-s"],
    )
}

/// Dark, base, light, mid: everything is built from the one picked colour.
fn shades(base: [u8; 3], bright: bool) -> [[u8; 3]; 4] {
    [
        blend(base, [0; 3], if bright { 0.0 } else { 0.65 }),
        base,
        blend(base, [255; 3], 0.5),
        blend(base, [0; 3], if bright { 0.0 } else { 0.3 }),
    ]
}

/// Blends as the phone does, in Oklab, so a darker shade keeps its hue.
fn blend(from: [u8; 3], to: [u8; 3], amount: f64) -> [u8; 3] {
    let (a, b) = (oklab(from), oklab(to));
    rgb([0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * amount))
}

fn oklab(colour: [u8; 3]) -> [f64; 3] {
    let [r, g, b] = colour.map(|c| {
        let c = f64::from(c) / 255.0;
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    [
        0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
    ]
}

fn rgb([l, a, b]: [f64; 3]) -> [u8; 3] {
    let long = (l + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let mid = (l - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let short = (l - 0.089_484_177_5 * a - 1.291_485_548_0 * b).powi(3);
    [
        4.076_741_662_1 * long - 3.307_711_591_3 * mid + 0.230_969_929_2 * short,
        -1.268_438_004_6 * long + 2.609_757_401_1 * mid - 0.341_319_396_5 * short,
        -0.004_196_086_3 * long - 0.703_418_616_8 * mid + 1.707_614_701_0 * short,
    ]
    .map(|c| {
        let c = c.clamp(0.0, 1.0);
        let c = if c <= 0.003_130_8 {
            c * 12.92
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        // Fits in a byte: `c` is between 0 and 1.
        (c * 255.0).round() as u8
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shades_are_blended_as_the_phone_blends_them() {
        // Halfway from black to white is darker in Oklab than the plain average of 128.
        assert_eq!(blend([0; 3], [255; 3], 0.5), [99, 99, 99]);
        assert_eq!(blend([43, 69, 216], [0; 3], 0.0), [43, 69, 216]);
    }

    #[test]
    fn the_pictures_move_unless_motion_is_reduced() {
        for draw in [gradient, mesh] {
            assert!(css(&draw([43, 69, 216], false, false)).contains("%3Canimate"));
            assert!(!css(&draw([43, 69, 216], true, false)).contains("%3Canimate"));
            assert!(!tile(&draw([43, 69, 216], false, true)).contains('%'));
        }
        assert!(gradient([1, 2, 3], true, false).contains("spreadMethod='reflect'"));
        let two = [[255, 0, 0], [0, 0, 255]];
        assert!(multi(&two, [1, 2, 3], false, false).contains("<animate"));
        assert!(!multi(&two, [1, 2, 3], true, false).contains("<animate"));
        // An icon's picture never passes through black.
        assert!(!mesh([250, 45, 72], true, true).contains("#000000"));
    }
}
