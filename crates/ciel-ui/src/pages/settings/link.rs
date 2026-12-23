//! The Ciel Link part of Connect to Phone: pairing by code, files and libraries, TVs and
//! computers.

use std::path::PathBuf;

use ciel_runtime::link::{Nearby, Paired, Showing};
use dioxus::prelude::*;
use qrcode::{Color, QrCode};

use super::kit::{
    CONTROL_ROW, FOOTER, GROUP, HEADING, INPUT, PRIMARY_BUTTON, ROW_DETAIL, ROW_ICON, ROW_TEXT,
    SECONDARY_BUTTON, Toggle,
};
use crate::i18n::{fill, tr};
use crate::{
    icons::Icon,
    state::use_runtime,
    ui::{
        link::{Linked, call, symbol},
        toast::use_toasts,
    },
};

const SOUND: [&str; 10] = [
    "mp3", "m4a", "aac", "flac", "wav", "ogg", "opus", "alac", "aiff", "aif",
];

#[component]
pub fn LinkedDevices() -> Element {
    let runtime = use_runtime();
    let Linked(linked) = use_context();
    let view = linked();
    let [receiving, sharing, relaying] = [(); 3].map(|()| runtime.clone());
    rsx! {
        h2 { class: HEADING, {tr("Files, TVs and Computers")} }
        section { class: GROUP,
            Toggle {
                label: tr("Receive Files"),
                detail: tr("Paired devices can send songs into Local Music, over this network or Bluetooth."),
                icon: "ArrowDownCircle",
                checked: view.receive,
                onchange: move |on| receiving.link().set_receive(on),
            }
            Toggle {
                label: tr("Share My Library"),
                detail: tr("Paired devices can add your liked songs, albums and artists to theirs."),
                icon: "MusicNoteSquareStackFill",
                checked: view.share,
                onchange: move |on| sharing.link().set_share(on),
            }
            Toggle {
                label: tr("Reach From Anywhere"),
                detail: tr("Paired phones can control this computer away from home, through ciel.party. Files never go that way."),
                icon: "Globe",
                checked: view.relay,
                onchange: move |on| relaying.link().set_relay(on),
            }
            // Phones are listed under "Your Phones".
            for device in view.devices.iter().filter(|d| d.kind != "phone").cloned() {
                Device { key: "{device.id}", device }
            }
            if let Some(sending) = &view.sending {
                div { class: CONTROL_ROW, role: "status",
                    span { class: ROW_ICON, Icon { name: "ArrowUpCircle", size: 18 } }
                    span { class: ROW_TEXT,
                        span { {fill("Sending to {to}", &[("to", &sending.to)])} }
                        span { class: ROW_DETAIL, "{sending.name} · {sending.percent}%" }
                    }
                }
            }
        }
        section { class: "{GROUP} mt-3",
            EnterCode {}
        }
        p { class: FOOTER,
            {tr("Files go directly between devices. For Bluetooth, pair them in system settings.")}
        }
    }
}

/// Sending files to a paired device and taking its library.
#[component]
pub(super) fn LinkActions(id: String) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let send = {
        let (link, id) = (runtime.link().clone(), id.clone());
        move |_| {
            let (link, id) = (link.clone(), id.clone());
            spawn(async move {
                let chosen = rfd::AsyncFileDialog::new()
                    .set_title(tr("Send music"))
                    .add_filter(tr("Music"), &SOUND)
                    .pick_files()
                    .await;
                let Some(chosen) = chosen else { return };
                let files: Vec<PathBuf> = chosen.iter().map(|f| f.path().to_owned()).collect();
                call(toasts, Some(tr("Sent").to_owned()), move || {
                    link.send(&id, &files).map(|_| ())
                });
            });
        }
    };
    let sync = {
        let (link, id) = (runtime.link().clone(), id);
        move |_| {
            let (link, id) = (link.clone(), id.clone());
            call(toasts, Some(tr("Libraries synced").to_owned()), move || {
                link.sync(&id)
            });
        }
    };
    rsx! {
        button { r#type: "button", class: "{SECONDARY_BUTTON} inline-flex items-center gap-1.5", onclick: send,
            Icon { name: "SquareAndArrowUp", size: 14 }
            {tr("Send Files")}
        }
        button { r#type: "button", class: "{SECONDARY_BUTTON} inline-flex items-center gap-1.5", onclick: sync,
            Icon { name: "ArrowClockwise", size: 14 }
            {tr("Sync")}
        }
    }
}

