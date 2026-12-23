//! Turns AutoMix on, after a memory-use warning unless dismissed for good.

use dioxus::prelude::*;
use serde_json::{Value, json};

use crate::i18n::tr;
use crate::{state::use_runtime, ui::dialog::ConfirmDialog};

/// Set once "Don't show this again" is ticked.
const DISMISSED: &str = "automixMemoryWarning";

const WARNING: &str = "Automix studies each new song on this computer. For about a minute it can use up to 1 GB of memory.";

#[derive(Clone, PartialEq)]
pub struct TurnOn {
    pub turn_on: Callback<()>,
    /// Render this wherever `turn_on` is called.
    pub dialog: Element,
}

pub fn use_turn_on_automix() -> TurnOn {
    let runtime = use_runtime();
    let mut asking = use_signal(|| false);
    let remember = use_signal(|| false);
    let turn_on = use_callback({
        let runtime = runtime.clone();
        move |()| {
            let store = runtime.online().store();
            let dismissed = store.settings.get(DISMISSED).and_then(Value::as_bool);
            drop(store);
            if dismissed == Some(true) {
                runtime.player().set_automix(true);
            } else {
                asking.set(true);
            }
        }
    });
    let dialog = rsx! {
        if asking() {
            ConfirmDialog {
                title: tr("Automix Uses More Memory"),
                description: tr(WARNING),
                confirm: tr("Turn On Automix"),
                remember,
                onconfirm: move |()| {
                    if *remember.peek() {
                        runtime.online().keep(DISMISSED, json!(true));
                    }
                    asking.set(false);
                    runtime.player().set_automix(true);
                },
                oncancel: move |()| asking.set(false),
            }
        }
    };
    TurnOn { turn_on, dialog }
}
