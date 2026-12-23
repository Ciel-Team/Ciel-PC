//! Where the music plays: this computer or a phone on the network, and pairing.

use ciel_runtime::connect::{Device, View};
use dioxus::prelude::*;

use crate::i18n::{fill, tr};
use crate::{
    icons::Icon,
    nav::{Route, use_nav},
    pages::settings::Which,
    player::FADING,
    state::{SavedChanged, use_runtime},
    ui::{
        link::{Linked, Tvs},
        popover::Popover,
        toast::use_toasts,
    },
};

/// Connect as it is now.
#[derive(Clone, Copy)]
pub struct Phones(pub Signal<View>);

/// Starts Connect and follows what it says.
pub fn use_phones() {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let mut saved = use_context::<SavedChanged>().0;
    let mut phones = use_signal({
        let runtime = runtime.clone();
        move || {
            runtime.connect().start();
            runtime.connect().watch().borrow().clone()
        }
    });
    use_context_provider(move || Phones(phones));
    use_future({
        let runtime = runtime.clone();
        move || {
            let mut heard = runtime.connect().watch();
            async move {
                loop {
                    let view = heard.borrow_and_update().clone();
                    if view.stars != phones.peek().stars {
                        saved += 1;
                    }
                    phones.set(view);
                    if heard.changed().await.is_err() {
                        break;
                    }
                }
            }
        }
    });
    use_future(move || {
        let mut notices = runtime.connect().notices();
        async move {
            while notices.changed().await.is_ok() {
                let text = notices.borrow_and_update().1.clone();
                toasts.say(text);
            }
        }
    });
}

/// What a paired phone is doing, in a line.
pub fn doing(device: &Device) -> String {
    match (&device.song, device.connected) {
        (_, false) => tr("Not on this network").to_owned(),
        (Some(song), _) if device.playing => fill("Playing {song}", &[("song", &song)]),
        _ => tr("Connected").to_owned(),
    }
}

#[component]
pub fn DevicesButton() -> Element {
    let Phones(phones) = use_context();
    let runtime = use_runtime();
    let mut open = use_signal(|| false);
    let view = phones();
    let Linked(linked) = use_context();
    let tv = linked().devices.iter().any(|device| device.kind == "tv");
    if !view.enabled && view.remote.is_none() && !tv {
        return rsx! {};
    }
    rsx! {
        button {
            class: FADING,
            "aria-label": tr("Devices"),
            "aria-pressed": "{view.remote.is_some() || open()}",
            onclick: move |_| {
                // A phone that just joined shows up while it is open.
                runtime.connect().rescan();
                let was = *open.peek();
                open.set(!was);
            },
            Icon {
                name: "Iphone",
                size: 18,
                class: if view.remote.is_some() { "text-[var(--color-key,#fa2d48)]" } else { "" },
            }
        }
        if open() {
            Popover { place: "above-end", label: tr("Devices"), width: "w-[300px]", onclose: move |()| open.set(false),
                Panel { onclose: move |()| open.set(false) }
            }
        }
    }
}

#[component]
fn Panel(onclose: EventHandler<()>) -> Element {
    let Phones(phones) = use_context();
    let runtime = use_runtime();
    let nav = use_nav();
    let view = phones();
    let pick = |wanted: fn(&Device) -> bool| {
        let devices = view.devices.iter().filter(|d| wanted(d));
        devices.cloned().collect::<Vec<_>>()
    };
    let ready = pick(|d| d.paired && d.connected);
    let found = pick(|d| !d.paired);
    let away = pick(|d| d.paired && !d.connected);
    let pairing = view.pairing.clone();
    let computer = if view.form == "desktop" {
        "Desktopcomputer"
    } else {
        "Laptopcomputer"
    };
    let [back, cancel] = [(); 2].map(|()| runtime.clone());
    let note = "px-2 py-1.5 type-footnote text-secondary";
    rsx! {
        div { class: "flex flex-col gap-1 p-2",
            Heading { {tr("Current device")} }
            Row {
                symbol: computer,
                title: tr("This computer"),
                subtitle: view.name.clone(),
                active: view.remote.is_none(),
                onpress: move |()| {
                    back.connect().take_back();
                    onclose.call(());
                },
            }
            if !ready.is_empty() {
                Heading { {tr("Play on")} }
            }
            for device in ready {
                Ready {
                    key: "{device.id}",
                    active: view.remote.as_ref() == Some(&device.id),
                    device,
                    onclose,
                }
            }
            if let Some(pairing) = pairing {
                if matches!(pairing.status, "connecting" | "waiting") {
                    div { class: "mx-1 mt-1 rounded-[12px] bg-white/8 p-3",
                        div { class: "type-footnote text-secondary", {fill("Pairing with {name}", &[("name", &pairing.name)])} }
                        if !pairing.code.is_empty() {
                            div { class: "mt-1 font-mono text-[26px] tracking-[0.2em] text-primary", "{spaced(&pairing.code)}" }
                            div { class: "type-footnote text-secondary",
                                {tr("Check the phone shows the same code, and tap Pair there.")}
                            }
                        } else {
                            svg { class: "mt-2 animate-spin text-secondary", width: "18", height: "18", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", "stroke-linecap": "round", "aria-hidden": "true",
                                path { d: "M21 12a9 9 0 1 1-6.219-8.56" }
                            }
                        }
                        button {
                            class: "mt-2 type-footnote text-secondary underline",
                            onclick: move |_| cancel.connect().cancel_pairing(),
                            {tr("Cancel")}
                        }
                    }
                } else if pairing.status == "declined" {
                    div { class: "mx-1 type-footnote text-secondary", {fill("{name} said no.", &[("name", &pairing.name)])} }
                } else if pairing.status == "failed" {
                    div { class: "mx-1 type-footnote text-secondary",
                        {fill("Couldn’t pair with {name}. {message}", &[("name", &pairing.name), ("message", &pairing.message)])}
                    }
                }
            }
            if !found.is_empty() {
                Heading { {tr("Phones on this network")} }
            }
            for device in found {
                Row {
                    key: "{device.id}",
                    symbol: "Iphone",
                    title: device.name.clone(),
                    subtitle: tr("Pair to play on it"),
                    badge: tr("Pair"),
                    onpress: {
                        let (runtime, id) = (runtime.clone(), device.id);
                        move |()| runtime.connect().pair(&id)
                    },
                }
            }
            if !away.is_empty() {
                Heading { {tr("Paired, not here")} }
            }
            for device in away {
                Row {
                    key: "{device.id}",
                    symbol: "Iphone",
                    title: device.name,
                    subtitle: tr("Open Ciel on it, on this network"),
                    disabled: true,
                }
            }
            if view.devices.is_empty() {
                p { class: note,
                    {tr("Open Ciel on your phone on the same Wi-Fi, hotspot or USB to pair.")}
                }
            }
            Tvs { onclose }
            div { class: "mx-2 my-1 h-px bg-white/10" }
            Row {
                symbol: "Gear",
                title: tr("Connect to Phone Settings"),
                subtitle: tr("Name, paired phones, addons"),
                onpress: move |()| {
                    onclose.call(());
                    nav.go(Route::Setting(Which::Connect));
                },
            }
        }
    }
}

