//! Settings › Playback › Exclusive audio output (Windows).

use std::time::Duration;

use ciel_runtime::player::{Device, outputs, read_exclusive, read_exclusive_device};
use dioxus::prelude::*;

use super::super::kit::{CONTROL_ROW, FOOTER, GROUP, HEADING, LiquidSwitch, ROW_DETAIL, ROW_ICON};
use crate::i18n::tr;
use crate::{
    icons::Icon,
    state::use_runtime,
    ui::{form::Select, lossless::LosslessWave},
};

/// The value meaning "the Windows default device".
const DEFAULT: &str = "__auto__";

/// The list entries: default, each device and its type, and the chosen one if it is gone.
fn options(devices: &[Device], chosen: Option<&str>) -> Vec<(String, String)> {
    let mut all = vec![(DEFAULT.to_owned(), tr("Windows default output").to_owned())];
    for device in devices {
        let tags = [
            device
                .external
                .then_some(if device.usb { "USB" } else { tr("External") }),
            device.bluetooth.then_some("Bluetooth"),
            device.default.then_some(tr("Default")),
        ];
        let tags: Vec<&str> = tags.into_iter().flatten().collect();
        let label = match tags.is_empty() {
            true => device.name.clone(),
            false => format!("{} · {}", device.name, tags.join(", ")),
        };
        all.push((device.id.clone(), label));
    }
    if let Some(chosen) = chosen
        && !devices.iter().any(|device| device.id == chosen)
    {
        all.push((
            chosen.to_owned(),
            tr("Disconnected / unsupported device").to_owned(),
        ));
    }
    all
}

#[component]
pub fn Exclusive() -> Element {
    let runtime = use_runtime();
    let mut on = use_signal({
        let runtime = runtime.clone();
        move || read_exclusive(&runtime.online().store())
    });
    let mut chosen = use_signal({
        let runtime = runtime.clone();
        move || read_exclusive_device(&runtime.online().store())
    });
    let mut status = use_signal(String::new);
    let mut devices = use_signal(Vec::<Device>::new);
    let look = use_callback(move |()| {
        spawn(async move {
            if let Ok(found) = tokio::task::spawn_blocking(outputs).await
                && *devices.peek() != found
            {
                devices.set(found);
            }
        });
    });
    use_future({
        let runtime = runtime.clone();
        move || {
            let runtime = runtime.clone();
            async move {
                // The player opens the output on its own thread, so check while this is
                // shown.
                let mut turn = 0_u32;
                loop {
                    let said = runtime.player().output.get();
                    if *status.peek() != said {
                        status.set(said);
                    }
                    // Refresh the device list every four seconds.
                    if turn.is_multiple_of(8) {
                        look.call(());
                    }
                    turn = turn.wrapping_add(1);
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
            }
        }
    });
    let list = devices.read();
    let gone = chosen
        .read()
        .as_ref()
        .is_some_and(|chosen| !list.iter().any(|device| device.id == *chosen));
    let summary = match () {
        () if !on() => tr("Off — standard system audio mixer").to_owned(),
        () if !status.read().is_empty() => status(),
        () if list.is_empty() => tr("No Windows audio outputs found").to_owned(),
        () if gone => tr("Selected output is disconnected").to_owned(),
        () => tr("Standby — attempts exclusive output on supported tracks").to_owned(),
    };
    let choices = options(&list, chosen.read().as_deref());
    let value = chosen().unwrap_or_else(|| DEFAULT.to_owned());
    let set = runtime.clone();
    rsx! {
        div { class: "mt-5",
            h2 { class: HEADING, {tr("Exclusive audio output")} }
            section { class: GROUP,
                label { class: CONTROL_ROW,
                    span { class: ROW_ICON, "aria-hidden": "true", LosslessWave {} }
                    span { class: "flex-1",
                        span { class: "block", {tr("WASAPI Exclusive")} }
                        span { class: ROW_DETAIL, {tr("Open the selected Windows output in exclusive mode at Ciel’s 48 kHz.")} }
                    }
                    LiquidSwitch {
                        label: tr("WASAPI Exclusive"),
                        checked: on(),
                        onchange: move |to| {
                            runtime.player().set_exclusive(to);
                            on.set(to);
                        },
                    }
                }
                label { class: CONTROL_ROW,
                    span { class: ROW_ICON, "aria-hidden": "true", Icon { name: "SpeakerWave2", size: 18 } }
                    span { class: "flex-1", {tr("Output DAC / Speaker")} }
                    Select {
                        label: tr("Output DAC / Speaker"),
                        value,
                        options: choices,
                        onchange: move |next: String| {
                            let next = (next != DEFAULT).then_some(next);
                            set.player().set_exclusive_device(next.clone());
                            chosen.set(next);
                        },
                    }
                }
                div { class: CONTROL_ROW,
                    span { class: ROW_ICON, "aria-hidden": "true", Icon { name: "ArrowClockwise", size: 18 } }
                    span { class: "flex-1",
                        span { class: "block", {tr("Status")} }
                        span { class: "mt-0.5 block type-caption-1 font-normal text-secondary", "{summary}" }
                    }
                    button {
                        r#type: "button",
                        class: "cursor-pointer rounded-[6px] bg-quaternary px-2.5 py-1 type-caption-1 text-primary hover:brightness-125",
                        onclick: move |_| look.call(()),
                        {tr("Refresh")}
                    }
                }
            }
            p { class: FOOTER,
                {tr("Takes over the device: no volume or effects. Falls back if a format won’t work.")}
            }
        }
    }
}
