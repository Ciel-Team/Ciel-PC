//! Settings › Add-ons: the servers you added to search for songs.
//!
//! shortcut: the platform switches are not shown: JioSaavn is not included and YouTube
//! Music is always on.

use ciel_core::{
    addons::{Addon, Choices, Health},
    choices::{IN_PARTY, on},
};
use ciel_runtime::online::Online;
use dioxus::prelude::*;
use serde_json::Value;

use super::kit::{FOOTER, Frame, GROUP, HEADING, LiquidSwitch, ROW, ROW_DETAIL, ROW_TEXT, Toggle};
use crate::i18n::{fill, tr};
use crate::{
    icons::Icon,
    state::use_runtime,
    ui::{
        dialog::{ConfirmDialog, Dialog, DialogButton, FIELD},
        form::Select,
        toast::use_toasts,
    },
};

const PLAIN: &str = "relative grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-3 px-4 py-[11px] type-title-3 hairline-[52px]";

const ICON_BUTTON: &str = "grid size-7 place-items-center rounded-full text-secondary hover:bg-quaternary disabled:opacity-30 disabled:hover:bg-transparent";

type Edit = Box<dyn FnOnce(&mut Vec<Addon>)>;

/// Changes the saved list and returns the new one.
fn change(online: &Online, change: impl FnOnce(&mut Vec<Addon>)) -> Result<Vec<Addon>, String> {
    let mut addons = online.addons();
    change(&mut addons);
    let saved = online.save_addons(&addons);
    saved.map_err(|problem| {
        fill(
            "That couldn’t be saved: {problem}",
            &[("problem", &format!("{problem:#}"))],
        )
    })?;
    Ok(online.addons())
}

#[component]
pub fn Addons() -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let mut addons = use_signal({
        let runtime = runtime.clone();
        move || runtime.online().addons()
    });
    let mut adding = use_signal(|| false);
    let apply = use_callback({
        let runtime = runtime.clone();
        move |edit: Edit| match change(runtime.online(), edit) {
            Ok(now) => addons.set(now),
            Err(problem) => toasts.say(problem),
        }
    });
    let count = addons.read().len();
    rsx! {
        Frame { title: tr("Addons"),
            Playing {}
            h2 { class: HEADING, {tr("Your Addons")} }
            section { class: GROUP,
                for (at, addon) in addons().into_iter().enumerate() {
                    Row { key: "{addon.id}", addon, at, last: at + 1 == count, apply }
                }
                button {
                    r#type: "button",
                    class: "{ROW} w-full cursor-pointer gap-3 text-start",
                    onclick: move |_| adding.set(true),
                    span { class: "grid size-7 flex-none place-items-center rounded-full bg-key-bg text-white", "aria-hidden": "true",
                        Icon { name: "Plus", size: 16 }
                    }
                    span { class: ROW_TEXT,
                        span { class: "text-key", {tr("Add an Addon")} }
                        span { class: ROW_DETAIL, {tr("Point Ciel at an addon server you host or were given a link to")} }
                    }
                }
            }
            p { class: FOOTER,
                {tr("A server you host or were linked to, asked in order before YouTube Music.")}
            }
            if adding() {
                Add {
                    onclose: move |()| {
                        adding.set(false);
                        addons.set(runtime.online().addons());
                    },
                }
            }
        }
    }
}

