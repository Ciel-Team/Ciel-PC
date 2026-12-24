//! The app's look: theme, colours, motion and blur. Saved with the settings and passed to
//! the stylesheet.

use crate::accent_art;
use ciel_runtime::online::Online;
use dioxus::prelude::*;
use serde_json::{Value, json};

/// The surfaces the app can be: id, name, and the three colours its card shows.
pub const PALETTES: [(&str, &str, [&str; 3]); 3] = [
    ("ciel", "Ciel", ["#303343", "#161823", "#08090e"]),
    ("midnight", "Midnight", ["#18213a", "#0d162b", "#050810"]),
    ("black", "True black", ["#17171e", "#08080b", "#000000"]),
];

/// The same twelve colours as the Android and web apps.
pub const SWATCHES: [&str; 12] = [
    "#2b45d8", "#0a84ff", "#5ac8fa", "#00a3a3", "#30b158", "#a2c617", "#ffcc00", "#ff9500",
    "#fa2d48", "#e0408a", "#8e4de0", "#8e8e93",
];

pub const ACCENT_STYLES: [(&str, &str); 4] = [
    ("single", "Single colour"),
    ("gradient", "Gradient"),
    ("mesh", "Mesh"),
    ("multi", "Multi"),
];

/// What a fresh install has: red, as a moving mesh. The phone's too.
const DEFAULT_ACCENT: &str = "#fa2d48";
const DEFAULT_STYLE: &str = "mesh";

pub const DEFAULT_MULTI: [&str; 10] = [
    "#881e01", "#d23d08", "#f97a02", "#b8f130", "#8bfcd5", "#69d7fc", "#12bef8", "#0776f7",
    "#410fd1", "#6e034a",
];

/// Ciel's grey, used for the gradient and mesh when no colour is chosen.
const NEUTRAL_FILL: &str = "#555560";

/// Turns a typed colour ("2B45D8", "#2b45d8", "#2b4") into `#rrggbb`, or `None`.
pub fn color_code(text: &str) -> Option<String> {
    let hex = text.trim().trim_start_matches('#').to_lowercase();
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match hex.len() {
        3 => Some(
            hex.chars()
                .fold("#".into(), |all, c| format!("{all}{c}{c}")),
        ),
        6 => Some(format!("#{hex}")),
        _ => None,
    }
}

fn channels(hex: &str) -> [u8; 3] {
    [1, 3, 5].map(|at| {
        hex.get(at..at + 2)
            .and_then(|pair| u8::from_str_radix(pair, 16).ok())
            .unwrap_or_default()
    })
}

#[derive(Clone, PartialEq)]
pub struct Look {
    /// "system", "light" or "dark".
    pub theme: String,
    pub palette: String,
    /// "neutral" or `#rrggbb`.
    pub accent: String,
    pub accent_style: String,
    pub multi: Vec<String>,
    pub reduce_motion: bool,
    pub reduce_blur: bool,
    /// Icons take the accent, moving when it does; off, they are monochrome.
    pub tint_icons: bool,
    /// The button on the full player's cover that jumps to the song's best part.
    pub best_part: bool,
    /// Small covers are upscaled, and the song's Canvas is sharpened.
    pub sharpen: bool,
    /// "simple" or "glassy": the full-screen player's backdrop and the controls everywhere.
    pub full_screen: String,
}

#[derive(Clone, Copy)]
pub struct Looks(pub Signal<Look>);

impl Look {
    pub fn read(online: &Online) -> Self {
        Self::from(
            &online
                .store()
                .settings
                .get("look")
                .cloned()
                .unwrap_or_default(),
        )
    }

