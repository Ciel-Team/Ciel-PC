//! Settings › Desktop, plus other computer options: notifications, start at sign-in and
//! versions.

use ciel_core::updates::{self, Update};
use ciel_platform::startup;
use dioxus::prelude::*;

use super::backup::Backup;
use super::kit::{
    FOOTER, Frame, GROUP, HEADING, LinkRow, ROW, ROW_DETAIL, ROW_TEXT, SECONDARY_BUTTON, Toggle,
};
use crate::i18n::{fill, tr};
#[cfg(windows)]
use crate::player::{TASKBAR, TaskbarOn};
use crate::{
    announce::ANNOUNCE,
    icons::Icon,
    state::use_runtime,
    tray,
    update::{CODE, CURRENT, NIGHTLY_UPDATES, Updates, wants_nightly},
};

fn keep() -> &'static str {
    if cfg!(target_os = "macos") {
        tr("Keep in Menu Bar When Closed")
    } else {
        tr("Keep in System Tray When Closed")
    }
}
fn keep_detail() -> &'static str {
    if cfg!(target_os = "macos") {
        tr("Closing the window keeps the music playing. Quit from the menu bar icon or with ⌘Q.")
    } else {
        tr("Closing the window keeps the music playing. Quit from the tray icon.")
    }
}

#[component]
pub fn Desktop() -> Element {
    let runtime = use_runtime();
    let app_id = runtime.online().app_id();
    let mut hides = use_signal({
        let runtime = runtime.clone();
        move || tray::closes_to_tray(runtime.online())
    });
    let mut on = use_signal({
        let app_id = app_id.clone();
        move || startup::opens_at_sign_in(&app_id)
    });
    let mut announces = use_signal({
        let runtime = runtime.clone();
        move || {
            let store = runtime.online().store();
            store.settings.get(ANNOUNCE).and_then(|v| v.as_bool()) == Some(true)
        }
    });
    let mut problem = use_signal(|| None::<String>);
    let kept = runtime.clone();
    rsx! {
        Frame { title: tr("Desktop"),
            section { class: GROUP,
                if cfg!(windows) {
                    TaskbarRow {}
                }
                Toggle {
                    label: keep(),
                    detail: keep_detail(),
                    icon: "Desktopcomputer",
                    checked: hides(),
                    onchange: move |on| {
                        runtime.online().keep_desktop_switch(tray::CLOSE_TO_TRAY, on);
                        hides.set(on);
                    },
                }
                Toggle {
                    label: tr("Notify on a new song"),
                    detail: tr("A notification with its name while Ciel is in the background."),
                    icon: "Sparkles",
                    checked: announces(),
                    onchange: move |on| {
                        kept.online().keep(ANNOUNCE, serde_json::json!(on));
                        announces.set(on);
                    },
                }
                Toggle {
                    label: tr("Open at sign-in"),
                    detail: tr("Start Ciel when you sign in to this computer."),
                    icon: "RectanglePortraitAndArrowRight",
                    checked: on(),
                    onchange: move |to| {
                        let done = startup::set_opens_at_sign_in(&app_id, to);
                        problem.set(done.err().map(|p| fill("That couldn’t be changed: {problem}", &[("problem", &format!("{p:#}"))])));
                        on.set(startup::opens_at_sign_in(&app_id));
                    },
                }
            }
            if let Some(problem) = problem() {
                p { class: FOOTER, role: "alert", "{problem}" }
            }
            Backup {}
            Versions {}
        }
    }
}

#[component]
fn TaskbarRow() -> Element {
    #[cfg(windows)]
    {
        let runtime = use_runtime();
        let TaskbarOn(mut shown) = use_context();
        rsx! {
            Toggle {
                label: tr("Taskbar Player"),
                detail: tr("Show playback controls directly on the Windows taskbar."),
                icon: "Macwindow",
                checked: shown(),
                onchange: move |on| {
                    runtime.online().keep_desktop_switch(TASKBAR, on);
                    shown.set(on);
                },
            }
        }
    }
    #[cfg(not(windows))]
    rsx! {}
}

