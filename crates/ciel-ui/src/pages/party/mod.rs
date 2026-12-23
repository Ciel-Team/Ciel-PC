//! Listen Together: start or join a party, then show its invite link, members and host
//! controls.

mod inside;

use std::sync::Arc;

use ciel_core::{
    party::{Identity, PartyError, SERVER, clean_code, invite, read_invite},
    player::ANONYMOUS,
};
use ciel_runtime::{Runtime, party::Party as Together};
use dioxus::prelude::*;
use serde_json::{Value, json};

use crate::{
    launch::Invited,
    pages::settings::kit::{
        CONTROL_ROW, FOOTER, Frame, GROUP, HEADING, INPUT, PRIMARY_BUTTON, ROW, ROW_DETAIL,
        ROW_TEXT,
    },
    state::use_runtime,
    ui::toast::use_toasts,
};

const LEDE: &str = "mx-4 mb-4 type-body-tall text-secondary";
const PROBLEM: &str = "mx-4 mt-3 type-callout text-red";
/// The code, large, as the phone shows it.
const CARD: &str =
    "flex flex-col items-center gap-2.5 rounded-[10px] bg-quinary px-4 py-7 text-center";
const CODE: &str = "type-[700_40px/48px] tracking-[0.18em]";
/// Where version 2's two party settings are stored.
pub const NICKNAME: &str = "partyNickname";
const CUSTOM_SERVER: &str = "partyServer";

fn kept(runtime: &Runtime, key: &str) -> String {
    let store = runtime.online().store();
    let value = store.settings.get(key).and_then(Value::as_str);
    value.unwrap_or_default().to_owned()
}

fn signed_in(runtime: &Runtime) -> bool {
    let online = runtime.online();
    online.account() != ANONYMOUS && online.cookies().is_some()
}

/// The nickname, or else the signed-in channel's name, and its picture.
fn me(runtime: &Runtime) -> Result<Identity, PartyError> {
    let online = runtime.online();
    let chosen = online.account();
    let channel = online.cookies().and_then(|cookies| {
        let accounts = online.accounts(&cookies).ok()?.list;
        let mut channels = accounts.into_iter().flat_map(|a| a.channels);
        channels.find(|channel| channel.id == chosen)
    });
    let (mut name, picture) = channel.map_or_else(
        || (tr("Ciel listener").to_owned(), None),
        |c| (c.name, c.picture),
    );
    let nickname = kept(runtime, NICKNAME);
    if !nickname.trim().is_empty() {
        nickname.trim().clone_into(&mut name);
    }
    Together::identity(online, name, picture)
}

/// The open invitation: its code and server.
type Invitation = Option<(String, Option<String>)>;

use self::inside::{Avatar, InParty};
use crate::i18n::tr;

#[component]
pub fn Party() -> Element {
    let runtime = use_runtime();
    let mut state = use_signal({
        let runtime = runtime.clone();
        move || runtime.party().watch().borrow().clone()
    });
    use_future({
        let runtime = runtime;
        move || {
            let mut heard = runtime.party().watch();
            async move {
                loop {
                    state.set(heard.borrow_and_update().clone());
                    if heard.changed().await.is_err() {
                        break;
                    }
                }
            }
        }
    });
    let mut invitation = use_signal(|| None as Invitation);
    let mut arrived = use_context::<Invited>().0;
    use_effect(move || {
        let link = arrived();
        if !link.is_empty() {
            invitation.set(read_invite(&link));
            arrived.set(String::new());
        }
    });
    let now = state();
    rsx! {
        Frame { title: tr("Listen Together"),
            if let Some(code) = now.code.clone() {
                InParty { code, state: now.clone() }
            } else if let Some((code, server)) = invitation() {
                InviteCard { key: "{code}", code, server }
            } else {
                StartOrJoin { onjoin: move |code| invitation.set(Some((code, None))) }
            }
            if let Some(problem) = now.error {
                p { class: PROBLEM, role: "alert", "{problem}" }
            }
        }
    }
}

#[component]
fn SignInFirst() -> Element {
    rsx! {
        p { class: "{FOOTER} mb-4",
            {tr("Sign in on music.youtube.com so the party shows your name and picture.")}
        }
    }
}

/// Starts or joins a party in the background, showing any error.
fn use_enter() -> (Signal<bool>, Callback<Invitation>) {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let busy = use_signal(|| false);
    let enter = use_callback(move |join: Invitation| {
        let runtime: Arc<Runtime> = runtime.clone();
        let mut busy = busy;
        busy.set(true);
        spawn(async move {
            let done = tokio::task::spawn_blocking(move || {
                let me = me(&runtime)?;
                let own = kept(&runtime, CUSTOM_SERVER);
                let party = runtime.party();
                match join {
                    Some((code, server)) => {
                        let server = server.unwrap_or(own);
                        let server = Some(server.as_str()).filter(|s| !s.is_empty());
                        party.join(&invite(&code, server), &me)
                    }
                    None => party.create_at(&own, &me, runtime.snapshot().now.autoplay),
                }
            })
            .await;
            busy.set(false);
            // Server errors already show on the page; a missing sign-in does not.
            if let Ok(Err(problem)) = done
                && problem.code == "not_signed_in"
            {
                toasts.say(problem.message);
            }
        });
    });
    (busy, enter)
}