    fn from(saved: &Value) -> Self {
        let text = |key: &str, else_: &str| saved[key].as_str().unwrap_or(else_).to_owned();
        let palette = text("palette", "ciel");
        let style = text("accentStyle", DEFAULT_STYLE);
        let multi: Vec<String> = text("accentMulti", "")
            .split(',')
            .filter_map(color_code)
            .take(DEFAULT_MULTI.len())
            .collect();
        Self {
            theme: text("theme", "system"),
            palette: match PALETTES.iter().any(|(id, ..)| *id == palette) {
                true => palette,
                false => "ciel".into(),
            },
            // "neutral" is a choice someone made; only nothing saved means the default.
            accent: color_code(&text("accent", DEFAULT_ACCENT)).unwrap_or_else(|| "neutral".into()),
            accent_style: match ACCENT_STYLES.iter().any(|(id, _)| *id == style) {
                true => style,
                false => DEFAULT_STYLE.into(),
            },
            multi: match multi.len() < 2 {
                true => DEFAULT_MULTI.map(str::to_owned).to_vec(),
                false => multi,
            },
            reduce_motion: saved["reduceMotion"] == true,
            // The name Ciel 3's first window used, with the opposite meaning.
            reduce_blur: saved["liquidGlass"] == false,
            tint_icons: saved["tintIcons"] == true,
            best_part: saved["bestPart"] != false,
            sharpen: saved["artworkSharpening"] != false,
            full_screen: match saved["fullScreenTheme"] == "glassy" {
                true => "glassy".into(),
                false => "simple".into(),
            },
        }
    }

    /// Saves these, keeping other settings stored with them.
    pub fn keep(&self, online: &Online) {
        let saved = online.store().settings.get("look").cloned();
        let mut all = saved.filter(Value::is_object).unwrap_or_else(|| json!({}));
        all["theme"] = json!(self.theme);
        all["palette"] = json!(self.palette);
        all["accent"] = json!(self.accent);
        all["accentStyle"] = json!(self.accent_style);
        all["accentMulti"] = json!(self.multi.join(","));
        all["reduceMotion"] = json!(self.reduce_motion);
        all["liquidGlass"] = json!(!self.reduce_blur);
        all["tintIcons"] = json!(self.tint_icons);
        all["bestPart"] = json!(self.best_part);
        all["artworkSharpening"] = json!(self.sharpen);
        all["fullScreenTheme"] = json!(self.full_screen);
        online.keep("look", all);
    }

    /// What fills accent buttons and switches. All but one colour are the phone's moving
    /// pictures.
    pub fn accent_fill(&self) -> String {
        self.picture(false)
            .map_or_else(|| "none".into(), |inside| accent_art::css(&inside))
    }

    /// The accent's moving picture, as the inside of an <svg>; one colour has none.
    fn picture(&self, for_icons: bool) -> Option<String> {
        let base = match self.accent.as_str() {
            // No colour chosen: grey paint would only dim the icons.
            "neutral" if for_icons => return None,
            "neutral" => NEUTRAL_FILL,
            chosen => chosen,
        };
        let (base, still) = (channels(base), self.reduce_motion);
        match self.accent_style.as_str() {
            "gradient" => Some(accent_art::gradient(base, still, for_icons)),
            "mesh" => Some(accent_art::mesh(base, still, for_icons)),
            "multi" => {
                let colours: Vec<[u8; 3]> = self.multi.iter().map(|c| channels(c)).collect();
                Some(accent_art::multi(&colours, base, still, for_icons))
            }
            _ => None,
        }
    }

