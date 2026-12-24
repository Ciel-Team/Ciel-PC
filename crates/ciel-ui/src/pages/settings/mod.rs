//! Settings: the list of pages, and each page.

pub mod accent;
mod account;
mod addons;
mod appearance;
mod backup;
pub(crate) mod brand;
mod connect;
mod content;
pub mod credit;
mod curves;
mod desktop;
mod discord;
mod downloads;
mod drive;
pub mod kit;
mod lab;
mod link;
pub mod lyric_sources;
mod models;
mod playback;
mod scrobbling;
mod signature;
mod tone;

use dioxus::prelude::*;

use crate::i18n::{fill, tr};
use crate::{
    fresh::ResetRow,
    icons::Icon,
    nav::{Route, use_nav},
    state::use_runtime,
    ui::{devices::Phones, search_bar::ScrollSearchBar},
};
use kit::{FIRST_HEADING, Frame, GROUP, HEADING, LinkRow};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Account,
    Discord,
    Playback,
    Content,
    Appearance,
    Desktop,
    Connect,
    Addons,
    Downloads,
    AudioLab,
}

fn desktop_detail() -> &'static str {
    if cfg!(target_os = "macos") {
        tr("Menu bar")
    } else {
        tr("System tray")
    }
}

/// A row's icon on the list, the same size as an integration's.
fn lead(name: &'static str) -> Option<Element> {
    Some(rsx! { Icon { name, size: 20 } })
}