/// How songs are taken from the add-ons.
#[component]
fn Playing() -> Element {
    let runtime = use_runtime();
    let mut choices = use_signal({
        let runtime = runtime.clone();
        move || runtime.online().addon_choices()
    });
    let keep = use_callback(move |next: Choices| {
        runtime.online().set_addon_choices(next);
        choices.set(next);
    });
    let now = choices();
    let in_party = on(&IN_PARTY);
    let waiting = match in_party {
        true => tr("Off while you’re in a Listen Together party."),
        false => {
            tr("Wait for addons before a song starts. Off, the fastest plays, then a better copy.")
        }
    };
    let lengths = (0..=10)
        .map(|seconds| {
            let said = if seconds == 5 {
                "{seconds} s (default)"
            } else {
                "{seconds} s"
            };
            (seconds.to_string(), fill(said, &[("seconds", &seconds)]))
        })
        .collect::<Vec<_>>();
    rsx! {
        section { class: GROUP,
            Toggle {
                label: tr("Play From Addons"),
                detail: tr("Play a song from an addon when it has it, in its best quality."),
                checked: now.play_from_addons,
                onchange: move |on| keep.call(Choices { play_from_addons: on, ..now }),
            }
            Toggle {
                label: tr("Direct Source Stream"),
                detail: waiting,
                checked: now.direct_source_stream && !in_party,
                disabled: in_party,
                onchange: move |on| keep.call(Choices { direct_source_stream: on, ..now }),
            }
            div { class: PLAIN,
                span { class: "min-w-0", {tr("Track Length Tolerance")} }
                Select {
                    label: tr("Track length tolerance"),
                    value: format!("{:.0}", now.length_slack_sec),
                    options: lengths,
                    onchange: move |picked: String| {
                        if let Ok(seconds) = picked.parse() {
                            keep.call(Choices { length_slack_sec: seconds, ..now });
                        }
                    },
                }
            }
        }
        p { class: FOOTER,
            {tr("How far an addon’s copy may run from the song’s length and still count as the same recording. Larger accepts more matches; smaller is stricter. The default is 5 seconds. When a song plays from YouTube, the addons keep looking, and a lossless copy, or one clearly better than YouTube’s, takes over. Upgrade Quality and Revert to Original in the song’s menu do it by hand.")}
        }
    }
}

#[component]
fn Row(addon: Addon, at: usize, last: bool, apply: Callback<Edit>) -> Element {
    let runtime = use_runtime();
    let mut removing = use_signal(|| false);
    let name = addon.name();
    let enabled = addon.enabled;
    let asked = addon.clone();
    let checked = use_resource(use_reactive!(|(enabled,)| {
        let (runtime, asked) = (runtime.clone(), asked.clone());
        async move {
            if !enabled {
                return None;
            }
            let check = move || runtime.online().servers.check(&asked);
            tokio::task::spawn_blocking(check).await.ok()
        }
    }));
    let checked = checked.read().clone().flatten();
    let (dot, tone, line) = match (&checked, enabled) {
        (_, false) => ("bg-tertiary", "", tr("Off").to_owned()),
        (None, true) => ("bg-tertiary", "", tr("Checking…").to_owned()),
        (Some(found), true) => match &found.health {
            Health::Working(None) => ("bg-green", "", tr("Working").to_owned()),
            Health::Working(Some(detail)) => (
                "bg-green",
                "",
                fill("Working · {detail}", &[("detail", &detail)]),
            ),
            Health::Rejected(reason) => ("bg-red", "text-red", reason.clone()),
            Health::Silent(reason) => (
                "bg-tertiary",
                "",
                fill("Not answering: {reason}", &[("reason", &reason)]),
            ),
        },
    };
    let verified = checked.as_ref().is_some_and(|found| found.verified);
    let qualities = checked.map(|found| found.qualities).unwrap_or_default();
    let first = qualities.first().map(|(value, _)| value.clone());
    let picked = addon.other.get("pickedQuality").and_then(Value::as_str);
    let picked = picked.map(str::to_owned).or_else(|| first.clone());
    rsx! {
        div { class: "{ROW} flex-wrap gap-y-2",
            div { class: "flex min-w-0 flex-1 items-start gap-3",
                span { class: "mt-[7px] size-2 flex-none rounded-full {dot}", "aria-hidden": "true" }
                div { class: "{ROW_TEXT} min-w-0",
                    span { class: "truncate", "{name}" }
                    span { class: "{ROW_DETAIL} truncate", "{addon.host()}" }
                    span { class: "{ROW_DETAIL} {tone}", "{line}" }
                    if verified {
                        span { class: ROW_DETAIL, {tr("Asks for Ciel verification")} }
                    }
                }
            }
            div { class: "flex flex-none items-center gap-1.5",
                if !qualities.is_empty() {
                    Select {
                        label: fill("Quality for {name}", &[("name", &name)]),
                        value: picked.unwrap_or_default(),
                        options: qualities,
                        onchange: move |value: String| {
                            let usual = first.as_deref() == Some(value.as_str());
                            apply.call(Box::new(move |all| {
                                let Some(addon) = all.get_mut(at) else {
                                    return;
                                };
                                match usual {
                                    true => addon.other.remove("pickedQuality"),
                                    false => addon.other.insert("pickedQuality".into(), value.into()),
                                };
                            }));
                        },
                    }
                }
                button {
                    r#type: "button", class: ICON_BUTTON, "aria-label": tr("Ask it earlier"), disabled: at == 0,
                    onclick: move |_| apply.call(Box::new(move |all| all.swap(at, at - 1))),
                    Icon { name: "ChevronUp", size: 16 }
                }
                button {
                    r#type: "button", class: ICON_BUTTON, "aria-label": tr("Ask it later"), disabled: last,
                    onclick: move |_| apply.call(Box::new(move |all| all.swap(at, at + 1))),
                    Icon { name: "ChevronDown", size: 16 }
                }
                button {
                    r#type: "button", class: ICON_BUTTON, "aria-label": fill("Remove {name}", &[("name", &name)]),
                    onclick: move |_| removing.set(true),
                    Icon { name: "Trash", size: 15 }
                }
                LiquidSwitch {
                    label: fill("Use {name}", &[("name", &name)]),
                    checked: addon.enabled,
                    onchange: move |on| apply.call(Box::new(move |all| {
                        if let Some(addon) = all.get_mut(at) {
                            addon.enabled = on;
                        }
                    })),
                }
            }
            if removing() {
                ConfirmDialog {
                    title: fill("Remove {name}?", &[("name", &name)]),
                    description: tr("Ciel stops asking it for songs. You can add it again with its URL."),
                    confirm: tr("Remove"),
                    onconfirm: move |()| {
                        removing.set(false);
                        apply.call(Box::new(move |all| {
                            all.remove(at);
                        }));
                    },
                    oncancel: move |()| removing.set(false),
                }
            }
        }
    }
}

