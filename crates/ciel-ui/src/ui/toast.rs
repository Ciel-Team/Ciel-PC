//! Short messages above the player, one at a time.

use std::{rc::Rc, time::Duration};

use dioxus::{core::spawn_forever, prelude::*};

const SHOWN: Duration = Duration::from_millis(3200);

/// What a toast's button says and does.
#[derive(Clone)]
struct Action {
    label: &'static str,
    run: Rc<dyn Fn()>,
}

#[derive(Clone)]
struct Toast {
    id: u32,
    text: String,
    action: Option<Action>,
}

#[derive(Clone, Copy)]
pub struct Toasts {
    current: Signal<Option<Toast>>,
    count: Signal<u32>,
}

impl Toasts {
    pub fn use_new() -> Self {
        Self {
            current: use_signal(|| None),
            count: use_signal(|| 0),
        }
    }

    pub fn say(self, text: impl Into<String>) {
        self.show(text.into(), None, SHOWN);
    }

    /// The same with a button, such as "Undo".
    pub fn offer(self, text: impl Into<String>, label: &'static str, run: impl Fn() + 'static) {
        let action = Action {
            label,
            run: Rc::new(run),
        };
        // Long enough to click the button.
        self.show(text.into(), Some(action), SHOWN * 3 / 2);
    }

    fn show(mut self, text: String, action: Option<Action>, shown: Duration) {
        let id = *self.count.peek() + 1;
        self.count.set(id);
        self.current.set(Some(Toast { id, text, action }));
        let mut current = self.current;
        spawn_forever(async move {
            tokio::time::sleep(shown).await;
            if current.peek().as_ref().is_some_and(|now| now.id == id) {
                current.set(None);
            }
        });
    }
}

pub fn use_toasts() -> Toasts {
    use_context()
}

#[component]
pub fn ToastHost() -> Element {
    let mut current = use_toasts().current;
    rsx! {
        // A new element each time, so it appears above any open dialog.
        for Toast { id, text, action } in current() {
            div { key: "{id}", class: "pointer-events-none fixed inset-x-0 top-auto bottom-[96px] z-(--z-modal) flex justify-center overflow-visible px-4 py-0",
                "data-modal": "true",
                div { role: "status", "aria-live": "polite",
                    class: "pointer-events-auto flex max-w-[min(480px,100%)] animate-zoom items-center gap-3 rounded-pill bg-[rgba(30,30,34,0.92)] py-2.5 ps-5 pe-5 type-callout-medium text-white shadow-glass ring-1 ring-white/10 has-[button]:py-1.5 has-[button]:pe-1.5 [backdrop-filter:blur(20px)_saturate(180%)]",
                    span { class: "min-w-0 truncate", "{text}" }
                    if let Some(Action { label, run }) = action {
                        button {
                            class: "shrink-0 rounded-pill bg-white/14 px-3.5 py-1.5 type-callout-emphasized text-white hover:bg-white/22",
                            onclick: move |_| {
                                run();
                                current.set(None);
                            },
                            "{label}"
                        }
                    }
                }
            }
        }
    }
}
