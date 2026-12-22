//! The switches of Account & Integrations, Content Preference and Playback that Ciel
//! Desktop has, kept under its names for them.

use ciel_core::choices::{
    self, HIDE_AI_MUSIC, PREFER_MUSIC_ONLY, PREMIUM_AUDIO, SHARE_HISTORY, SYNC_SONG,
};
use ciel_platform::startup;
use serde_json::json;
use slint::ComponentHandle;

use super::Screen;
use crate::{App, Preferences, Toast};

/// Not one of the settings: the computer's own list of what to open says whether it is on.
const SIGN_IN: &str = "openAtSignIn";

/// Each switch: its name in Ciel Desktop's settings, and where it reaches.
const SWITCHES: [(&str, Option<&std::sync::atomic::AtomicBool>); 7] = [
    ("hideAiMusic", Some(&HIDE_AI_MUSIC)),
    ("preferMusicOnly", Some(&PREFER_MUSIC_ONLY)),
    ("shareHistory", Some(&SHARE_HISTORY)),
    ("premiumAudio", Some(&PREMIUM_AUDIO)),
    ("showNerdStats", None),
    ("syncSong", Some(&SYNC_SONG)),
    ("announceSongs", None),
];

pub(super) fn join(app: &App, screen: &Screen) {
    let kept = |key: &str, otherwise: bool| {
        let store = screen.online.store();
        store
            .settings
            .get(key)
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(otherwise)
    };
    for (key, choice) in SWITCHES {
        let otherwise = choice.is_some_and(choices::on);
        show(app, key, kept(key, otherwise));
    }
    listenbrainz(app, screen);
    open_at_sign_in(app, &screen.online.app_id(), None);

    let on = screen.clone();
    app.global::<Preferences>().on_set(move |key, value| {
        let app = on.window.unwrap();
        if key == SIGN_IN {
            return open_at_sign_in(&app, &on.online.app_id(), Some(value));
        }
        on.online.keep(&key, json!(value));
        show(&app, &key, value);
    });
}

/// Changes it if asked to, then shows how it really is.
fn open_at_sign_in(app: &App, app_id: &str, wanted: Option<bool>) {
    if let Some(on) = wanted
        && let Err(problem) = startup::set_opens_at_sign_in(app_id, on)
    {
        let problem = format!("That couldn’t be changed: {problem:#}");
        app.global::<Toast>().invoke_say(problem.into());
    }
    let view = app.global::<Preferences>();
    view.set_open_at_sign_in(startup::opens_at_sign_in(app_id));
}

fn show(app: &App, key: &str, value: bool) {
    if let Some((_, Some(choice))) = SWITCHES.iter().find(|(name, _)| *name == key) {
        choices::set(choice, value);
    }
    let view = app.global::<Preferences>();
    match key {
        "hideAiMusic" => view.set_hide_ai_music(value),
        "preferMusicOnly" => view.set_prefer_music_only(value),
        "shareHistory" => view.set_share_history(value),
        "premiumAudio" => view.set_premium_audio(value),
        "showNerdStats" => view.set_show_nerd_stats(value),
        "syncSong" => view.set_sync_song(value),
        "announceSongs" => view.set_announce_songs(value),
        _ => {}
    }
}

pub(super) const LISTENBRAINZ: &str = "listenBrainzToken";
const LISTENBRAINZ_USER: &str = "listenBrainzUser";

/// ListenBrainz: the token is checked and kept sealed; `scrobbling` sends the plays.
fn listenbrainz(app: &App, screen: &Screen) {
    let user = screen
        .online
        .store()
        .settings
        .get(LISTENBRAINZ_USER)
        .and_then(|u| u.as_str().map(str::to_owned));
    let view = app.global::<Preferences>();
    view.set_listenbrainz_user(user.unwrap_or_default().into());
    let on = screen.clone();
    view.on_listenbrainz_token(move |token| {
        let token = token.trim().to_owned();
        on.away(
            move |online| {
                let user = ciel_core::scrobble::user_of(&token)?;
                online.keep_secret(LISTENBRAINZ, &token)?;
                online.keep(LISTENBRAINZ_USER, json!(user));
                Ok(user)
            },
            move |app, kept| {
                let view = app.global::<Preferences>();
                match kept {
                    Ok(user) => {
                        view.set_listenbrainz_user(user.into());
                        view.set_listenbrainz_problem("".into());
                    }
                    Err(problem) => view.set_listenbrainz_problem(format!("{problem:#}").into()),
                }
            },
        );
    });
    let on = screen.clone();
    view.on_listenbrainz_forget(move || {
        let _ = on.online.keep_secret(LISTENBRAINZ, "");
        on.online.keep(LISTENBRAINZ_USER, serde_json::Value::Null);
        on.window
            .unwrap()
            .global::<Preferences>()
            .set_listenbrainz_user("".into());
    });
}
