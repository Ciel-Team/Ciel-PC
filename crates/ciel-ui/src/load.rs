//! Loads data off the interface thread and caches it for a while, so going back is
//! instant.

use std::{any::Any, cell::RefCell, collections::HashMap, rc::Rc, time::Duration, time::Instant};

use anyhow::Result;
use ciel_runtime::online::Online;
use dioxus::prelude::*;

use crate::i18n::tr;
use crate::state::use_runtime;

/// How long a cached page is used before reloading.
const FRESH: Duration = Duration::from_secs(5 * 60);

pub type Kept = Rc<RefCell<HashMap<String, (Instant, Rc<dyn Any>)>>>;

pub enum Load<T> {
    Waiting,
    Ready(Rc<T>),
    Failed(Rc<str>),
}

impl<T> Clone for Load<T> {
    fn clone(&self) -> Self {
        match self {
            Self::Waiting => Self::Waiting,
            Self::Ready(value) => Self::Ready(value.clone()),
            Self::Failed(why) => Self::Failed(why.clone()),
        }
    }
}

fn kept<T: 'static>(cache: &Kept, key: &str) -> Option<(Instant, Rc<T>)> {
    let cache = cache.borrow();
    let (at, value) = cache.get(key)?;
    Some((*at, value.clone().downcast().ok()?))
}

/// The result of `fetch` for `key`, and a way to retry after an error.
pub fn use_page<T: Send + 'static>(
    key: String,
    fetch: impl Fn(&Online) -> Result<T> + Clone + Send + 'static,
) -> (Load<T>, Callback<()>) {
    let runtime = use_runtime();
    let cache = use_context::<Kept>();
    let mut attempt = use_signal(|| 0_u32);
    let mut state = use_signal(|| match kept::<T>(&cache, &key) {
        Some((_, value)) => Load::Ready(value),
        None => Load::Waiting,
    });
    use_future(move || {
        // Reading it makes a retry run this again.
        let _ = attempt();
        let online = runtime.online().clone();
        let (fetch, cache, key) = (fetch.clone(), cache.clone(), key.clone());
        async move {
            if kept::<T>(&cache, &key).is_some_and(|(at, _)| at.elapsed() < FRESH) {
                return;
            }
            match tokio::task::spawn_blocking(move || fetch(&online)).await {
                Ok(Ok(value)) => {
                    let value = Rc::new(value);
                    cache
                        .borrow_mut()
                        .insert(key, (Instant::now(), value.clone()));
                    state.set(Load::Ready(value));
                }
                Ok(Err(problem)) => {
                    // Keep showing the old page rather than an error.
                    if !matches!(&*state.peek(), Load::Ready(_)) {
                        state.set(Load::Failed(format!("{problem:#}").into()));
                    }
                }
                Err(_) => state.set(Load::Failed(tr("Loading stopped unexpectedly.").into())),
            }
        }
    });
    let again = use_callback(move |()| {
        state.set(Load::Waiting);
        attempt += 1;
    });
    let shown = state.read().clone();
    (shown, again)
}
