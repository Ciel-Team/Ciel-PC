//! Joins the bare test screen to the player. Phase 3 replaces both with the real screens.

use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
};

use anyhow::Result;
use ciel_core::{
    model::Track,
    player::{Entry, Move, Repeat, Source, SourceKind},
    youtube::{self, Account, Channel, YouTube},
};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel, Weak};

use crate::{
    App, Playing, Row,
    online::Online,
    player::{Now, Player, Shown},
};

/// What the rows on screen stand for.
#[derive(Clone, Default)]
struct Held(Arc<Mutex<Lists>>);

#[derive(Default)]
struct Lists {
    results: Vec<Track>,
    channels: Vec<Channel>,
    playing: Option<Track>,
}

impl Held {
    fn get(&self) -> MutexGuard<'_, Lists> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Keep the player: the music stops when it goes.
pub fn join(app: &App, online: &Online) -> Result<Arc<Player>> {
    let held = Held::default();
    let (window, lists) = (app.as_weak(), held.clone());
    let player = Arc::new(Player::start(online.clone(), move |shown| {
        let lists = lists.clone();
        let _ = window.upgrade_in_event_loop(move |app| show(&app, shown, &lists));
    })?);
    player_buttons(app, &player, &held);
    search(app, online, &held, &player);
    account(app, online, &held, &player);
    Ok(player)
}

fn show(app: &App, shown: Shown, lists: &Held) {
    match shown {
        Shown::Now(now) => {
            let liked = app.get_now().liked && now.track == lists.get().playing;
            app.set_now(playing(&now, liked));
            lists.get().playing = now.track;
        }
        Shown::Queue(entries, at) => {
            let row = |(place, entry): (usize, &Entry)| Row {
                current: place == at,
                detail: format!("{} · {:?}", entry.track.artist_line(), entry.tier).into(),
                title: entry.track.title.as_str().into(),
            };
            app.set_queue(rows(entries.iter().enumerate().map(row)));
        }
    }
}

fn playing(now: &Now, liked: bool) -> Playing {
    let track = now.track.clone().unwrap_or_default();
    Playing {
        artist: track.artist_line().into(),
        title: track.title.into(),
        playing: now.playing,
        loading: now.loading,
        position: now.position as i32,
        duration: now.duration as i32,
        volume: now.volume as f32,
        muted: now.muted,
        shuffle: now.shuffle,
        repeat: format!("{:?}", now.repeat).to_lowercase().into(),
        autoplay: now.autoplay,
        crossfade: now.crossfade as i32,
        radio: now.radio,
        liked,
        problem: now.problem.clone().unwrap_or_default().into(),
        web_address: youtube::web_address(&track.video_id).into(),
    }
}

fn rows(rows: impl Iterator<Item = Row>) -> ModelRc<Row> {
    ModelRc::new(rows.collect::<VecModel<_>>())
}

fn player_buttons(app: &App, player: &Arc<Player>, held: &Held) {
    /// Gives a button its own handle to the player.
    macro_rules! on {
        ($button:ident, |$player:ident $(, $value:ident)*| $does:expr) => {
            let $player = player.clone();
            app.$button(move |$($value),*| $does);
        };
    }
    on!(on_play_pause, |player| player.play_pause());
    on!(on_next, |player| player.edit(|queue, _| queue.next(false)));
    on!(on_back, |player| player.edit(|queue, at| queue.back(at)));
    on!(on_seek, |player, to| player.seek(to.into()));
    on!(on_set_volume, |player, volume| player
        .set_volume(volume.into()));
    on!(on_mute, |player| player.mute());
    on!(on_set_crossfade, |player, seconds| player
        .set_crossfade(seconds.into()));
    on!(on_jump, |player, row| player
        .edit(move |queue, _| queue.jump(row as usize)));
    on!(on_remove, |player, row| player.edit(move |queue, _| {
        queue.remove(row as usize);
        Move::Stay
    }));
    on!(on_shuffle, |player| player.edit(|queue, _| {
        queue.toggle_shuffle();
        Move::Stay
    }));
    on!(on_repeat, |player| player.edit(|queue, _| {
        queue.set_repeat(match queue.repeat() {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        });
        Move::Stay
    }));
    on!(on_autoplay, |player| player.edit(|queue, _| {
        queue.set_autoplay(!queue.has_autoplay());
        Move::Stay
    }));
    let (window, lists) = (app.as_weak(), held.clone());
    on!(on_radio, |player| {
        let playing = lists.get().playing.clone();
        match (window.unwrap().get_now().radio, playing) {
            (false, Some(track)) => player.start_radio(track),
            _ => player.edit(|queue, _| {
                queue.stop_radio();
                Move::Stay
            }),
        }
    });
}

fn search(app: &App, online: &Online, held: &Held, player: &Arc<Player>) {
    let source = |title: &str| Source {
        title: title.to_owned(),
        kind: SourceKind::Search,
        id: None,
    };
    let (window, lists, ask) = (app.as_weak(), held.clone(), online.clone());
    app.on_search(move |words| {
        let lists = lists.clone();
        let find = move |youtube: &YouTube| youtube.search_songs(&words);
        answer(&window, &ask, find, move |app, found| {
            let row = |track: &Track| Row {
                current: false,
                detail: track.artist_line().into(),
                title: track.title.as_str().into(),
            };
            app.set_results(rows(found.iter().map(row)));
            lists.get().results = found;
        });
    });
    let (lists, plays) = (held.clone(), player.clone());
    app.on_play_result(move |row| {
        let tracks = lists.get().results.clone();
        let source = source("Search");
        plays.edit(move |queue, _| queue.play_list(tracks, row as usize, &source));
    });
    let (lists, adds) = (held.clone(), player.clone());
    app.on_queue_result(move |row| {
        let track = lists.get().results.get(row as usize).cloned();
        adds.edit(move |queue, _| queue.add(track.into_iter().collect(), None, false));
    });
}

fn account(app: &App, online: &Online, held: &Held, player: &Arc<Player>) {
    let refresh = {
        let (window, online, lists) = (app.as_weak(), online.clone(), held.clone());
        move || show_channels(&window, &online, &lists)
    };
    refresh();

    let (window, ask, lists) = (app.as_weak(), online.clone(), held.clone());
    app.on_like(move || {
        let liked = !window.unwrap().get_now().liked;
        let Some(track) = lists.get().playing.clone() else {
            return;
        };
        let like = move |y: &YouTube| y.set_like(&track.video_id, liked.then_some(true));
        answer(&window, &ask, like, move |app, ()| {
            let mut now = app.get_now();
            now.liked = liked;
            app.set_now(now);
        });
    });

    let (window, ask, plays) = (app.as_weak(), online.clone(), player.clone());
    let (lists, shows) = (held.clone(), refresh.clone());
    app.on_choose_channel(move |row| {
        let channel = lists.get().channels.get(row as usize).cloned();
        if let (Some(channel), Some(cookies)) = (channel, ask.cookies()) {
            tell(&window.unwrap(), ask.sign_in(cookies, &channel));
            plays.account_changed();
            shows();
        }
    });

    let (window, ask, plays, shows) = (
        app.as_weak(),
        online.clone(),
        player.clone(),
        refresh.clone(),
    );
    app.on_sign_out(move || {
        tell(&window.unwrap(), ask.sign_out());
        plays.account_changed();
        shows();
    });

    #[cfg(windows)]
    sign_in(app, online, player, refresh);
    #[cfg(not(windows))]
    {
        let window = app.as_weak();
        app.on_sign_in(move || {
            let app = window.unwrap();
            app.set_notice("Signing in only works on Windows so far.".into());
        });
    }
}

#[cfg(windows)]
fn sign_in(
    app: &App,
    online: &Online,
    player: &Arc<Player>,
    refresh: impl Fn() + Clone + Send + 'static,
) {
    use std::{cell::RefCell, rc::Rc};

    use crate::sign_in::{SignInWindow, empty_folder};

    let open: Rc<RefCell<Option<SignInWindow>>> = Rc::default();
    let (window, online, player) = (app.as_weak(), online.clone(), player.clone());
    let folder = empty_folder(online.profile());
    app.on_sign_in(move || {
        let (app, ask, plays) = (window.unwrap(), online.clone(), player.clone());
        let (here, shows, app_window) = (open.clone(), refresh.clone(), window.clone());
        let opened = SignInWindow::open(folder.clone(), move |cookies| {
            // Later, since this window's own timer is running right now.
            let Some(sign_in) = here.take() else { return };
            let _ = slint::spawn_local(async move { sign_in.close() });
            let (online, plays, shows) = (ask.clone(), plays.clone(), shows.clone());
            app_window.unwrap().set_notice("Signing in…".into());
            let sign_in = move |_: &YouTube| online.sign_in_first(cookies);
            answer(&app_window, &ask, sign_in, move |_, ()| {
                plays.account_changed();
                shows();
            });
        });
        match opened {
            Ok(sign_in) => drop(open.replace(Some(sign_in))),
            problem => tell(&app, problem.map(drop)),
        }
    });
}

/// Lists the channels to choose from, or none when nobody is signed in.
fn show_channels(window: &Weak<App>, online: &Online, held: &Held) {
    let (asks, lists, chosen) = (online.clone(), held.clone(), online.account());
    let find = move |youtube: &YouTube| match youtube.cookies() {
        Some(cookies) => Ok(asks.accounts(&cookies)?.list),
        None => Ok(Vec::new()),
    };
    answer(window, online, find, move |app, accounts: Vec<Account>| {
        let channels: Vec<Channel> = accounts.into_iter().flat_map(|a| a.channels).collect();
        let names = channels
            .iter()
            .map(|channel| SharedString::from(&channel.name));
        app.set_channels(ModelRc::new(names.collect::<VecModel<_>>()));
        let chosen = channels.iter().position(|channel| channel.id == chosen);
        app.set_channel(chosen.unwrap_or(0) as i32);
        lists.get().channels = channels;
    });
}

/// Asks YouTube away from the window, then shows the answer or the problem in it.
fn answer<T: Send + 'static>(
    window: &Weak<App>,
    online: &Online,
    question: impl FnOnce(&YouTube) -> Result<T> + Send + 'static,
    show: impl FnOnce(&App, T) + Send + 'static,
) {
    let (window, online) = (window.clone(), online.clone());
    thread::spawn(move || {
        let found = online.youtube().and_then(|youtube| question(&youtube));
        let _ = window.upgrade_in_event_loop(move |app| match found {
            Ok(found) => {
                app.set_notice("".into());
                show(&app, found);
            }
            problem => tell(&app, problem.map(drop)),
        });
    });
}

fn tell(app: &App, done: Result<()>) {
    let notice = done.err().map(|problem| format!("{problem:#}"));
    app.set_notice(notice.unwrap_or_default().into());
}
