//! The Audio Pipeline, as 2.x's dialog lays it out (Track Info, Decoder, Resampler,
//! DSP & Mixer, Output Device), one row a stage.
//! shortcut: one line a stage and no animated flow, from what the window already shows;
//! give the engine a report of its own when someone wants the bit-exact verdict.

use slint::{ComponentHandle, ModelRc, VecModel};

use super::Screen;
use crate::{App, InfoRow, Music, Pipeline, Sound};

pub(super) fn join(app: &App, screen: &Screen) {
    let (window, player) = (app.as_weak(), screen.player.clone());
    app.global::<Pipeline>().on_open(move || {
        let app = window.unwrap();
        let rows: Vec<InfoRow> = stages(&app, player.output.get())
            .into_iter()
            .map(row)
            .collect();
        app.global::<Pipeline>()
            .set_rows(ModelRc::new(VecModel::from(rows)));
    });
}

fn row((label, value): (&str, String)) -> InfoRow {
    InfoRow {
        label: label.into(),
        value: value.into(),
        copies: false,
    }
}

fn stages(app: &App, output: String) -> Vec<(&'static str, String)> {
    let now = app.global::<Music>().get_now();
    let sound = app.global::<Sound>();
    let track = now.stream.to_string();
    let rate = ciel_audio::RATE / 1000;
    let from = track
        .split(" · ")
        .find(|part| part.ends_with("kHz"))
        .unwrap_or("The song’s rate")
        .to_owned();
    let effects = [
        (sound.get_equalizer(), "Equalizer"),
        (sound.get_spatial(), "Spatial"),
        (sound.get_eight_d(), "8D"),
        (sound.get_reverb(), "Reverb"),
    ];
    let effects: Vec<_> = effects
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, name)| *name)
        .collect();
    let mut mixer = vec![format!(
        "{}%",
        if now.muted {
            0
        } else {
            (now.volume * 100.0).round() as i32
        }
    )];
    if now.automix {
        mixer.push("Automix".into());
    } else if now.crossfade > 0 {
        mixer.push(format!("Crossfade {} s", now.crossfade));
    }
    match (sound.get_exclusive(), effects.is_empty()) {
        (true, _) => mixer.push("Effects stand aside for exclusive output".into()),
        (false, true) => {}
        (false, false) => mixer.push(effects.join(", ")),
    }
    vec![
        (
            "Track Info",
            if track.is_empty() {
                "Measuring the stream…".into()
            } else {
                track
            },
        ),
        ("Decoder", "Symphonia, Opus by ropus · 32-bit float".into()),
        ("Resampler", format!("{from} → {rate} kHz · sinc")),
        ("DSP & Mixer", mixer.join(" · ")),
        (
            "Output Device",
            if output.is_empty() {
                "System Default · Windows mixer".into()
            } else {
                output
            },
        ),
    ]
}
