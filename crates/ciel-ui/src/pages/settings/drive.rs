//! Settings › Desktop › Backup › Google Drive: the phone's Drive backup, from here.

use anyhow::Result;
use chrono::{Local, TimeZone};
use ciel_core::backup::drive::Device;
use ciel_runtime::{Runtime, drive};
use dioxus::prelude::*;
use serde_json::Value;

use super::{
    backup,
    kit::{CONTROL_ROW, GROUP, HEADING, INPUT, ROW, ROW_DETAIL, ROW_TEXT, SECONDARY_BUTTON},
};
use crate::state::use_runtime;

#[derive(Clone)]
enum Job {
    SignIn(String, String),
    SignOut,
    BackUp,
    List,
    Restore(Device),
}

/// What a job says when it is done, and the devices it found.
type Done = (String, Option<Vec<Device>>);

fn work(runtime: &Runtime, job: Job) -> Result<Done> {
    let online = runtime.online();
    let said = match job {
        Job::SignIn(id, secret) => {
            drive::sign_in(online, (&id, &secret))?;
            "Signed in to Google.".to_owned()
        }
        Job::SignOut => {
            drive::sign_out(online)?;
            return Ok(("Signed out of Google.".to_owned(), Some(Vec::new())));
        }
        Job::BackUp => {
            let values = backup::settings_files(runtime);
            let files: Vec<(&str, &Value)> = values.iter().map(|(n, v)| (*n, v)).collect();
            let name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Ciel desktop".into());
            let (me, _) = drive::open(online)?.push(
                &drive::device(online),
                &name,
                env!("CARGO_PKG_VERSION"),
                &files,
                runtime.replay().sessions(),
            )?;
            drive::keep_device(online, &me);
            "Backed up to Google Drive.".to_owned()
        }
        Job::List => {
            let found = drive::open(online)?.devices()?;
            let said = match found.is_empty() {
                true => "Nothing has backed up to Google Drive yet.",
                false => "",
            };
            return Ok((said.to_owned(), Some(found)));
        }
        Job::Restore(device) => {
            let held = drive::open(online)?.fetch(&device)?;
            backup::restore(runtime, &serde_json::to_vec(&held)?)?
        }
    };
    Ok((said, None))
}

fn detail(device: &Device) -> String {
    let when = Local.timestamp_millis_opt(device.updated_at).single();
    let when = when.map_or_else(String::new, |at| at.format("%-d %b %Y").to_string());
    format!("Backed up {when} · Months: {}", device.months.len())
}

#[component]
pub fn GoogleDrive() -> Element {
    let runtime = use_runtime();
    let mut said = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut signed = use_signal({
        let runtime = runtime.clone();
        move || drive::signed_in(runtime.online())
    });
    let mut devices = use_signal(Vec::<Device>::new);
    let id = use_signal(String::new);
    let secret = use_signal(String::new);
    // One job at a time, off the window's thread.
    let run = use_callback(move |job: Job| {
        if *busy.peek() {
            return;
        }
        busy.set(true);
        said.set(match job {
            Job::SignIn(..) => "Waiting for Google in your browser…".to_owned(),
            _ => "Working…".to_owned(),
        });
        let runtime = runtime.clone();
        spawn(async move {
            let done = tokio::task::spawn_blocking(move || {
                let done = work(&runtime, job);
                (done, drive::signed_in(runtime.online()))
            });
            match done.await {
                Ok((done, now)) => {
                    signed.set(now);
                    match done {
                        Ok((text, found)) => {
                            said.set(text);
                            if let Some(found) = found {
                                devices.set(found);
                            }
                        }
                        Err(problem) => said.set(format!("{problem:#}")),
                    }
                }
                Err(problem) => said.set(problem.to_string()),
            }
            busy.set(false);
        });
    });
    let button = |label: &'static str, job: Job| {
        rsx! {
            button {
                r#type: "button",
                class: SECONDARY_BUTTON,
                disabled: busy(),
                onclick: move |_| run.call(job.clone()),
                "{label}"
            }
        }
    };
    rsx! {
        h2 { class: HEADING, "Google Drive" }
        section { class: GROUP,
            if !signed() {
                if !drive::built_in() {
                    for (label, mut value) in [("Google client ID", id), ("Client secret", secret)] {
                        label { key: "{label}", class: CONTROL_ROW,
                            span { "{label}" }
                            input {
                                class: INPUT,
                                r#type: "password",
                                autocomplete: "off",
                                spellcheck: false,
                                value: "{value}",
                                onkeydown: crate::keys::stay,
                                oninput: move |event| value.set(event.value()),
                            }
                        }
                    }
                }
                div { class: "{ROW} gap-3",
                    span { class: ROW_TEXT,
                        span { "Sign In to Google" }
                        span { class: ROW_DETAIL,
                            "Backups go to a hidden folder only Ciel can open, the one the phone uses."
                        }
                    }
                    button {
                        r#type: "button",
                        class: SECONDARY_BUTTON,
                        disabled: busy(),
                        onclick: move |_| run.call(Job::SignIn(id(), secret())),
                        "Sign In"
                    }
                }
            } else {
                div { class: "{ROW} gap-3",
                    span { class: ROW_TEXT,
                        span { "Back Up to Google Drive" }
                        span { class: ROW_DETAIL,
                            "Your Wrapped and settings. The phone adds this computer’s listening to its own."
                        }
                    }
                    {button("Back Up", Job::BackUp)}
                }
                div { class: "{ROW} gap-3",
                    span { class: ROW_TEXT,
                        span { "Restore from Google Drive" }
                        span { class: ROW_DETAIL, "From the phone or another computer." }
                    }
                    {button("Show", Job::List)}
                }
                for device in devices() {
                    div { key: "{device.id}", class: "{ROW} gap-3",
                        span { class: ROW_TEXT,
                            span { "{device.name}" }
                            span { class: ROW_DETAIL, {detail(&device)} }
                        }
                        {button("Restore", Job::Restore(device.clone()))}
                    }
                }
                div { class: "{ROW} gap-3",
                    span { class: ROW_TEXT,
                        span { "Google Account" }
                        span { class: ROW_DETAIL, "Signed in on this computer." }
                    }
                    {button("Sign Out", Job::SignOut)}
                }
            }
        }
        if !said().is_empty() {
            p { class: "mx-4 mt-2 type-callout text-secondary", role: "status", "{said}" }
        }
    }
}
