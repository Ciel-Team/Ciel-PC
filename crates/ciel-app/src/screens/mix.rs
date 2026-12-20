//! The Automix overview: asks the player how the mix goes, and draws both songs' sound.

mod wave;

use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use slint::{ComponentHandle, Image};

use super::{Screen, clock, list, song};
use crate::{
    App, Mix, MixDeck, Music, Pages, Toast,
    player::{Overview, Side},
};
use wave::Stretch;

/// 2.x's name for having read about Automix's use of memory.
const WARNED: &str = "ciel:automix-memory-warning";
/// How long it waits for a mix to show before it says there is none.
const PATIENCE: Duration = Duration::from_millis(2500);

#[derive(Default)]
struct Desk {
    opened: Option<Instant>,
    /// A mix has been shown as it played; it stays until the overview is closed.
    held: bool,
    /// What each deck's picture is of, drawn or on its way.
    drawn: [Option<(String, Stretch)>; 2],
}

type Shared = Arc<Mutex<Desk>>;

fn open(desk: &Shared) -> MutexGuard<'_, Desk> {
    desk.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn join(app: &App, screen: &Screen) {
    let desk = Shared::default();
    let view = app.global::<Mix>();
    view.set_warned(screen.online.store().settings.get(WARNED).is_some());
    let online = screen.online.clone();
    view.on_save_warned(move || {
        let mut store = online.store();
        store.settings.set(WARNED, true.into());
        if let Err(problem) = store.settings.save() {
            eprintln!("automix: {problem:#}");
        }
    });
    let (on, window) = (desk.clone(), app.as_weak());
    view.on_open(move || {
        let mut desk = open(&on);
        (desk.opened, desk.held) = (Some(Instant::now()), false);
        drop(desk);
        window.unwrap().global::<Mix>().invoke_look();
    });
    let (window, player) = (app.as_weak(), screen.player.clone());
    view.on_look(move || {
        let (window, desk) = (window.clone(), desk.clone());
        player.overview(move |seen| {
            let _ = window.upgrade_in_event_loop(move |app| show(&app, &desk, seen));
        });
    });
}

fn show(app: &App, shared: &Shared, seen: Option<Overview>) {
    let pages = app.global::<Pages>();
    if pages.get_dialog() != "mix" {
        return;
    }
    let view = app.global::<Mix>();
    let mut desk = open(shared);
    let seen = seen.filter(|seen| seen.live || !desk.held);
    let Some(seen) = seen else {
        view.set_progress(-1.0);
        let waited = desk.opened.is_some_and(|at| at.elapsed() > PATIENCE);
        let off = !app.global::<Music>().get_now().automix;
        if !desk.held && (waited || off) {
            pages.set_dialog("".into());
            let toast = app.global::<Toast>();
            toast.invoke_say("No Automix transition coming up".into());
        }
        return;
    };
    desk.held |= seen.live;
    let picture = &seen.picture;
    view.set_progress(seen.progress.map_or(-1.0, |at| at as f32));
    let marks: Vec<f32> = picture.marks.iter().map(|mark| *mark as f32).collect();
    view.set_marks(list(marks));
    view.set_length(length(picture.beats, picture.out.1 - picture.out.0).into());
    let sides = [
        (&seen.out, picture.out, true),
        (&seen.inn, picture.inn, false),
    ];
    for (side, (from, to), leaving) in sides {
        let stretch = Stretch {
            from,
            to,
            seconds: side.seconds,
            leaving,
            swaps: picture.beats > 0,
        };
        let key = (side.song.is_some()).then(|| (side.track.video_id.clone(), stretch));
        let drawn = &mut desk.drawn[usize::from(!leaving)];
        let same = *drawn == key;
        let before = if same {
            read(&view, leaving)
        } else {
            MixDeck::default()
        };
        write(&view, leaving, deck(side, leaving, before));
        if !same {
            if let Some(of) = key.clone() {
                draw(app, shared, &seen, of, side.track.thumbnail.clone());
            }
            *drawn = key;
        }
    }
}

fn read(view: &Mix, leaving: bool) -> MixDeck {
    if leaving {
        view.get_leaving()
    } else {
        view.get_coming()
    }
}

fn write(view: &Mix, leaving: bool, deck: MixDeck) {
    if leaving {
        view.set_leaving(deck);
    } else {
        view.set_coming(deck);
    }
}

/// Draws one song's sound away from the window; it stays away when it can't be had.
fn draw(app: &App, shared: &Shared, seen: &Overview, of: (String, Stretch), art: Option<String>) {
    let (window, shared, decode) = (app.as_weak(), shared.clone(), seen.decoder());
    thread::spawn(move || {
        let frames = match decode(&of.0) {
            Ok(frames) => frames,
            Err(problem) => return eprintln!("automix overview: {}: {problem:#}", of.0),
        };
        let pixels = of.1.draw(&frames, &wave::palette(art.as_deref()));
        let _ = window.upgrade_in_event_loop(move |app| {
            let leaving = of.1.leaving;
            if open(&shared).drawn[usize::from(!leaving)] == Some(of) {
                let view = app.global::<Mix>();
                let mut deck = read(&view, leaving);
                (deck.wave, deck.ready) = (Image::from_rgba8_premultiplied(pixels), true);
                write(&view, leaving, deck);
            }
        });
    });
}

fn deck(side: &Side, leaving: bool, before: MixDeck) -> MixDeck {
    let item = song(&side.track);
    let known = side.song.as_deref();
    // The tempo where it is mixed: a song may end at another than it starts.
    let tempo = known.and_then(|song| match leaving {
        true => song.as_outgoing().bpm,
        false => song.bpm,
    });
    let tempo = tempo.map(|bpm| format!("{} bpm", bpm.round()));
    let camelot = known.and_then(|song| song.camelot);
    let key = camelot.map(|key| format!("{}{}", key.num, key.letter));
    MixDeck {
        title: item.title,
        artist: item.detail,
        art: item.art,
        tempo: tempo.unwrap_or_default().into(),
        key: key.unwrap_or_default().into(),
        key_color: camelot.map(wave::key_color).unwrap_or_default(),
        duration: clock(side.seconds).into(),
        analysed: known.is_some(),
        ready: before.ready,
        wave: before.wave,
    }
}

fn length(beats: u32, seconds: f64) -> String {
    let bars = (f64::from(beats) / 4.0).round().max(1.0);
    if beats == 0 {
        format!("{} sec", seconds.round().max(1.0))
    } else if bars == 1.0 {
        "1 Bar".into()
    } else {
        format!("{bars} Bars")
    }
}

#[cfg(test)]
mod tests {
    use super::length;

    #[test]
    fn a_mix_is_told_in_bars_when_it_has_a_beat() {
        assert_eq!(length(64, 30.0), "16 Bars");
        assert_eq!(length(4, 2.0), "1 Bar");
        assert_eq!(length(0, 12.2), "12 sec");
    }
}
