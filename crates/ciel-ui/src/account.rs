//! The signed-in account at the bottom of the sidebar, and its menu.

use std::sync::Arc;

use ciel_core::youtube::{Account, Channel};
use ciel_runtime::Runtime;
use dioxus::prelude::*;

use crate::i18n::tr;
use crate::{
    icons::Icon,
    load::Kept,
    nav::{Route, use_nav},
    sign_in,
    state::use_runtime,
    ui::popover::{MenuHeader, MenuItem, MenuSeparator, Popover},
};

const AVATAR: &str = "inline-grid flex-none place-items-center rounded-full bg-quinary object-cover type-[600_11px/1] text-secondary";

const BUTTON: &str = "flex w-full min-w-0 items-center gap-2.5 rounded-nav px-1.5 py-1.5 text-start type-body-reduced text-primary hover:bg-quinary aria-expanded:bg-quinary";

/// Counts sign-ins and sign-outs, so pages reload after each.
#[derive(Clone, Copy)]
pub struct Epoch(pub Signal<u32>);

#[derive(Clone, Default)]
pub struct Who {
    pub signed_in: bool,
    accounts: Vec<Account>,
    chosen: String,
}

pub async fn who(runtime: Arc<Runtime>) -> Who {
    let online = runtime.online().clone();
    let asked = tokio::task::spawn_blocking(move || {
        let Some(cookies) = online.cookies() else {
            return Who::default();
        };
        // Stay signed in even if YouTube does not say who.
        let accounts = online.accounts(&cookies).map(|found| found.list);
        let accounts = accounts.unwrap_or_else(|problem| {
            eprintln!("account: {problem:#}");
            Vec::new()
        });
        Who {
            signed_in: true,
            accounts,
            chosen: online.account(),
        }
    });
    asked.await.unwrap_or_default()
}

impl Who {
    /// The name of the channel in use.
    pub fn chosen_name(&self) -> Option<String> {
        let mut channels = self.accounts.iter().flat_map(|account| &account.channels);
        let chosen = channels.find(|channel| channel.id == self.chosen)?;
        Some(chosen.name.clone())
    }
}

#[component]
fn Avatar(src: Option<String>, name: String, size: u32) -> Element {
    match src {
        Some(src) => rsx! {
            img {
                class: AVATAR,
                src: "{src}",
                alt: "",
                width: "{size}",
                height: "{size}",
                referrerpolicy: "no-referrer",
            }
        },
        None => rsx! {
            span {
                class: AVATAR,
                style: "width: {size}px; height: {size}px",
                "aria-hidden": "true",
                {name.chars().take(1).collect::<String>().to_uppercase()}
            }
        },
    }
}

/// Fetched data belongs to the previous account.
pub fn use_account_changed() -> Callback<anyhow::Result<()>> {
    let runtime = use_runtime();
    let kept = use_context::<Kept>();
    let Epoch(mut epoch) = use_context();
    use_callback(move |result: anyhow::Result<()>| {
        if let Err(problem) = result {
            eprintln!("account: {problem:#}");
        }
        runtime.player().account_changed();
        kept.borrow_mut().clear();
        epoch += 1;
    })
}

/// Opens Google's sign-in window; `waiting` while it is open.
pub fn use_sign_in(
    mut waiting: Signal<bool>,
    changed: Callback<anyhow::Result<()>>,
) -> Callback<()> {
    let runtime = use_runtime();
    use_callback(move |()| {
        if *waiting.peek() {
            return;
        }
        waiting.set(true);
        let online = runtime.online().clone();
        spawn(async move {
            let done = tokio::task::spawn_blocking(move || match sign_in::ask(online.profile())? {
                Some(cookies) => online.sign_in_first(cookies).map(|()| true),
                None => Ok(false),
            })
            .await;
            waiting.set(false);
            match done {
                Ok(Ok(true)) => changed.call(Ok(())),
                Ok(Ok(false)) => {}
                Ok(Err(problem)) => eprintln!("sign-in: {problem:#}"),
                Err(problem) => eprintln!("sign-in: {problem}"),
            }
        });
    })
}

