//! Up Next: the queued songs, then AutoPlay's. Drag rows to reorder.

use ciel_core::clock;
use ciel_core::player::{Entry, Repeat, Tier};
use dioxus::prelude::*;

use crate::i18n::{fill, tr};
use crate::{
    icons::Icon,
    state::{Heard, use_runtime},
    ui::automix::{TurnOn, use_turn_on_automix},
    ui::{
        art::TrackArt,
        pill_scroll::PillScrollArea,
        popover::{MenuHeader, MenuItem, MenuSeparator, Popover},
    },
};

const CIRCLE: &str = "grid size-8 flex-none place-items-center rounded-full bg-quinary text-primary transition-colors duration-100 hover:bg-quaternary";
/// A switch that is on is filled, which shows whatever colour the icons are.
const LIT: &str = "grid size-8 flex-none place-items-center rounded-full bg-key text-white";
const ROW: &str = "group/row relative grid h-[55px] grid-cols-[40px_minmax(0,1fr)_40px] items-center gap-x-3 rounded-row px-2.5 [contain:layout_style] [content-visibility:auto] [contain-intrinsic-size:auto_55px] hover:bg-quinary data-dragging:opacity-40 data-over:before:absolute data-over:before:inset-x-2.5 data-over:before:-top-px data-over:before:border-t-2 data-over:before:border-t-key";

const CROSSFADES: [u32; 5] = [0, 3, 6, 9, 12];

/// The row being dragged, and the one under it.
#[derive(Clone, Copy)]
struct Drag {
    from: Signal<Option<usize>>,
    over: Signal<Option<usize>>,
}

#[component]
pub fn UpNext(
    /// In the side panel, under the window's buttons.
    #[props(default)]
    side: bool,
) -> Element {
    let runtime = use_runtime();
    let TurnOn { turn_on, dialog } = use_turn_on_automix();
    let heard = use_context::<Heard>();
    let from = use_signal(|| None);
    let over = use_signal(|| None);
    use_context_provider(|| Drag { from, over });
    let mut options = use_signal(|| false);
    let (queue, at) = heard.queue.read().clone();
    let (autoplay, repeat, crossfade, automix) = {
        let now = heard.now.read();
        (now.autoplay, now.repeat, now.crossfade, now.automix)
    };
    let playing_from = queue
        .get(at)
        .and_then(|entry| entry.source.as_ref())
        .map(|source| source.title.clone())
        .filter(|title| !title.is_empty());
    let rows: Vec<(usize, Entry)> = queue.into_iter().enumerate().skip(at + 1).collect();
    let can_clear = rows.iter().any(|(_, entry)| entry.tier == Tier::User);
    let empty = rows.is_empty();
    let (ahead, endless): (Vec<_>, Vec<_>) = rows
        .into_iter()
        .partition(|(_, entry)| entry.tier != Tier::Autoplay);
    let waiting = autoplay && repeat == Repeat::Off;
    let top = if side && !cfg!(target_os = "macos") {
        "pt-[52px]"
    } else {
        "pt-[23px]"
    };
    let [clearing, toggling, mixing] = [(); 3].map(|()| runtime.clone());
    let listed = rsx! {
        ol { class: "flex flex-col",
            for (place, entry) in ahead {
                Row { key: "{entry.id}", entry, place }
            }
        }
        if !endless.is_empty() {
            h4 { class: "mx-2.5 mt-[18px] mb-0.5 flex items-center gap-1.5 type-callout-emphasized",
                Icon { name: "Infinity", size: 14 }
                " AutoPlay"
            }
            p { class: "mx-2.5 mb-2 type-callout text-secondary",
                {tr("Similar music, from YouTube Music’s radio.")}
            }
            ol { class: "flex flex-col",
                for (place, entry) in endless {
                    Row { key: "{entry.id}", entry, place }
                }
            }
        }
    };
    rsx! {
        div { class: "flex items-center gap-2 px-5 pb-3 {top}",
            div { class: "flex min-w-0 flex-1 flex-col gap-0.5",
                h3 { class: "type-title-2-emphasized", {tr("Up Next")} }
                if let Some(title) = playing_from {
                    p { class: "truncate type-callout text-secondary", {fill("Playing from {title}", &[("title", &title)])} }
                }
            }
            if can_clear {
                button { class: "mr-1 type-title-3 text-key", onclick: move |_| clearing.clear(), {tr("Clear")} }
            }
            button {
                class: if autoplay { LIT } else { CIRCLE },
                "aria-label": "AutoPlay",
                title: tr("AutoPlay: keep playing similar music when the queue ends"),
                "aria-pressed": "{autoplay}",
                onclick: move |_| toggling.toggle_autoplay(),
                Icon { name: "Infinity", size: 18 }
            }
            button {
                class: if automix { LIT } else { CIRCLE },
                "aria-label": tr("Automix"),
                title: tr("Automix"),
                "aria-pressed": "{automix}",
                onclick: move |_| match automix {
                    true => mixing.player().set_automix(false),
                    false => turn_on.call(()),
                },
                Icon { name: "Waveform", size: 18 }
            }
            button {
                class: CIRCLE,
                "aria-label": tr("Playback options"),
                "aria-haspopup": "menu",
                onclick: move |_| options.set(true),
                Icon { name: "Ellipsis", size: 18 }
            }
            if options() {
                Popover { place: "below-end", label: tr("Playback options"), onclose: move |()| options.set(false),
                    MenuHeader { {tr("Crossfade")} }
                    for seconds in CROSSFADES {
                        MenuItem {
                            key: "{seconds}",
                            checked: !automix && crossfade == f64::from(seconds),
                            onselect: {
                                let runtime = runtime.clone();
                                move |()| {
                                    options.set(false);
                                    runtime.player().set_automix(false);
                                    runtime.player().set_crossfade(f64::from(seconds));
                                }
                            },
                            if seconds == 0 {
                                {tr("Off")}
                            } else {
                                {fill("{seconds} seconds", &[("seconds", &seconds)])}
                            }
                        }
                    }
                    MenuItem {
                        checked: automix,
                        onselect: move |()| {
                            options.set(false);
                            turn_on.call(());
                        },
                        {tr("Automix")}
                    }
                }
            }
        }
        {dialog}
        if empty {
            div { class: "flex flex-1 flex-col items-center justify-center gap-3 px-6 pb-20 text-center type-callout text-secondary",
                p { class: "type-callout-emphasized", {tr("Nothing in Up Next")} }
                p {
                    if waiting {
                        {tr("AutoPlay is finding similar music.")}
                    } else {
                        {tr("Songs you play next appear here.")}
                    }
                }
            }
        } else if side {
            div { class: "min-h-0 flex-1 overflow-y-auto overscroll-contain px-2.5 pb-[120px] [scrollbar-width:thin]",
                {listed}
            }
        } else {
            PillScrollArea { {listed} }
        }
    }
}