#[component]
fn StartOrJoin(onjoin: EventHandler<String>) -> Element {
    let runtime = use_runtime();
    let signed = signed_in(&runtime);
    let (busy, enter) = use_enter();
    let mut code = use_signal(String::new);
    let mut nickname = use_signal({
        let runtime = runtime.clone();
        move || kept(&runtime, NICKNAME)
    });
    let mut server = use_signal({
        let runtime = runtime.clone();
        move || kept(&runtime, CUSTOM_SERVER)
    });
    let cleaned = clean_code(&code.read());
    let [naming, hosting] = [(); 2].map(|()| runtime.clone());
    rsx! {
        p { class: LEDE,
            {tr("Listen together on up to five devices. Anyone can play, pause and skip.")}
        }
        if !signed {
            SignInFirst {}
        }
        section { class: GROUP,
            div { class: ROW,
                span { class: ROW_TEXT,
                    span { {tr("Start a Party")} }
                    span { class: ROW_DETAIL, {tr("Whatever you’re playing comes with you.")} }
                }
                button {
                    r#type: "button",
                    class: PRIMARY_BUTTON,
                    disabled: !signed || busy(),
                    onclick: move |_| enter.call(None),
                    if busy() { {tr("Starting…")} } else { {tr("Start")} }
                }
            }
            form {
                class: CONTROL_ROW,
                onsubmit: move |event| {
                    event.prevent_default();
                    let typed = clean_code(&code.peek());
                    if let Some(typed) = typed {
                        onjoin.call(typed);
                    }
                },
                span { {tr("Join with a Code")} }
                span { class: "flex gap-2",
                    input {
                        class: "w-[110px] flex-none rounded-[8px] border-0 bg-quaternary px-2.5 py-[5px] text-center type-body tracking-[0.12em] text-primary uppercase",
                        value: "{code}",
                        maxlength: "7",
                        placeholder: "ABC123",
                        "aria-label": tr("Party code"),
                        onkeydown: crate::keys::stay,
                        oninput: move |event| code.set(event.value().to_uppercase()),
                    }
                    button {
                        r#type: "submit",
                        class: PRIMARY_BUTTON,
                        disabled: cleaned.is_none(),
                        {tr("Join")}
                    }
                }
            }
        }
        h2 { class: HEADING, {tr("You")} }
        section { class: GROUP,
            label { class: CONTROL_ROW,
                span { {tr("Name in parties")} }
                input {
                    class: INPUT,
                    placeholder: tr("Your YouTube name"),
                    value: "{nickname}",
                    maxlength: "80",
                    onkeydown: crate::keys::stay,
                    oninput: move |event| {
                        naming.online().keep(NICKNAME, json!(event.value()));
                        nickname.set(event.value());
                    },
                }
            }
            label { class: CONTROL_ROW,
                span { {tr("Party server")} }
                input {
                    class: INPUT,
                    placeholder: tr("Ciel’s server"),
                    value: "{server}",
                    onkeydown: crate::keys::stay,
                    oninput: move |event| {
                        hosting.online().keep(CUSTOM_SERVER, json!(event.value()));
                        server.set(event.value());
                    },
                }
            }
        }
        p { class: FOOTER,
            {tr("Leave the server empty to use ")}
            a {
                class: "underline",
                tabindex: "0",
                onclick: move |_| {
                    if let Err(problem) = ciel_platform::open::link(SERVER) {
                        eprintln!("link: {problem:#}");
                    }
                },
                "{SERVER}"
            }
            {tr(". Anyone joining your party uses the server it’s on.")}
        }
    }
}

/// An invite: shows who is in it, with a button to join.
#[component]
fn InviteCard(code: String, server: Option<String>) -> Element {
    let runtime = use_runtime();
    let signed = signed_in(&runtime);
    let (busy, enter) = use_enter();
    let preview = use_resource({
        let (runtime, code, server) = (runtime, code.clone(), server.clone());
        move || {
            let (runtime, code, server) = (runtime.clone(), code.clone(), server.clone());
            async move {
                tokio::task::spawn_blocking(move || {
                    let server = server.unwrap_or_else(|| kept(&runtime, CUSTOM_SERVER));
                    runtime.party().preview(&code, Some(&server))
                })
                .await
            }
        }
    });
    let found = preview.read();
    let (data, problem) = match &*found {
        Some(Ok(Ok(data))) => (Some(data), None),
        Some(Ok(Err(problem))) => (None, Some(problem.message.clone())),
        _ => (None, None),
    };
    let full = data.is_some_and(|d| d.is_full);
    let failed = problem.is_some();
    let join = (code.clone(), server);
    rsx! {
        div { class: CARD,
            p { class: CODE, "{code}" }
            if found.is_none() {
                p { class: FOOTER, {tr("Looking up the party…")} }
            }
            if let Some(problem) = problem {
                p { class: PROBLEM, "{problem}" }
            }
            if let Some(data) = data {
                p { class: LEDE,
                    if data.host_name.is_empty() {
                        {tr("A Listen Together party")}
                    } else {
                        "{data.host_name}’s party"
                    }
                    if data.member_count > 0 {
                        " · {data.member_count} of {data.max_members} listening"
                    }
                }
                div { class: "flex gap-1.5",
                    for (at, member) in data.members.iter().enumerate() {
                        Avatar { key: "{at}", member: member.clone(), large: true }
                    }
                }
            }
            if !signed {
                SignInFirst {}
            }
            button {
                r#type: "button",
                class: "mt-1.5 flex-none rounded-pill bg-key-bg px-7 py-2.5 type-title-3-emphasized text-white disabled:opacity-45",
                disabled: !signed || busy() || full || failed,
                onclick: move |_| enter.call(Some(join.clone())),
                if full {
                    {tr("This party is full")}
                } else if busy() {
                    {tr("Joining…")}
                } else {
                    {tr("Tap to Join")}
                }
            }
        }
    }
}
