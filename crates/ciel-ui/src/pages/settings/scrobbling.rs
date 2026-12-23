//! The accounts plays are sent to: ListenBrainz, Last.fm and Resonance.

use std::sync::Arc;

use anyhow::Result;
use ciel_runtime::{
    Runtime,
    scrobbling::{Account, Scrobbler},
};
use dioxus::prelude::*;

use super::kit::{
    GROUP, HEADING, INPUT, PRIMARY_BUTTON, ROW, ROW_DETAIL, ROW_TEXT, SECONDARY_BUTTON,
};
use crate::i18n::{fill, tr};
use crate::state::use_runtime;

/// What an account's row keeps between clicks.
#[derive(Clone, Copy, PartialEq)]
struct Doing {
    busy: Signal<bool>,
    problem: Signal<String>,
    /// Counts changes, so the connected name is read again.
    changed: Signal<u32>,
}

impl Doing {
    fn use_new() -> Self {
        Self {
            busy: use_signal(|| false),
            problem: use_signal(String::new),
            changed: use_signal(|| 0),
        }
    }

    /// Runs `work` in the background and shows any error.
    fn run(
        mut self,
        runtime: Arc<Runtime>,
        work: impl FnOnce(&Scrobbler) -> Result<()> + Send + 'static,
    ) {
        self.busy.set(true);
        spawn(async move {
            let done = tokio::task::spawn_blocking(move || work(runtime.scrobbler())).await;
            let problem = match done {
                Ok(Ok(())) => String::new(),
                Ok(Err(problem)) => format!("{problem:#}"),
                Err(_) => tr("That stopped unexpectedly.").into(),
            };
            self.problem.set(problem);
            self.busy.set(false);
            self.changed += 1;
        });
    }
}

#[component]
pub fn Scrobbling() -> Element {
    rsx! {
        h2 { class: HEADING, {tr("Scrobbling")} }
        section { class: GROUP,
            ListenBrainz {}
            LastFm {}
            Resonance {}
        }
    }
}

/// The row for a connected account, or `children` to connect one.
#[component]
fn Row(account: Account, name: &'static str, doing: Doing, children: Element) -> Element {
    let runtime = use_runtime();
    let mut changed = doing.changed;
    changed();
    let user = runtime.scrobbler().user(account);
    let problem = (doing.problem)();
    let detail = match &user {
        _ if !problem.is_empty() => Some(problem),
        Some(user) => Some(fill("Connected as {user}", &[("user", &user)])),
        None => None,
    };
    rsx! {
        div { class: "{ROW} flex-wrap gap-3",
            span { class: ROW_TEXT,
                span { "{name}" }
                if let Some(detail) = detail {
                    span { class: ROW_DETAIL, "{detail}" }
                }
            }
            if user.is_some() {
                button { class: SECONDARY_BUTTON, onclick: move |_| {
                        runtime.scrobbler().forget(account);
                        changed += 1;
                    },
                    {tr("Disconnect")}
                }
            } else {
                div { class: "flex flex-wrap items-center justify-end gap-2", {children} }
            }
        }
    }
}

#[component]
fn Field(label: &'static str, value: Signal<String>, #[props(default)] secret: bool) -> Element {
    let mut value = value;
    rsx! {
        input {
            class: INPUT,
            r#type: if secret { "password" } else { "text" },
            "aria-label": label,
            placeholder: label,
            autocomplete: "off",
            spellcheck: false,
            value: "{value}",
            onkeydown: crate::keys::stay,
            oninput: move |event| value.set(event.value()),
        }
    }
}

#[component]
fn ListenBrainz() -> Element {
    let runtime = use_runtime();
    let doing = Doing::use_new();
    let mut token = use_signal(String::new);
    rsx! {
        Row { account: Account::ListenBrainz, name: "ListenBrainz", doing,
            Field { label: tr("User token"), value: token, secret: true }
            button { class: PRIMARY_BUTTON, disabled: (doing.busy)() || token().trim().is_empty(),
                onclick: move |_| {
                    let given = token();
                    token.set(String::new());
                    doing.run(runtime.clone(), move |s| s.connect_listenbrainz(&given));
                },
                {tr("Connect")}
            }
        }
    }
}

#[component]
fn LastFm() -> Element {
    let runtime = use_runtime();
    let doing = Doing::use_new();
    let key = use_signal(String::new);
    let secret = use_signal(String::new);
    let mut approving = use_signal(|| false);
    let finishing = runtime.clone();
    rsx! {
        Row { account: Account::LastFm, name: "Last.fm", doing,
            if approving() {
                button { class: PRIMARY_BUTTON, disabled: (doing.busy)(),
                    onclick: move |_| doing.run(finishing.clone(), Scrobbler::lastfm_finish),
                    {tr("I’ve approved it")}
                }
                button { class: SECONDARY_BUTTON, onclick: move |_| approving.set(false), {tr("Start again")} }
            } else {
                if !Scrobbler::lastfm_built_in() {
                    Field { label: tr("API key"), value: key, secret: true }
                    Field { label: tr("Shared secret"), value: secret, secret: true }
                }
                button { class: PRIMARY_BUTTON, disabled: (doing.busy)(),
                    onclick: move |_| {
                        let (key, secret) = (key(), secret());
                        approving.set(true);
                        doing.run(runtime.clone(), move |s| s.lastfm_begin(&key, &secret));
                    },
                    {tr("Connect")}
                }
            }
        }
    }
}

#[component]
fn Resonance() -> Element {
    let runtime = use_runtime();
    let doing = Doing::use_new();
    let server = use_signal(String::new);
    let user = use_signal(String::new);
    let mut key = use_signal(String::new);
    rsx! {
        Row { account: Account::Resonance, name: "Resonance", doing,
            Field { label: tr("Server"), value: server }
            Field { label: tr("Username"), value: user }
            Field { label: tr("Key"), value: key, secret: true }
            button { class: PRIMARY_BUTTON, disabled: (doing.busy)(),
                onclick: move |_| {
                    let (server, user, given) = (server(), user(), key());
                    key.set(String::new());
                    doing.run(runtime.clone(), move |s| s.connect_resonance(&server, &user, &given));
                },
                {tr("Connect")}
            }
        }
    }
}