    /// Applies these to `<html>` for the stylesheet. "system" follows the computer's
    /// setting live.
    pub fn script(&self) -> String {
        let quoted = |text: &str| json!(text).to_string();
        let mut style = format!("--ciel-key-fill: {};", self.accent_fill());
        let custom = self.accent != "neutral";
        if custom {
            let [r, g, b] = channels(&self.accent);
            style += &format!(
                "--ciel-key: {}; --ciel-key-rgb: {r}, {g}, {b};",
                self.accent
            );
        }
        let paint = self
            .tint_icons
            .then(|| self.picture(true))
            .map(|picture| picture.map(|inside| accent_art::tile(&inside)));
        let (tint, pattern) = match paint {
            None => (None, String::new()),
            Some(None) => (Some("colour"), String::new()),
            Some(Some(inside)) => (
                Some("picture"),
                format!(
                    "<pattern id='ciel-tint' width='1' height='1' viewBox='0 0 100 100' preserveAspectRatio='none'>{inside}</pattern>"
                ),
            ),
        };
        format!(
            "(() => {{
                const root = document.documentElement;
                window.cielTheme = {theme};
                if (!window.cielPaint) {{
                    const light = matchMedia('(prefers-color-scheme: light)');
                    window.cielPaint = () => {{
                        const chosen = window.cielTheme;
                        root.dataset.theme = chosen === 'light' || chosen === 'dark'
                            ? chosen : light.matches ? 'light' : 'dark';
                    }};
                    light.addEventListener('change', window.cielPaint);
                }}
                window.cielPaint();
                root.dataset.cielPalette = {palette};
                root.dataset.cielAccent = {accent};
                root.dataset.cielAccentStyle = {accent_style};
                root.style.cssText = {style};
                root.toggleAttribute('data-reduce-blur', {blur});
                root.toggleAttribute('data-reduce-motion', {motion});
                root.toggleAttribute('data-glass', {glass});
                root.toggleAttribute('data-crisp', {crisp});
                // The pattern the tinted icons are painted with (see style/mod.rs).
                let ink = document.getElementById('ciel-ink');
                if (!ink) {{
                    ink = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
                    ink.id = 'ciel-ink';
                    ink.setAttribute('aria-hidden', 'true');
                    ink.style.cssText = 'position:absolute;width:0;height:0';
                    (document.body || root).appendChild(ink);
                }}
                // The second is the sharpening the Canvas is shown through.
                ink.innerHTML = {pattern} + `<filter id='ciel-crisp' x='0' y='0' width='100%' height='100%' color-interpolation-filters='sRGB'><feConvolveMatrix order='3' kernelMatrix='0 -0.25 0 -0.25 2 -0.25 0 -0.25 0' preserveAlpha='true'/></filter>`;
                const tint = {tint};
                tint ? root.setAttribute('data-tint-icons', tint) : root.removeAttribute('data-tint-icons');
            }})();",
            theme = quoted(&self.theme),
            palette = quoted(&self.palette),
            accent = quoted(if custom { "custom" } else { "neutral" }),
            accent_style = quoted(&self.accent_style),
            style = quoted(&style),
            blur = self.reduce_blur,
            motion = self.reduce_motion,
            glass = self.full_screen == "glassy",
            crisp = self.sharpen,
            pattern = quoted(&pattern),
            tint = json!(tint),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gradient_and_mesh_are_pictures_and_one_colour_has_none() {
        let filled =
            |style| Look::from(&json!({ "accent": "#8E8E93", "accentStyle": style })).accent_fill();
        for style in ["gradient", "mesh", "multi"] {
            assert!(filled(style).starts_with("url(\"data:image/svg+xml,"));
        }
        assert_eq!(filled("single"), "none");
    }

    #[test]
    fn a_fresh_install_is_red_mesh_and_neutral_stays_chosen() {
        let fresh = Look::from(&Value::Null);
        assert_eq!(
            (fresh.accent.as_str(), &*fresh.accent_style),
            (DEFAULT_ACCENT, "mesh")
        );
        assert_eq!(
            Look::from(&json!({ "accent": "neutral" })).accent,
            "neutral"
        );
    }

    #[test]
    fn tinted_icons_take_the_accent_s_picture_or_its_colour() {
        let script = |saved: Value| Look::from(&saved).script();
        assert!(script(Value::Null).contains("const tint = null;"));
        assert!(script(json!({ "tintIcons": true })).contains("const tint = \"picture\";"));
        assert!(script(json!({ "tintIcons": true })).contains("id='ciel-tint'"));
        let one = script(json!({ "tintIcons": true, "accentStyle": "single" }));
        assert!(one.contains("const tint = \"colour\";") && !one.contains("id='ciel-tint'"));
        assert!(
            script(json!({ "tintIcons": true, "accent": "neutral" }))
                .contains("const tint = \"colour\";")
        );
    }

    #[test]
    fn glassy_marks_the_whole_page() {
        let script = |theme| Look::from(&json!({ "fullScreenTheme": theme })).script();
        assert!(script("glassy").contains("toggleAttribute('data-glass', true)"));
        assert!(script("simple").contains("toggleAttribute('data-glass', false)"));
        // Sharpening is on until it is switched off.
        assert!(script("simple").contains("toggleAttribute('data-crisp', true)"));
    }

    #[test]
    fn colours_are_read_as_typed_and_nonsense_is_not() {
        assert_eq!(color_code(" 2B4 ").as_deref(), Some("#22bb44"));
        assert_eq!(color_code("#2b45d8").as_deref(), Some("#2b45d8"));
        assert_eq!(color_code("red"), None);
        assert_eq!(color_code("#12"), None);
        assert_eq!(Look::from(&json!({ "palette": "<" })).palette, "ciel");
    }
}
