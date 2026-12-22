//! Search settings: a row matches its title, its words or what is inside it, as the
//! desktop's SettingsPage matches ("Equalizer" finds Sound and Downloads).

use slint::{ComponentHandle, ModelRc, VecModel};

use crate::{App, SettingsSearch};

/// In the order of the entries in `ui/pages/settings.slint`.
const WORDS: [&str; 11] = [
    "account integrations youtube history premium audio opus listenbrainz last.fm lastfm resonance scrobbling scrobble",
    "listen together party friends invite jam",
    "ciel connect phone remote pair devices",
    "addons sources jiosaavn",
    "playback autoplay crossfade automix blend length stats for nerds sync song",
    "sound downloads exclusive output wasapi dac speaker audio lab equalizer reverb 8d spatial speed pitch tempo local music folders lyrics",
    "content preference feed countries region ai music hide music only videos",
    "ai models stems karaoke artwork sharpening text understanding studio",
    "appearance theme colors palette accent artwork animated full screen theme glassy visualizer bars lyrics discord signatures",
    "desktop system tray taskbar player start up sign in login notification new song",
    "replay listening history statistics",
];

pub(super) fn join(app: &App) {
    let window = app.as_weak();
    app.global::<SettingsSearch>().on_search(move |text| {
        let shown = matches(&text);
        let view = window.unwrap();
        let view = view.global::<SettingsSearch>();
        view.set_nothing(!shown.contains(&true));
        view.set_shown(ModelRc::new(VecModel::from(shown)));
    });
}

fn matches(text: &str) -> Vec<bool> {
    let wanted = text.trim().to_lowercase();
    WORDS
        .iter()
        .map(|words| wanted.split_whitespace().all(|word| words.contains(word)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inside_words_find_their_row() {
        assert_eq!(matches("equalizer").iter().position(|&m| m), Some(5));
        assert_eq!(matches("stats nerds").iter().position(|&m| m), Some(4));
        assert!(!matches("zzz").contains(&true));
    }
}