#[component]
fn Row(entry: Entry, place: usize) -> Element {
    let runtime = use_runtime();
    let Drag { mut from, mut over } = use_context::<Drag>();
    let mut menu = use_signal(|| false);
    let track = entry.track;
    let [removing, jumping, doubled, dropping, playing, next, dropped] =
        [(); 7].map(|()| runtime.clone());
    let length = track.duration_sec.map(clock).unwrap_or_default();
    let again = track.clone();
    rsx! {
        li {
            class: ROW,
            "data-over": (over() == Some(place)).then_some("true"),
            "data-dragging": (from() == Some(place)).then_some("true"),
            draggable: "true",
            ondragstart: move |_| from.set(Some(place)),
            ondragover: move |event| {
                event.prevent_default();
                if *over.peek() != Some(place) {
                    over.set(Some(place));
                }
            },
            ondragend: move |_| {
                from.set(None);
                over.set(None);
            },
            ondrop: move |event| {
                event.prevent_default();
                if let Some(start) = from.take() {
                    dropping.reorder(start, place);
                }
                over.set(None);
            },
            ondoubleclick: move |_| doubled.jump(place),
            div { class: "relative size-10",
                TrackArt { id: track.video_id.clone(), thumbnail: track.thumbnail.clone(), width: 40 }
                button {
                    class: "ciel-queue-action absolute -top-1.5 -left-1.5 grid size-7 place-items-center rounded-full bg-thick-material text-primary opacity-0 shadow-[0_1px_3px_#0004] [backdrop-filter:blur(10px)] group-hover/row:opacity-100 group-focus-within/row:opacity-100 focus-visible:opacity-100 [@media(hover:none)]:opacity-100",
                    "aria-label": fill("Remove {title}", &[("title", &track.title)]),
                    onclick: move |_| removing.remove(place),
                    Icon { name: "Xmark", size: 12 }
                }
            }
            button {
                class: "flex min-w-0 flex-col text-start",
                "aria-label": fill("Play {title}", &[("title", &track.title)]),
                onclick: move |_| jumping.jump(place),
                span { class: "truncate type-body text-primary", "{track.title}" }
                span { class: "truncate type-body text-secondary", {track.artist_line()} }
            }
            div { class: "relative grid items-center justify-items-end",
                span { class: "ciel-queue-duration type-body tabular-nums text-secondary group-hover/row:invisible group-focus-within/row:invisible group-has-[[data-open]]/row:invisible",
                    "{length}"
                }
                button {
                    class: "ciel-queue-action absolute inset-y-0 right-0 my-auto grid size-7 place-items-center rounded-full text-key opacity-0 group-hover/row:opacity-100 group-focus-within/row:opacity-100 focus-visible:opacity-100 [@media(hover:none)]:opacity-100 data-open:opacity-100",
                    "aria-label": fill("More options for {title}", &[("title", &track.title)]),
                    "aria-haspopup": "menu",
                    "data-open": menu().then_some("true"),
                    onclick: move |_| {
                        let was = *menu.peek();
                        menu.set(!was);
                    },
                    Icon { name: "Ellipsis", size: 16 }
                }
            }
            if menu() {
                Popover { place: "below-end", label: track.title.clone(), onclose: move |()| menu.set(false),
                    MenuItem {
                        onselect: move |()| {
                            menu.set(false);
                            playing.jump(place);
                        },
                        {tr("Play Now")}
                    }
                    MenuItem {
                        onselect: move |()| {
                            menu.set(false);
                            next.remove(place);
                            next.add(vec![again.clone()], true);
                        },
                        {tr("Play Next")}
                    }
                    MenuSeparator {}
                    MenuItem {
                        destructive: true,
                        onselect: move |()| {
                            menu.set(false);
                            dropped.remove(place);
                        },
                        {tr("Remove from Up Next")}
                    }
                }
            }
        }
    }
}
