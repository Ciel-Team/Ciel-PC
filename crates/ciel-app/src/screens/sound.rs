//! Audio Lab and exclusive output on the Sound and Downloads page.

use std::time::Duration;

use ciel_audio::lab::{PRESETS, ROOMS, Settings};
use serde_json::json;
use slint::{ComponentHandle, Timer, TimerMode};

use super::{Screen, list};
use crate::{App, Pages, Sound as View, player};

/// How often the page reads what the output is doing.
const LOOK: Duration = Duration::from_secs(1);

pub(super) fn join(app: &App, screen: &Screen) {
    let store = screen.online.store();
    let (lab, exclusive) = (player::read_lab(&store), player::read_exclusive(&store));
    drop(store);
    let view = app.global::<View>();
    show(&view, &lab);
    view.set_exclusive(exclusive);

    let on = screen.clone();
    view.on_changed(move || {
        let app = on.window.unwrap();
        apply(&on, &app, gather(&app.global::<View>()));
    });
    let on = screen.clone();
    view.on_reset(move || apply(&on, &on.window.unwrap(), Settings::default()));
    let on = screen.clone();
    view.on_preset(move |name| {
        let app = on.window.unwrap();
        let mut lab = gather(&app.global::<View>());
        if let Some((_, bands)) = PRESETS.iter().find(|(preset, _)| *preset == name.as_str()) {
            lab.bands = bands.to_vec();
        }
        apply(&on, &app, lab);
    });
    let on = screen.clone();
    view.on_room(move |name| {
        let app = on.window.unwrap();
        let mut lab = gather(&app.global::<View>());
        if let Some((_, [size, damping, mix, pre_delay])) =
            ROOMS.iter().find(|(room, _)| *room == name.as_str())
        {
            (lab.reverb_room_size, lab.reverb_damping) = (*size, *damping);
            (lab.reverb_mix, lab.reverb_pre_delay) = (*mix, *pre_delay);
        }
        apply(&on, &app, lab);
    });
    let on = screen.clone();
    view.on_set_band(move |at, gain| {
        let app = on.window.unwrap();
        let mut lab = gather(&app.global::<View>());
        if let Some(band) = lab.bands.get_mut(at as usize) {
            *band = gain;
        }
        apply(&on, &app, lab);
    });
    let on = screen.clone();
    view.on_set_exclusive(move |exclusive| {
        on.window.unwrap().global::<View>().set_exclusive(exclusive);
        on.player.set_exclusive(exclusive);
    });

    // The player opens the output on its own thread, so the page looks while it is open.
    let (window, player) = (app.as_weak(), screen.player.clone());
    let timer = Box::leak(Box::new(Timer::default()));
    timer.start(TimerMode::Repeated, LOOK, move || {
        let Some(app) = window.upgrade() else { return };
        if app.global::<Pages>().get_page() != "/settings/sound" {
            return;
        }
        let view = app.global::<View>();
        let said = player.output.get();
        let text = match (said.is_empty(), view.get_exclusive()) {
            (false, _) => said,
            (true, true) => "Ready: tried when a song plays".to_owned(),
            (true, false) => "Off: Windows mixes Ciel with other apps".to_owned(),
        };
        view.set_output(text.into());
    });
}

fn apply(screen: &Screen, app: &App, lab: Settings) {
    let lab = lab.normalized();
    show(&app.global::<View>(), &lab);
    screen.player.set_lab(lab);
}

/// 2.x's names for the choices, as serde writes them.
fn name<T: serde::Serialize>(choice: T) -> slint::SharedString {
    json!(choice).as_str().unwrap_or_default().into()
}

fn pick<T: serde::de::DeserializeOwned + Default>(name: &str) -> T {
    serde_json::from_value(json!(name)).unwrap_or_default()
}

fn show(view: &View<'_>, lab: &Settings) {
    view.set_spatial(lab.spatial);
    view.set_spatial_mode(name(lab.spatial_mode));
    view.set_spatial_amount(lab.spatial_amount);
    view.set_crossfeed_cutoff(lab.crossfeed_cutoff);
    view.set_crossfeed_feed(lab.crossfeed_feed);
    view.set_speaker_angle(lab.speaker_angle);
    view.set_eight_d(lab.eight_d);
    view.set_eight_d_speed(lab.eight_d_speed);
    view.set_eight_d_depth(lab.eight_d_depth);
    view.set_reverb(lab.reverb);
    view.set_reverb_mix(lab.reverb_mix);
    view.set_reverb_room_size(lab.reverb_room_size);
    view.set_reverb_damping(lab.reverb_damping);
    view.set_reverb_wet(lab.reverb_wet);
    view.set_reverb_dry(lab.reverb_dry);
    view.set_reverb_width(lab.reverb_width);
    view.set_reverb_pre_delay(lab.reverb_pre_delay);
    view.set_reverb_low_cut(lab.reverb_low_cut);
    view.set_equalizer(lab.equalizer);
    view.set_equalizer_mode(name(lab.equalizer_mode));
    view.set_tone_x(lab.tone_x);
    view.set_tone_y(lab.tone_y);
    view.set_tone_focused(lab.tone_focused);
    view.set_balance(lab.balance);
    view.set_speed(lab.speed);
    view.set_pitch(lab.pitch);
    view.set_keep_pitch(lab.keep_pitch);
    view.set_bands(list(lab.bands.iter().copied()));
}

fn gather(view: &View<'_>) -> Settings {
    use slint::Model;
    Settings {
        spatial: view.get_spatial(),
        spatial_mode: pick(&view.get_spatial_mode()),
        spatial_amount: view.get_spatial_amount(),
        crossfeed_cutoff: view.get_crossfeed_cutoff(),
        crossfeed_feed: view.get_crossfeed_feed(),
        speaker_angle: view.get_speaker_angle(),
        eight_d: view.get_eight_d(),
        eight_d_speed: view.get_eight_d_speed(),
        eight_d_depth: view.get_eight_d_depth(),
        reverb: view.get_reverb(),
        reverb_mix: view.get_reverb_mix(),
        reverb_room_size: view.get_reverb_room_size(),
        reverb_damping: view.get_reverb_damping(),
        reverb_wet: view.get_reverb_wet(),
        reverb_dry: view.get_reverb_dry(),
        reverb_width: view.get_reverb_width(),
        reverb_pre_delay: view.get_reverb_pre_delay(),
        reverb_low_cut: view.get_reverb_low_cut(),
        equalizer: view.get_equalizer(),
        equalizer_mode: pick(&view.get_equalizer_mode()),
        tone_x: view.get_tone_x(),
        tone_y: view.get_tone_y(),
        tone_focused: view.get_tone_focused(),
        balance: view.get_balance(),
        speed: view.get_speed(),
        pitch: view.get_pitch(),
        keep_pitch: view.get_keep_pitch(),
        bands: view.get_bands().iter().collect(),
    }
}
