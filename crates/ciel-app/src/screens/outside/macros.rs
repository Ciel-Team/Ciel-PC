//! What the extra windows share with the main one: its globals, copied over, and their
//! buttons, passed back.

/// The extra windows have globals of their own, so this copies the main window's.
macro_rules! copy {
    ($from:expr, $to:expr) => {{
        let (from, to) = (&$from, &$to);
        let (music, copy) = (from.global::<Music>(), to.global::<Music>());
        copy.set_now(music.get_now());
        copy.set_queue(music.get_queue());
        copy.set_liked(music.get_liked());
        let (outside, copy) = (from.global::<Outside>(), to.global::<Outside>());
        copy.set_hidden(outside.get_hidden());
        copy.set_has_next(outside.get_has_next());
        copy.set_can_rate(outside.get_can_rate());
        copy.set_can_radio(outside.get_can_radio());
        copy.set_radio(outside.get_radio());
        copy.set_light_taskbar(outside.get_light_taskbar());
        let loaded = from.global::<Pictures>().get_loaded();
        to.global::<Pictures>().set_loaded(loaded);
        let look = to.global::<Look>();
        look.set_theme("dark".into());
        look.set_still(from.global::<Look>().get_still());
    }};
}

macro_rules! pass {
    ($main:expr, $window:expr, $global:ident, $button:ident, $does:ident $(, $value:ident)*) => {
        let main = $main.clone();
        $window.global::<$global>().$button(move |$($value),*| {
            main.unwrap().global::<$global>().$does($($value),*)
        });
    };
}

/// And sends their buttons to the main window's.
macro_rules! connect {
    ($hub:expr, $window:expr) => {{
        let (main, window) = (&$hub.screen.window, &$window);
        pass!(main, window, Music, on_play_pause, invoke_play_pause);
        pass!(main, window, Music, on_next, invoke_next);
        pass!(main, window, Music, on_back, invoke_back);
        pass!(main, window, Music, on_seek, invoke_seek, to);
        pass!(main, window, Music, on_set_volume, invoke_set_volume, to);
        pass!(main, window, Music, on_mute, invoke_mute);
        pass!(main, window, Music, on_shuffle, invoke_shuffle);
        pass!(main, window, Music, on_repeat, invoke_repeat);
        pass!(main, window, Music, on_like, invoke_like);
        pass!(main, window, Music, on_jump, invoke_jump, place);
        pass!(main, window, Music, on_start_radio, invoke_start_radio, id);
        pass!(
            main,
            window,
            Music,
            on_open_song_page,
            invoke_open_song_page,
            id,
            kind
        );
        pass!(
            main,
            window,
            Pictures,
            on_find,
            invoke_find,
            address,
            width,
            now
        );
        pass!(main, window, Outside, on_open, invoke_open);
        pass!(main, window, Outside, on_hide, invoke_hide);
        pass!(main, window, Outside, on_quit, invoke_quit);
    }};
}