/// One press to the newest version older than this one, as the phone's Version rollback.
#[component]
pub fn Rollback() -> Element {
    let offers = use_context::<Updates>();
    let mut said = use_signal(|| tr("Install a previous version of Ciel").to_owned());
    let mut asking = use_signal(|| false);
    let find = use_callback(move |()| {
        if *asking.peek() {
            return;
        }
        asking.set(true);
        said.set(tr("Looking…").to_owned());
        spawn(async move {
            // Full releases only: rolling back shouldn't land on a test build.
            match tokio::task::spawn_blocking(|| updates::versions(CURRENT, false)).await {
                Ok(Ok(all)) => {
                    let mut older = all.into_iter();
                    match older.find(|one| updates::is_newer(CURRENT, &one.version)) {
                        Some(one) => {
                            said.set(fill(
                                "Previous: Ciel {version}",
                                &[("version", &one.version)],
                            ));
                            offers.offer(one, true);
                        }
                        None => said.set(tr("No older version for this computer").to_owned()),
                    }
                }
                Ok(Err(_)) => said.set(tr("GitHub couldn’t be reached").to_owned()),
                Err(_) => said.set(tr("That stopped unexpectedly").to_owned()),
            }
            asking.set(false);
        });
    });
    rsx! {
        LinkRow {
            lead: rsx! { Icon { name: "ArrowUturnBackward", size: 20 } },
            title: tr("Version Rollback"),
            value: said(),
            onclick: move |()| find.call(()),
        }
    }
}

/// Releases with an installer for this computer, to switch to any of them.
#[component]
fn Versions() -> Element {
    let offers = use_context::<Updates>();
    let mut found = use_signal(Vec::<Update>::new);
    let mut said = use_signal(String::new);
    let mut asking = use_signal(|| false);
    let runtime = use_runtime();
    let mut nightly = use_signal({
        let runtime = runtime.clone();
        move || wants_nightly(runtime.online())
    });
    let list = move |_| async move {
        asking.set(true);
        said.set(String::new());
        let tests = nightly();
        match tokio::task::spawn_blocking(move || updates::versions(CURRENT, tests)).await {
            Ok(Ok(versions)) => {
                if versions.is_empty() {
                    said.set(tr("No other versions have an installer for this computer.").into());
                }
                found.set(versions);
            }
            Ok(Err(problem)) => said.set(fill(
                "GitHub couldn’t be reached: {problem}",
                &[("problem", &problem)],
            )),
            Err(_) => said.set(tr("That stopped unexpectedly.").into()),
        }
        asking.set(false);
    };
    rsx! {
        h2 { class: HEADING, {tr("Versions")} }
        section { class: GROUP,
            Toggle {
                label: tr("Nightly updates"),
                detail: tr("Offer test builds of the newest changes, before they are released."),
                icon: "Sparkles",
                checked: nightly(),
                onchange: move |on| {
                    runtime.online().keep_desktop_switch(NIGHTLY_UPDATES, on);
                    nightly.set(on);
                    // The list was made for the other setting.
                    found.set(Vec::new());
                    if !on {
                        return;
                    }
                    // Looked for at once, not at the next six-hourly check.
                    spawn(async move {
                        let found = tokio::task::spawn_blocking(|| updates::check(CURRENT, true));
                        if let Ok(Ok(Some(update))) = found.await {
                            offers.offer(update, true);
                        }
                    });
                },
            }
            div { class: "{ROW} gap-3",
                span { class: ROW_TEXT,
                    span { "Ciel {CURRENT} ({CODE})" }
                    if !said().is_empty() {
                        span { class: ROW_DETAIL, "{said}" }
                    }
                }
                button { class: SECONDARY_BUTTON, disabled: asking(), onclick: list, {tr("Show Versions")} }
            }
            for update in found() {
                div { key: "{update.version}", class: "{ROW} gap-3",
                    span { "{update.version}" }
                    button { class: SECONDARY_BUTTON, onclick: move |_| offers.offer(update.clone(), true),
                        if updates::is_newer(CURRENT, &update.version) { {tr("Go back")} } else { {tr("Update")} }
                    }
                }
            }
        }
    }
}