/// A paired device and what can be done with it.
#[component]
pub(super) fn Device(device: Paired) -> Element {
    let runtime = use_runtime();
    let kind = match device.kind.as_str() {
        "tv" => "TV",
        "desktop" => tr("Computer"),
        _ => tr("Phone"),
    };
    let state = if device.connected {
        "connected"
    } else {
        "paired"
    };
    let remove = {
        let (link, id) = (runtime.link().clone(), device.id.clone());
        move |_| link.remove(&id)
    };
    rsx! {
        div { class: "{CONTROL_ROW} flex-wrap",
            span { class: ROW_ICON, Icon { name: symbol(&device.kind), size: 18 } }
            span { class: ROW_TEXT,
                span { "{device.name}" }
                span { class: ROW_DETAIL, "{kind}, {state}" }
            }
            span { class: "flex gap-1.5",
                LinkActions { id: device.id }
                button { r#type: "button", class: SECONDARY_BUTTON, onclick: remove, {tr("Remove")} }
            }
        }
    }
}

/// A QR code as one SVG path (one unit per square) and its width including the quiet
/// border.
fn squares(text: &str) -> Option<(String, usize)> {
    let code = QrCode::new(text).ok()?;
    let width = code.width();
    let path = code
        .to_colors()
        .into_iter()
        .enumerate()
        .filter(|(_, color)| *color == Color::Dark)
        .map(|(at, _)| format!("M{} {}h1v1h-1z", at % width + 4, at / width + 4))
        .collect();
    Some((path, width + 8))
}

/// The code this computer shows, for a phone to scan or type.
#[component]
pub(super) fn ShowCode(showing: Option<Showing>) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let shown = showing.is_some();
    let press = move |_| {
        let link = runtime.link().clone();
        if shown {
            link.hide_code();
        } else {
            call(toasts, None, move || link.show_code());
        }
    };
    let qr = showing.as_ref().and_then(|showing| squares(&showing.link));
    rsx! {
        div { class: CONTROL_ROW,
            span { class: ROW_ICON, Icon { name: "Iphone", size: 18 } }
            span { class: ROW_TEXT,
                span { {tr("Pair with a Code")} }
                span { class: ROW_DETAIL, {tr("Scan it with the phone’s camera, or type the code in Ciel.")} }
            }
            button {
                r#type: "button",
                class: if shown { SECONDARY_BUTTON } else { PRIMARY_BUTTON },
                onclick: press,
                if shown { {tr("Done")} } else { {tr("Show Code")} }
            }
        }
        if let Some(showing) = showing {
            div { class: "flex flex-wrap items-center gap-5 px-4 pb-4",
                if let Some((path, side)) = qr {
                    svg {
                        class: "size-[180px] flex-none rounded-[12px] bg-white",
                        view_box: "0 0 {side} {side}",
                        role: "img",
                        "aria-label": tr("Pairing QR code"),
                        path { d: "{path}", fill: "black" }
                    }
                }
                div {
                    div { class: "font-mono text-[26px] tracking-[0.2em] text-primary", "{showing.code}" }
                    div { class: ROW_DETAIL,
                        if showing.address.is_empty() {
                            {tr("No network: pair the two in Bluetooth settings, then scan.")}
                        } else {
                            {fill("Address {address}", &[("address", &showing.address)])}
                        }
                    }
                }
            }
        }
    }
}

/// Types in the code another device shows, such as a TV's.
#[component]
fn EnterCode() -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let mut address = use_signal(String::new);
    let mut code = use_signal(String::new);
    let mut nearby = use_signal(Vec::<Nearby>::new);
    let look = {
        let runtime = runtime.clone();
        use_callback(move |()| {
            let link = runtime.link().clone();
            spawn(async move {
                if let Ok(found) = tokio::task::spawn_blocking(move || link.nearby()).await {
                    nearby.set(found);
                }
            });
        })
    };
    use_hook(|| look.call(()));
    let pair = move |_| {
        let (link, at, typed) = (runtime.link().clone(), address(), code());
        code.set(String::new());
        call(toasts, Some(tr("Linked").to_owned()), move || {
            link.pair(&at, &typed).map(|_| ())
        });
    };
    rsx! {
        div { class: CONTROL_ROW,
            span { class: ROW_ICON, Icon { name: "Macwindow", size: 18 } }
            span { class: ROW_TEXT,
                span { {tr("Link a TV")} }
                span { class: ROW_DETAIL, {tr("On the TV: Settings › Connected devices. Type what it shows.")} }
            }
        }
        div { class: "flex flex-wrap gap-1.5 pb-3 pl-[54px] pr-4",
                input {
                    class: INPUT,
                    "aria-label": tr("Address"),
                    placeholder: tr("Address"),
                    value: "{address}",
                    onkeydown: crate::keys::stay,
                    oninput: move |event| address.set(event.value()),
                }
                input {
                    class: "{INPUT} font-mono",
                    "aria-label": tr("Code"),
                    placeholder: tr("Code"),
                    maxlength: "6",
                    value: "{code}",
                    onkeydown: crate::keys::stay,
                    oninput: move |event| code.set(event.value()),
                }
                button {
                    r#type: "button",
                    class: PRIMARY_BUTTON,
                    disabled: address().trim().is_empty() || code().trim().len() != 6,
                    onclick: pair,
                    {tr("Link")}
                }
        }
        div { class: "flex flex-wrap items-center gap-2 pb-3 pl-[54px] pr-4",
            for found in nearby() {
                button {
                    key: "{found.address}",
                    r#type: "button",
                    class: SECONDARY_BUTTON,
                    onclick: move |_| address.set(found.address.clone()),
                    "{found.name}"
                }
            }
            button {
                r#type: "button",
                class: "type-footnote text-secondary underline",
                onclick: move |_| look.call(()),
                {tr("Look again")}
            }
        }
    }
}
