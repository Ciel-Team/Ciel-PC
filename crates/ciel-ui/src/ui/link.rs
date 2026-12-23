//! Phones and TVs paired through Ciel Link: their state, actions and rows in the Devices
//! menu.

use ciel_runtime::link::{Paired, View};
use dioxus::{core::spawn_forever, prelude::*};

use crate::i18n::{fill, tr};
use crate::{
    icons::Icon,
    state::{SavedChanged, use_runtime},
    ui::{
        devices::{Heading, Row},
        toast::{Toasts, use_toasts},
    },
};

/// Link as it is now.
#[derive(Clone, Copy)]
pub struct Linked(pub Signal<View>);

pub fn use_link() {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let mut saved = use_context::<SavedChanged>().0;
    let mut linked = use_signal({
        let runtime = runtime.clone();
        move || runtime.link().view()
    });
    use_context_provider(move || Linked(linked));
    use_future(move || {
        let mut heard = runtime.link().watch();
        async move {
            loop {
                let view = heard.borrow_and_update().clone();
                if view.library != linked.peek().library {
                    saved += 1;
                }
                if view.received > linked.peek().received {
                    toasts.say(tr("A file arrived in Local Music").to_owned());
                }
                linked.set(view);
                if heard.changed().await.is_err() {
                    break;
                }
            }
        }
    });
}

/// Calls another device in the background, then reports `done` or the error. Keeps
/// running if the menu closes.
pub fn call(
    toasts: Toasts,
    done: Option<String>,
    work: impl FnOnce() -> anyhow::Result<()> + Send + 'static,
) {
    spawn_forever(async move {
        match tokio::task::spawn_blocking(work).await {
            Ok(Ok(())) => done.into_iter().for_each(|done| toasts.say(done)),
            Ok(Err(problem)) => toasts.say(format!("{problem:#}")),
            Err(problem) => eprintln!("link: {problem}"),
        }
    });
}

pub fn symbol(kind: &str) -> &'static str {
    match kind {
        "tv" => "Macwindow",
        "desktop" => "Desktopcomputer",
        _ => "Iphone",
    }
}

fn doing(device: &Paired) -> String {
    match &device.playing {
        Some(song) if song.playing => fill(
            "Playing {title} — {artist}",
            &[("title", &song.title), ("artist", &song.artist)],
        ),
        Some(song) => fill("Paused on {title}", &[("title", &song.title)]),
        None => tr("Press to play this there").to_owned(),
    }
}

/// The paired TVs in the Devices menu.
#[component]
pub fn Tvs(onclose: EventHandler<()>) -> Element {
    let Linked(linked) = use_context();
    let runtime = use_runtime();
    let toasts = use_toasts();
    let tvs: Vec<Paired> = linked()
        .devices
        .into_iter()
        .filter(|device| device.kind == "tv")
        .collect();
    // Each TV is asked what it is playing when the menu opens. One that does not answer
    // shows an error when clicked.
    use_hook(|| {
        for id in tvs.iter().map(|tv| tv.id.clone()) {
            let link = runtime.link().clone();
            spawn(async move {
                let _ = tokio::task::spawn_blocking(move || link.look(&id)).await;
            });
        }
    });
    if tvs.is_empty() {
        return rsx! {};
    }
    rsx! {
        Heading { {tr("Your TVs")} }
        for tv in tvs {
            div { key: "{tv.id}",
                Row {
                    symbol: symbol(&tv.kind),
                    title: tv.name.clone(),
                    subtitle: doing(&tv),
                    onpress: {
                        let (link, id) = (runtime.link().clone(), tv.id.clone());
                        move |()| {
                            let (link, id) = (link.clone(), id.clone());
                            call(toasts, None, move || link.play_on(&id));
                            onclose.call(());
                        }
                    },
                }
                if let Some(song) = &tv.playing {
                    div { class: "flex justify-center gap-4 py-1",
                        for (action, glyph, label) in [
                            ("previous", "BackwardEndFill", tr("Previous on the TV")),
                            ("toggle", if song.playing { "PauseFill" } else { "PlayFill" }, tr("Play or pause on the TV")),
                            ("next", "ForwardEndFill", tr("Next on the TV")),
                        ] {
                            button {
                                key: "{action}",
                                r#type: "button",
                                class: "grid size-8 place-items-center rounded-full text-primary hover:bg-white/8",
                                "aria-label": label,
                                onclick: {
                                    let (link, id) = (runtime.link().clone(), tv.id.clone());
                                    move |_| {
                                        let (link, id) = (link.clone(), id.clone());
                                        call(toasts, None, move || link.control(&id, action));
                                    }
                                },
                                Icon { name: glyph, size: 18 }
                            }
                        }
                    }
                }
            }
        }
    }
}