#[component]
pub fn AccountButton() -> Element {
    let runtime = use_runtime();
    let nav = use_nav();
    let Epoch(epoch) = use_context();
    let mut open = use_signal(|| false);
    let waiting = use_signal(|| false);
    let found = use_resource({
        let runtime = runtime.clone();
        move || {
            let _ = epoch();
            who(runtime.clone())
        }
    });
    let who = found.read().clone().unwrap_or_default();
    let changed = use_account_changed();
    let signing = use_sign_in(waiting, changed);
    let sign_in = use_callback(move |()| {
        open.set(false);
        signing.call(());
    });
    let choose = use_callback({
        let runtime = runtime.clone();
        move |channel: Channel| {
            open.set(false);
            let online = runtime.online();
            if let Some(cookies) = online.cookies() {
                changed.call(online.sign_in(cookies, &channel));
            }
        }
    });
    let leave = use_callback(move |()| {
        open.set(false);
        changed.call(runtime.online().sign_out());
    });
    let chosen = who
        .accounts
        .iter()
        .flat_map(|account| &account.channels)
        .find(|channel| channel.id == who.chosen)
        .cloned();
    let label = match (&chosen, waiting()) {
        (_, true) => tr("Signing in…").to_owned(),
        (Some(channel), _) => channel.name.clone(),
        (None, _) => tr("Account").to_owned(),
    };
    let settings = matches!(nav.here(), Route::Settings | Route::Setting(_));
    rsx! {
        button {
            r#type: "button",
            class: BUTTON,
            "aria-label": tr("Account menu"),
            "data-account-menu": "true",
            "aria-haspopup": "menu",
            "aria-expanded": "{open}",
            "aria-busy": waiting().then_some("true"),
            onclick: move |_| {
                let was = *open.peek();
                open.set(!was);
            },
            span { class: "ciel-account-icon grid size-7 flex-none place-items-center",
                if let Some(channel) = &chosen {
                    Avatar { src: channel.picture.clone(), name: channel.name.clone(), size: 28 }
                } else {
                    span { class: "grid size-7 place-items-center rounded-full bg-quinary text-secondary",
                        Icon { name: "PersonCropCircle", size: 17 }
                    }
                }
            }
            span { class: "sidebar-label min-w-0 flex-1 truncate", "{label}" }
        }
        if open() {
            Popover {
                place: "above-start",
                label: tr("Account"),
                width: "w-[min(260px,calc(100vw-16px))]",
                onclose: move |()| open.set(false),
                MenuItem {
                    symbol: "Gear",
                    onselect: move |()| {
                        open.set(false);
                        if settings {
                            nav.back();
                        } else {
                            nav.go(Route::Settings);
                        }
                    },
                    if settings { {tr("Close Settings")} } else { {tr("Settings")} }
                }
                MenuSeparator {}
                if !who.signed_in {
                    MenuItem {
                        symbol: "RectanglePortraitAndArrowRight",
                        trailing: rsx! { Icon { name: "ArrowUpRight", size: 13 } },
                        onselect: move |()| sign_in.call(()),
                        {tr("Sign in with Google")}
                    }
                }
                for account in who.accounts.clone() {
                    div {
                        key: "{account.name}",
                        role: "group",
                        MenuHeader { {account.email.clone().unwrap_or_else(|| account.name.clone())} }
                        for channel in account.channels.clone() {
                            MenuItem {
                                key: "{channel.id}",
                                checked: channel.id == who.chosen,
                                lead: rsx! {
                                    Avatar { src: channel.picture.clone(), name: channel.name.clone(), size: 20 }
                                },
                                trailing: channel.login.page_id.is_some().then(|| rsx! { {tr("Brand")} }),
                                onselect: {
                                    let channel = channel.clone();
                                    let chosen = who.chosen.clone();
                                    move |()| {
                                        if channel.id != chosen {
                                            choose.call(channel.clone());
                                        }
                                    }
                                },
                                "{channel.name}"
                            }
                        }
                    }
                }
                if who.signed_in {
                    // shortcut: the sign-in window starts fresh, so this replaces the
                    // first account instead of adding a second.
                    MenuItem {
                        trailing: rsx! { Icon { name: "ArrowUpRight", size: 13 } },
                        onselect: move |()| sign_in.call(()),
                        {tr("Add Account")}
                    }
                    MenuItem { destructive: true, onselect: move |()| leave.call(()), {tr("Disconnect from Ciel")} }
                }
            }
        }
    }
}