/// Asks for an add-on's address and identifies it before saving it.
#[component]
fn Add(onclose: EventHandler<()>) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let mut typed = use_signal(String::new);
    let mut checking = use_signal(|| false);
    let mut problem = use_signal(|| None::<String>);
    let add = use_callback(move |()| {
        let address = typed.peek().trim().to_owned();
        if address.is_empty() || *checking.peek() {
            return;
        }
        checking.set(true);
        let online = runtime.online().clone();
        spawn(async move {
            let added = tokio::task::spawn_blocking(move || online.add_addon(&address)).await;
            checking.set(false);
            match added {
                Ok(Ok(name)) => {
                    toasts.say(fill("Added {name}", &[("name", &name)]));
                    onclose.call(());
                }
                Ok(Err(why)) => problem.set(Some(format!("{why:#}"))),
                Err(why) => eprintln!("add-on: {why}"),
            }
        });
    });
    let empty = typed.read().trim().is_empty();
    rsx! {
        Dialog {
            title: tr("Add an Addon"),
            description: tr("Paste the addon’s address or its manifest.json link."),
            onclose,
            actions: rsx! {
                DialogButton { onclick: move |()| onclose.call(()), {tr("Cancel")} }
                DialogButton { primary: true, disabled: empty || checking(), onclick: move |()| add.call(()),
                    if checking() { {tr("Checking…")} } else { {tr("Add")} }
                }
            },
            div { class: "flex flex-col gap-1.5",
                input {
                    class: FIELD,
                    r#type: "url",
                    placeholder: "https://addon.example.com",
                    value: "{typed}",
                    spellcheck: "false",
                    autocomplete: "off",
                    "aria-label": tr("Addon URL"),
                    "aria-invalid": problem.read().is_some(),
                    onmounted: move |event| async move {
                        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                        let _ = event.set_focus(true).await;
                    },
                    onkeydown: move |event| {
                        crate::keys::stay(event.clone());
                        if event.key() == Key::Named(NamedKey::Enter) {
                            add.call(());
                        } else if event.key() == Key::Named(NamedKey::Escape) {
                            onclose.call(());
                        }
                    },
                    oninput: move |event| {
                        typed.set(event.value());
                        problem.set(None);
                    },
                }
                if let Some(why) = problem() {
                    span { class: "type-callout text-red", "{why}" }
                }
            }
        }
    }
}