/// The code split in two halves, easier to compare.
fn spaced(code: &str) -> String {
    let half = code.len().min(3);
    format!("{} {}", &code[..half], &code[half..])
}

#[component]
pub fn Heading(children: Element) -> Element {
    rsx! {
        div { class: "px-2 pt-1.5 pb-0.5 type-caption-1-emphasized text-tertiary uppercase", {children} }
    }
}

#[component]
pub fn Row(
    symbol: &'static str,
    #[props(into)] title: String,
    #[props(default, into)] subtitle: String,
    #[props(default)] active: bool,
    #[props(default)] disabled: bool,
    #[props(default)] badge: &'static str,
    #[props(default)] onpress: EventHandler<()>,
) -> Element {
    let round = if active {
        "bg-white/18 text-primary"
    } else {
        "bg-white/8 text-secondary"
    };
    let strong = if active { "font-semibold" } else { "" };
    rsx! {
        button {
            class: "flex w-full items-center gap-3 rounded-[10px] px-2 py-1.5 text-start hover:bg-white/8 disabled:opacity-50 disabled:hover:bg-transparent",
            disabled,
            onclick: move |_| onpress.call(()),
            span { class: "grid size-8 place-items-center rounded-full {round}",
                Icon { name: symbol, size: 18 }
            }
            span { class: "min-w-0 flex-1",
                span { class: "block truncate type-callout {strong} text-primary", "{title}" }
                if !subtitle.is_empty() {
                    span { class: "block type-footnote text-secondary", "{subtitle}" }
                }
            }
            if !badge.is_empty() {
                span { class: "rounded-pill bg-white/12 px-2.5 py-0.5 type-footnote text-primary", "{badge}" }
            } else if active {
                Icon { name: "Checkmark", size: 16, class: "text-primary" }
            }
        }
    }
}

/// A paired phone that is here; its buttons while it is the one playing.
// shortcut: version 2 turned the whole player bar into the phone's controls; here the
// menu has the buttons.
#[component]
fn Ready(device: Device, active: bool, onclose: EventHandler<()>) -> Element {
    let runtime = use_runtime();
    let detail = match active {
        true if device.playing => tr("Playing").to_owned(),
        true => tr("Paused").to_owned(),
        false => doing(&device),
    };
    let toggle = if device.playing {
        "PauseFill"
    } else {
        "PlayFill"
    };
    rsx! {
        Row {
            symbol: "Iphone",
            title: device.name.clone(),
            subtitle: detail,
            active,
            onpress: {
                let (runtime, id) = (runtime.clone(), device.id);
                move |()| {
                    if !active {
                        runtime.connect().play_on(&id);
                        onclose.call(());
                    }
                }
            },
        }
        if active {
            div { class: "flex justify-center gap-4 py-1",
                for (action, symbol, label) in [
                    ("previous", "BackwardEndFill", tr("Previous on the phone")),
                    ("play-pause", toggle, tr("Play or pause on the phone")),
                    ("next", "ForwardEndFill", tr("Next on the phone")),
                ] {
                    button {
                        key: "{action}",
                        class: "grid size-8 place-items-center rounded-full text-primary hover:bg-white/8",
                        "aria-label": label,
                        onclick: {
                            let runtime = runtime.clone();
                            move |_| runtime.connect().control(action)
                        },
                        Icon { name: symbol, size: 18 }
                    }
                }
            }
        }
    }
}
