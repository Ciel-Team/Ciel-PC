//! State shared by every screen: what the player last reported, and the search box.

use std::sync::Arc;

use ciel_core::player::Entry;
use ciel_runtime::{Runtime, player::Now};
use dioxus::prelude::*;

/// The player's latest state. Position is stored separately so it does not redraw the
/// queue every second.
#[derive(Clone, Copy)]
pub struct Heard {
    pub now: Signal<Now>,
    pub queue: Signal<(Vec<Entry>, usize)>,
}

/// Counts changes to saved songs and likes, so lists reload them.
#[derive(Clone, Copy)]
pub struct SavedChanged(pub Signal<u32>);

/// What is in the search box, and what was last searched for. Kept while other pages are open.
#[derive(Clone, Copy)]
pub struct SearchText {
    pub typed: Signal<String>,
    pub asked: Signal<String>,
}

pub fn use_runtime() -> Arc<Runtime> {
    use_context()
}

/// Follows the runtime while the window is open.
pub fn use_heard() -> Heard {
    let runtime = use_runtime();
    let first = use_hook(|| runtime.snapshot());
    let mut now = use_signal(|| first.now.clone());
    let mut queue = use_signal(|| (first.queue.clone(), first.at));
    use_future(move || {
        let mut heard = runtime.subscribe();
        async move {
            loop {
                let said = heard.borrow_and_update().clone();
                if *now.peek() != said.now {
                    now.set(said.now);
                }
                if queue.peek().1 != said.at || queue.peek().0 != said.queue {
                    queue.set((said.queue, said.at));
                }
                if heard.changed().await.is_err() {
                    break;
                }
            }
        }
    });
    use_context_provider(|| Heard { now, queue })
}
