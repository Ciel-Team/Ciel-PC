//! Settings › Connect to Phone.

use ciel_runtime::{connect::Device, link::Paired};
use dioxus::prelude::*;

use super::{
    kit::{
        CONTROL_ROW, FOOTER, Frame, GROUP, HEADING, INLINE_BUTTON, INPUT, PRIMARY_BUTTON,
        ROW_DETAIL, ROW_ICON, ROW_TEXT, SECONDARY_BUTTON, Toggle,
    },
    link::{Device as LinkedPhone, LinkActions, LinkedDevices, ShowCode},
};
use crate::i18n::{fill, tr};
use crate::{
    icons::Icon,
    state::use_runtime,
    ui::{
        devices::{Phones, doing},
        link::Linked,
        toast::use_toasts,
    },
};

#[component]
pub fn Connect() -> Element {
    let runtime = use_runtime();
    let Phones(phones) = use_context();
    let mut typed = use_signal(|| None::<String>);
    use_hook(|| runtime.connect().rescan());
    let view = phones();
    let paired: Vec<Device> = view.devices.iter().filter(|d| d.paired).cloned().collect();
    let Linked(linked) = use_context();
    let link = linked();
    // Phones Connect cannot reach: it is off on them, or their app is too old.
    let others: Vec<Paired> = (link.devices.iter())
        .filter(|d| d.kind == "phone" && !paired.iter().any(|p| p.link.as_ref() == Some(&d.id)))
        .cloned()
        .collect();
    let found: Vec<Device> = view.devices.iter().filter(|d| !d.paired).cloned().collect();
    let code = view.pairing.clone().filter(|p| !p.code.is_empty());
    let shown = typed().unwrap_or_else(|| view.name.clone());
    let [switching, naming] = [(); 2].map(|()| runtime.clone());
    let rename = use_callback(move |()| {
        let name = typed.write().take();
        if let Some(name) = name {
            naming.connect().rename(&name);
        }
    });
    let glyph = if view.form == "desktop" {
        "Desktopcomputer"
    } else {
        "Laptopcomputer"
    };
    rsx! {
        Frame { title: tr("Connect to Phone"),
            section { class: GROUP,
                Toggle {
                    label: tr("Find Phones on This Network"),
                    detail: tr("Play on your Android phone over Wi-Fi, hotspot or USB. Paired phones only."),
                    icon: "Wifi",
                    checked: view.enabled,
                    onchange: move |on| switching.connect().set_enabled(on),
                }
                div { class: CONTROL_ROW,
                    span { class: ROW_ICON, "aria-hidden": "true",
                        Icon { name: glyph, size: 18 }
                    }
                    span { class: ROW_TEXT,
                        span { {tr("Name")} }
                        span { class: ROW_DETAIL, {tr("What phones call this computer.")} }
                    }
                    input {
                        class: INPUT, "aria-label": tr("Name"), maxlength: "60", value: "{shown}",
                        onkeydown: move |event| {
                            crate::keys::stay(event.clone());
                            if event.key() == Key::Named(NamedKey::Enter) {
                                rename.call(());
                            }
                        },
                        oninput: move |event| typed.set(Some(event.value())),
                        onblur: move |_| rename.call(()),
                    }
                }
                div { class: CONTROL_ROW,
                    span { class: ROW_ICON }
                    span { class: ROW_TEXT,
                        span { {tr("Show As")} }
                        span { class: ROW_DETAIL, {tr("The icon phones show for it.")} }
                    }
                    span { class: "flex gap-1.5",
                        for (form, label) in [("laptop", tr("Laptop")), ("desktop", tr("Desktop"))] {
                            button {
                                key: "{form}",
                                r#type: "button",
                                class: if view.form == form { PRIMARY_BUTTON } else { SECONDARY_BUTTON },
                                onclick: {
                                    let runtime = runtime.clone();
                                    move |_| runtime.connect().set_form(form)
                                },
                                "{label}"
                            }
                        }
                    }
                }
            }

            h2 { class: HEADING, {tr("Your Phones")} }
            section { class: GROUP,
                if paired.is_empty() && others.is_empty() {
                    div { class: CONTROL_ROW,
                        span { class: ROW_ICON, Icon { name: "Iphone", size: 18 } }
                        span { class: ROW_TEXT,
                            span { {tr("No phones paired yet")} }
                            span { class: ROW_DETAIL, {tr("Show a code and scan it with your phone, or pair one found on this network.")} }
                        }
                    }
                }
                for device in paired {
                    Phone {
                        key: "{device.id}",
                        linked: link.devices.iter().any(|d| Some(&d.id) == device.link.as_ref()),
                        device,
                    }
                }
                for device in others {
                    LinkedPhone { key: "{device.id}", device }
                }
                ShowCode { showing: link.pairing }
            }

            if !found.is_empty() {
                h2 { class: HEADING, {tr("Phones on This Network")} }
                section { class: GROUP,
                    for device in found {
                        div { key: "{device.id}", class: CONTROL_ROW,
                            span { class: ROW_ICON, Icon { name: "Iphone", size: 18 } }
                            span { class: ROW_TEXT,
                                span { "{device.name}" }
                                match &code {
                                    Some(pairing) if pairing.id == device.id => rsx! {
                                        span { class: ROW_DETAIL,
                                            {tr("Code ")}
                                            b { class: "font-mono text-primary", "{pairing.code}" }
                                            {tr(" — accept it on the phone")}
                                        }
                                    },
                                    _ => rsx! { span { class: ROW_DETAIL, {tr("Ciel for Android")} } },
                                }
                            }
                            button {
                                r#type: "button",
                                class: "{PRIMARY_BUTTON} inline-flex items-center gap-1.5",
                                onclick: {
                                    let (runtime, id) = (runtime.clone(), device.id);
                                    move |_| runtime.connect().pair(&id)
                                },
                                Icon { name: "Link", size: 14 }
                                {tr("Pair")}
                            }
                        }
                    }
                }
            }
            LinkedDevices {}
            p { class: FOOTER,
                {tr("A paired phone reconnects by itself, even after a restart or new address.")}
            }
        }
    }
}

