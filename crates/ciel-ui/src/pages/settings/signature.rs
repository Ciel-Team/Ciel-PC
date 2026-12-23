//! Artist Signatures: the switch, the service address and two ways to test it.

use ciel_core::signature::{self, DEFAULT, Settings};
use dioxus::prelude::*;
use serde_json::json;

use super::kit::{PRIMARY_BUTTON, ROW_ICON, SECONDARY_BUTTON, Toggle};
use crate::i18n::tr;
use crate::{icons::Icon, state::use_runtime};

const FIELD: &str = "min-w-0 flex-1 rounded-[10px] border-0 bg-quaternary px-3 py-[7px] type-body text-primary shadow-[inset_0_1px_2px_rgb(0_0_0/0.12)] outline-none placeholder:text-tertiary focus-visible:ring-2 focus-visible:ring-key/60 max-sm:basis-full";

#[component]
pub fn ArtistSignatures() -> Element {
    let runtime = use_runtime();
    let mut kept = use_signal({
        let runtime = runtime.clone();
        move || Settings::from(runtime.online().store().settings.get(Settings::KEY))
    });
    let draft = use_signal(|| kept.peek().api_url.clone());
    let artist = use_signal(String::new);
    let busy = use_signal(|| false);
    let status = use_signal(|| None::<(String, bool)>);
    let keep = use_callback(move |to: Settings| {
        runtime.online().keep(Settings::KEY, json!(to));
        kept.set(to);
    });
    let now = kept();
    rsx! {
        Toggle {
            label: tr("Artist Signatures"),
            detail: tr("Shows a handwritten signature when Apple Music has no title logo."),
            icon: "Pencil",
            checked: now.enabled,
            onchange: {
                let now = now.clone();
                move |enabled| keep.call(Settings { enabled, ..now.clone() })
            },
        }
        if now.enabled {
            div { class: "relative flex flex-col items-stretch gap-2 px-4 py-[11px] hairline-[16px]",
                Address { kept, keep, draft, busy, status }
                TryArtist { draft, artist, busy, status }
                p { class: "pl-8 type-callout text-secondary",
                    {tr("Uses Ciel addon sign-in. Apple Music logos come first; some artists have none.")}
                }
                if let Some((said, ok)) = status() {
                    p {
                        role: "status",
                        class: if ok { "pl-8 type-callout text-green" } else { "pl-8 type-callout text-destructive" },
                        "{said}"
                    }
                }
            }
        }
    }
}

/// The service's address: test it, save it, or go back to the default.
#[component]
fn Address(
    kept: Signal<Settings>,
    keep: Callback<Settings>,
    draft: Signal<String>,
    busy: Signal<bool>,
    status: Signal<Option<(String, bool)>>,
) -> Element {
    let runtime = use_runtime();
    // Save checks the service first and keeps only an address that answers.
    let check = use_callback({
        let runtime = runtime.clone();
        move |save: bool| {
            let base = signature::tidy(&draft.peek());
            if !signature::valid(&base) {
                let why = tr("Enter a valid http:// or https:// URL.");
                return status.set(Some((why.to_owned(), false)));
            }
            busy.set(true);
            status.set(None);
            let online = runtime.online().clone();
            spawn(async move {
                let asked = base.clone();
                let ok = tokio::task::spawn_blocking(move || {
                    signature::healthy(&online.servers, &asked)
                });
                let ok = ok.await.unwrap_or_default();
                busy.set(false);
                let said = if ok {
                    tr("Connected")
                } else {
                    tr("Could not reach the API at that URL")
                };
                status.set(Some((said.to_owned(), ok)));
                if ok && save {
                    let now = kept.peek().clone();
                    keep.call(Settings {
                        api_url: base,
                        ..now
                    });
                }
            });
        }
    });
    let now = kept();
    let blank = draft.read().trim().is_empty();
    rsx! {
        div { class: "flex flex-wrap items-center gap-2 max-sm:gap-2",
            span { class: ROW_ICON, "aria-hidden": "true", Icon { name: "Link", size: 18 } }
            input {
                r#type: "url",
                value: "{draft}",
                placeholder: "https://signatures.example.com",
                "aria-label": tr("Signature API URL"),
                class: FIELD,
                oninput: move |event| {
                    draft.set(event.value());
                    status.set(None);
                },
                onkeydown: move |event| {
                    if event.key() == Key::Named(NamedKey::Enter) && !busy() && !draft.peek().trim().is_empty() {
                        check.call(true);
                    }
                },
            }
            div { class: "flex flex-none items-center gap-2 max-sm:ml-8 max-sm:flex-wrap",
                button {
                    r#type: "button",
                    class: SECONDARY_BUTTON,
                    disabled: busy() || blank,
                    onclick: move |_| check.call(false),
                    if busy() { {tr("Testing…")} } else { {tr("Test")} }
                }
                button {
                    r#type: "button",
                    class: PRIMARY_BUTTON,
                    disabled: busy() || blank,
                    onclick: move |_| check.call(true),
                    {tr("Save")}
                }
                if now.api_url != DEFAULT {
                    button {
                        r#type: "button",
                        class: SECONDARY_BUTTON,
                        disabled: busy(),
                        onclick: {
                            move |_| {
                                keep.call(Settings { api_url: DEFAULT.to_owned(), ..now.clone() });
                                draft.set(DEFAULT.to_owned());
                                status.set(None);
                            }
                        },
                        {tr("Restore default")}
                    }
                }
            }
        }
    }
}

/// Asks for one artist's signature to check the service answers.
#[component]
fn TryArtist(
    draft: Signal<String>,
    artist: Signal<String>,
    busy: Signal<bool>,
    status: Signal<Option<(String, bool)>>,
) -> Element {
    let runtime = use_runtime();
    let look_up = use_callback({
        let runtime = runtime;
        move |()| {
            let (base, name) = (signature::tidy(&draft.peek()), artist.peek().clone());
            if !signature::valid(&base) || name.trim().is_empty() {
                return;
            }
            busy.set(true);
            status.set(None);
            let online = runtime.online().clone();
            spawn(async move {
                let found = tokio::task::spawn_blocking(move || {
                    signature::find(&online.servers, &base, &name)
                });
                busy.set(false);
                status.set(Some(match found.await {
                    Ok(Ok(Some(_))) => (tr("Signature found for this artist.").to_owned(), true),
                    Ok(Ok(None)) => (
                        tr("The API returned no usable signature for this artist.").to_owned(),
                        false,
                    ),
                    Ok(Err(why)) => (format!("{why:#}"), false),
                    Err(_) => (tr("Signature lookup failed.").to_owned(), false),
                }));
            });
        }
    });
    let blank = draft.read().trim().is_empty();
    rsx! {
        div { class: "flex items-center gap-2 pl-8 max-sm:flex-wrap",
            input {
                r#type: "text",
                value: "{artist}",
                placeholder: tr("Artist name to test"),
                "aria-label": tr("Artist name to test"),
                class: FIELD,
                oninput: move |event| artist.set(event.value()),
            }
            button {
                r#type: "button",
                class: SECONDARY_BUTTON,
                disabled: busy() || blank || artist.read().trim().is_empty(),
                onclick: move |_| look_up.call(()),
                {tr("Test artist")}
            }
        }
    }
}
