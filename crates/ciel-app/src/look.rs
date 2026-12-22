//! Remembers how Ciel should look, and follows what the computer asks for.

use ciel_core::store::JsonFile;
use serde_json::{Value, json};
use slint::{
    ComponentHandle,
    winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent},
};

use crate::{App, Look, online::Online};

/// 2.x keeps these in its browser's own storage, which isn't one of the files.
const KEY: &str = "look";
/// Appearance's Blur slider reaches this many dp; four times Glasmio's 5.
const MOST_BLUR: f64 = 20.0;

const THEMES: [&str; 3] = ["system", "light", "dark"];
const PALETTES: [&str; 3] = ["ciel", "midnight", "black"];
const ACCENTS: [&str; 5] = ["neutral", "blue", "purple", "pink", "custom"];

pub fn join(app: &App, online: &Online) {
    let look = app.global::<Look>();
    let saved = online
        .store()
        .settings
        .get(KEY)
        .cloned()
        .unwrap_or_default();
    look.set_theme(one_of(&THEMES, &saved["theme"]).into());
    look.set_palette(one_of(&PALETTES, &saved["palette"]).into());
    look.set_accent(one_of(&ACCENTS, &saved["accent"]).into());
    if let Some(color) = saved["accentColor"].as_str().and_then(color_code) {
        look.set_custom_accent(color);
    }
    look.set_sidebar_collapsed(saved["sidebarCollapsed"] == true);
    look.set_welcomed(saved["welcomed"] == true);
    look.set_full_screen_theme(one_of(&["simple", "glassy"], &saved["fullScreenTheme"]).into());
    look.set_liquid_glass(saved["liquidGlass"] != false);
    look.set_visualizer(saved["visualizer"] == true);
    // The phone's name for it; a Glass Strength saved before it sets the blur.
    let older = saved["glassStrength"]
        .as_f64()
        .map(|strength| strength * 10.0);
    let blur = saved["glassTuning"]["blurDp"]
        .as_f64()
        .or(older)
        .unwrap_or(5.0);
    look.set_glass_blur_dp(blur.clamp(0.0, MOST_BLUR) as f32);

    let (window, online) = (app.as_weak(), online.clone());
    look.on_save(move || {
        let app = window.unwrap();
        let mut store = online.store();
        save(&app.global::<Look>(), &mut store.settings);
        if let Err(problem) = store.settings.save() {
            eprintln!("appearance: {problem:#}");
        }
    });

    let window = app.as_weak();
    look.on_accent_code(move |code| {
        let app = window.unwrap();
        let look = app.global::<Look>();
        let Some(color) = color_code(&code) else {
            return;
        };
        look.set_custom_accent(color);
        look.set_accent("custom".into());
        look.invoke_save();
    });

    follow_computer(app);
}

/// "#2B45D8", "2b45d8" or "#25d": a colour code as typed, opaque.
fn color_code(code: &str) -> Option<slint::Color> {
    let hex = code.trim().trim_start_matches('#');
    let hex: String = match hex.len() {
        3 => hex.chars().flat_map(|c| [c, c]).collect(),
        6 => hex.to_owned(),
        _ => return None,
    };
    let rgb = u32::from_str_radix(&hex, 16).ok()?;
    Some(slint::Color::from_argb_encoded(0xff00_0000 | rgb))
}

fn code_of(color: slint::Color) -> String {
    format!(
        "#{:02X}{:02X}{:02X}",
        color.red(),
        color.green(),
        color.blue()
    )
}

fn save(look: &Look, file: &mut JsonFile) {
    let look = json!({
        "theme": look.get_theme().as_str(),
        "palette": look.get_palette().as_str(),
        "accent": look.get_accent().as_str(),
        "accentColor": code_of(look.get_custom_accent()),
        "sidebarCollapsed": look.get_sidebar_collapsed(),
        "welcomed": look.get_welcomed(),
        "fullScreenTheme": look.get_full_screen_theme().as_str(),
        "liquidGlass": look.get_liquid_glass(),
        "visualizer": look.get_visualizer(),
        "glassTuning": { "blurDp": look.get_glass_blur_dp() },
    });
    file.set(KEY, look);
}

/// The saved choice, or the first one if it isn't a choice any more.
fn one_of<'a>(choices: &[&'a str], saved: &Value) -> &'a str {
    let known = choices.iter().find(|choice| saved == **choice);
    known.unwrap_or(&choices[0])
}

/// High contrast and reduced motion, looked at again each time Ciel comes to the front.
/// shortcut: Windows only, macOS and Linux follow when Ciel is made ready for them.
fn follow_computer(app: &App) {
    let read = |app: &App| {
        #[cfg(windows)]
        {
            let look = app.global::<Look>();
            look.set_contrast(ciel_platform::windows::wants_contrast());
            look.set_still(ciel_platform::windows::wants_stillness());
        }
        #[cfg(not(windows))]
        let _ = app;
    };
    read(app);
    let window = app.as_weak();
    app.window().on_winit_window_event(move |_, event| {
        if let (WindowEvent::Focused(true), Some(app)) = (event, window.upgrade()) {
            read(&app);
        }
        EventResult::Propagate
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_codes_read_as_typed() {
        let blue = slint::Color::from_rgb_u8(0x2b, 0x45, 0xd8);
        assert_eq!(color_code("#2B45D8"), Some(blue));
        assert_eq!(color_code(" 2b45d8 "), Some(blue));
        assert_eq!(
            color_code("#fff"),
            Some(slint::Color::from_rgb_u8(255, 255, 255))
        );
        assert_eq!(code_of(blue), "#2B45D8");
        for bad in ["", "#12345", "blue", "#gggggg"] {
            assert_eq!(color_code(bad), None, "{bad}");
        }
    }

    #[test]
    fn an_unknown_choice_becomes_the_first() {
        assert_eq!(one_of(&THEMES, &json!("dark")), "dark");
        for unknown in [json!("sepia"), json!(3), Value::Null] {
            assert_eq!(one_of(&THEMES, &unknown), "system");
        }
    }
}