/// A paired phone, and the add-ons it has. `linked`: files and libraries reach it too.
#[component]
fn Phone(device: Device, linked: bool) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let id = device.id.clone();
    let forget = runtime.clone();
    rsx! {
        div { class: "border-b border-white/8 last:border-b-0",
            div { class: "{CONTROL_ROW} flex-wrap",
                span { class: ROW_ICON, Icon { name: "Iphone", size: 18 } }
                span { class: ROW_TEXT,
                    span { "{device.name}" }
                    span { class: ROW_DETAIL, {doing(&device)} }
                }
                span { class: "flex gap-1.5",
                    if let Some(link) = device.link.clone().filter(|_| linked) {
                        LinkActions { id: link }
                    }
                    button {
                        r#type: "button",
                        class: SECONDARY_BUTTON,
                        onclick: move |_| forget.connect().forget(&id),
                        {tr("Forget")}
                    }
                }
            }
            if !device.addons.is_empty() {
                div { class: "px-4 pb-3",
                    div { class: "mb-1 type-footnote text-secondary", {fill("Addons on {name}", &[("name", &device.name)])} }
                    for addon in device.addons.clone() {
                        div { key: "{addon.url}", class: "flex items-center gap-2 py-1",
                            span { class: "min-w-0 flex-1 truncate type-callout text-primary", "{addon.name}" }
                            if addon.phone_only {
                                span { class: "type-footnote text-tertiary", {tr("Phone only")} }
                            } else if addon.added {
                                span { class: "type-footnote text-secondary", {tr("Added")} }
                            } else {
                                button {
                                    r#type: "button",
                                    class: INLINE_BUTTON,
                                    onclick: {
                                        let (online, url) = (runtime.online().clone(), addon.url);
                                        move |_| {
                                            let (online, url) = (online.clone(), url.clone());
                                            spawn(async move {
                                                let added = tokio::task::spawn_blocking(move || online.add_addon(&url));
                                                match added.await {
                                                    Ok(Ok(name)) => toasts.say(fill("Added {name}", &[("name", &name)])),
                                                    Ok(Err(problem)) => toasts.say(format!("{problem:#}")),
                                                    Err(problem) => eprintln!("add-on: {problem}"),
                                                }
                                            });
                                        }
                                    },
                                    Icon { name: "Plus", size: 12, class: "inline" }
                                    " Add"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