#[component]
pub fn Settings() -> Element {
    let nav = use_nav();
    let runtime = use_runtime();
    let Phones(phones) = use_context();
    let mut query = use_signal(String::new);
    let party = use_hook(|| runtime.party().watch().borrow().code.clone());
    let addons = use_hook(|| runtime.online().addons());

    let q = query().trim().to_lowercase();
    // Either the English name or the one shown finds a section.
    let matches = |title: &'static str| {
        q.is_empty() || title.to_lowercase().contains(&q) || tr(title).to_lowercase().contains(&q)
    };
    let any_of = |titles: &[&'static str]| titles.iter().any(|title| matches(title));
    let account = any_of(&["Accounts", "Account & Integrations"]);
    let together = matches("Listen Together");
    let connect = matches("Connect to Phone");
    let sources = any_of(&["Addons", "Sources"]);
    let downloads = matches("Downloads");
    let audio = any_of(&["Audio Lab", "Equalizer", "Reverb", "8D audio", "Spatial"]);
    let playback = any_of(&["Playback", "Bit-Perfect", "Bit Perfect", "DAC", "WASAPI"]);
    let content = matches("Content Preference");
    let appearance = matches("Appearance");
    let desktop = any_of(&["Desktop", "Tray", "Menu Bar", "Nightly updates"]);
    let replay = matches("Wrapped");
    let rollback = any_of(&[
        "Miscellaneous",
        "Version Rollback",
        "Previous version",
        "Downgrade",
    ]);
    let reset = any_of(&["Miscellaneous", "Reset Ciel"]);
    let snow = crate::ui::christmas::is_on() && any_of(&["Miscellaneous", "Snow"]);
    let misc = snow || rollback || reset;
    let accounts = account || together || connect;
    let general = sources || downloads || playback || audio || content || appearance || desktop;

    let on = addons.iter().filter(|addon| addon.enabled).count();
    let sources_value = match on {
        _ if addons.is_empty() => tr("None").to_owned(),
        on => fill("{on} on", &[("on", &on)]),
    };
    let view = phones();
    let connected: Vec<&str> = view
        .devices
        .iter()
        .filter(|device| device.connected)
        .map(|device| device.name.as_str())
        .collect();
    let connect_value = match () {
        () if !view.enabled => tr("Off").to_owned(),
        () if !connected.is_empty() => {
            fill("Connected to {names}", &[("names", &connected.join(", "))])
        }
        () => tr("Play on your phone over Wi-Fi, hotspot or USB").to_owned(),
    };
    let party_value = party.map_or_else(
        || tr("Listen in sync with friends").to_owned(),
        |code| fill("In party {code}", &[("code", &code)]),
    );
    let open = move |which| nav.go(Route::Setting(which));

    rsx! {
        Frame { title: tr("Settings"), back: false,
            ScrollSearchBar { in_page: true,
                form {
                    class: "relative flex items-center",
                    role: "search",
                    onsubmit: move |event| event.prevent_default(),
                    Icon { name: "Magnifyingglass", size: 15, class: "pointer-events-none absolute left-2.5 text-secondary" }
                    input {
                        class: "h-11 w-full rounded-pill border border-search-border bg-page pr-11 pl-9 type-body text-primary placeholder:text-tertiary [&::-webkit-search-cancel-button]:hidden",
                        r#type: "search",
                        value: "{query}",
                        placeholder: tr("Search settings"),
                        "aria-label": tr("Search settings"),
                        autocomplete: "off",
                        spellcheck: "false",
                        onkeydown: crate::keys::stay,
                        oninput: move |event| query.set(event.value()),
                    }
                    if !query().is_empty() {
                        button {
                            r#type: "button",
                            class: "absolute right-1 grid size-9 place-items-center rounded-full text-secondary hover:text-primary",
                            "aria-label": tr("Clear"),
                            onclick: move |_| query.set(String::new()),
                            Icon { name: "Xmark", size: 12 }
                        }
                    }
                }
            }
            if accounts {
                h2 { class: FIRST_HEADING, {tr("Accounts")} }
                section { class: "{GROUP} mb-4",
                    if account {
                        LinkRow { lead: lead("Person"), title: tr("Account & Integrations"),
                            value: tr("YouTube Music, Spotify, Discord and more"),
                            onclick: move |()| open(Which::Account) }
                    }
                    if together {
                        LinkRow { lead: lead("Person2"), title: tr("Listen Together"), value: party_value,
                            onclick: move |()| nav.go(Route::Party) }
                    }
                    if connect {
                        LinkRow { lead: lead("Laptopcomputer"), title: tr("Connect to Phone"), value: connect_value,
                            onclick: move |()| open(Which::Connect) }
                    }
                }
            }
            if general {
                h2 { class: if accounts { HEADING } else { FIRST_HEADING }, {tr("General")} }
                section { class: "{GROUP} mb-4",
                    if sources {
                        LinkRow { lead: lead("Puzzlepiece"), title: tr("Addons"), value: sources_value,
                            onclick: move |()| open(Which::Addons) }
                    }
                    if downloads {
                        LinkRow { lead: lead("ArrowDownCircle"), title: tr("Downloads"), value: tr("Offline playback"),
                            onclick: move |()| open(Which::Downloads) }
                    }
                    if playback {
                        LinkRow { lead: lead("PlayCircleFill"), title: tr("Playback"), value: tr("Autoplay, crossfade, Automix"),
                            onclick: move |()| open(Which::Playback) }
                    }
                    if audio {
                        LinkRow { lead: lead("Waveform"), title: tr("Audio Lab"), value: tr("Spatial, 8D, reverb, equalizer"),
                            onclick: move |()| open(Which::AudioLab) }
                    }
                    if content {
                        LinkRow { lead: lead("Video"), title: tr("Content Preference"), value: tr("Music-only playback"),
                            onclick: move |()| open(Which::Content) }
                    }
                    if appearance {
                        LinkRow { lead: lead("Paintpalette"), title: tr("Appearance"), value: tr("Theme and artwork"),
                            onclick: move |()| open(Which::Appearance) }
                    }
                    if desktop {
                        LinkRow { lead: lead("Desktopcomputer"), title: tr("Desktop"), value: desktop_detail(),
                            onclick: move |()| open(Which::Desktop) }
                    }
                }
            }
            if replay {
                h2 { class: HEADING, {tr("Your Data")} }
                section { class: "{GROUP} mb-4",
                    LinkRow { lead: lead("Waveform"), title: tr("Wrapped"), value: tr("Your listening history and statistics"),
                        onclick: move |()| nav.go(Route::Replay) }
                }
            }
            if misc {
                h2 { class: HEADING, {tr("Miscellaneous")} }
                section { class: "{GROUP} mb-4",
                    if snow {
                        kit::Stored { name: "snow", icon: "Sparkles", otherwise: true,
                            label: tr("Snow"), detail: tr("Falling snow on Home, until 5 January") }
                    }
                    if rollback {
                        desktop::Rollback {}
                    }
                    if reset {
                        ResetRow {}
                    }
                }
            }
            if !q.is_empty() && !accounts && !general && !replay && !misc {
                p { class: "py-10 text-center type-body text-secondary", {fill("No settings match “{trim}”", &[("trim", &query().trim())])} }
            }
            if q.is_empty() {
                credit::Credit {}
            }
        }
    }
}

#[component]
pub fn Setting(which: Which) -> Element {
    match which {
        Which::Account => rsx! { account::Account {} },
        Which::Discord => rsx! { discord::Discord {} },
        Which::Playback => rsx! { playback::Playback {} },
        Which::Content => rsx! { content::Content {} },
        Which::Appearance => rsx! { appearance::Appearance {} },
        Which::Desktop => rsx! { desktop::Desktop {} },
        Which::Connect => rsx! { connect::Connect {} },
        Which::Addons => rsx! { addons::Addons {} },
        Which::Downloads => rsx! { downloads::Downloads {} },
        Which::AudioLab => rsx! { lab::Lab {} },
    }
}
