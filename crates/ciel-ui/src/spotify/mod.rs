//! Spotify's web player, hidden while Ciel reads playlists, as on Android. You sign in on
//! it, and only it holds your sign-in.

mod script;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering::Relaxed},
        mpsc,
    },
    thread,
    time::Duration,
};

use anyhow::{Result, anyhow, bail};
use ciel_core::{model::Track, spotify::SignedOut};
use ciel_runtime::Runtime;
use dioxus::{
    desktop::{
        window,
        wry::{WebContext, WebView, WebViewBuilder},
    },
    prelude::*,
};
use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::state::use_runtime;

const PLAYER: &str = "https://open.spotify.com/";
/// The account name, kept while signed in.
pub const NAME: &str = "spotify.name";
/// Opening the page takes a few seconds by itself.
const PATIENCE: Duration = Duration::from_secs(45);
/// The page closes again when nothing happened for this long.
const IDLE: Duration = Duration::from_secs(120);
/// How often, and how long apart, to try removing files that are still in use.
const TRIES: usize = 20;
const LOOK_AGAIN: Duration = Duration::from_millis(500);

enum Order {
    Ask {
        number: u64,
        script: String,
        tell: mpsc::Sender<Value>,
    },
    Forget,
}

/// The way to the page, which only the window's own thread may touch.
#[derive(Clone)]
pub struct Spotify {
    orders: UnboundedSender<Order>,
    number: Arc<AtomicU64>,
    /// One question at a time.
    turn: Arc<Mutex<()>>,
    /// Each song's clip, asked for once.
    clips: Arc<Mutex<HashMap<String, Option<String>>>>,
}

impl Spotify {
    /// Asks through the page. Waits for the answer, so call this away from the window.
    pub fn ask(&self, operation: &str, variables: Value) -> Result<Value> {
        // shortcut: no Spotify on Linux yet, because a hidden page there needs extra X11
        // work.
        if cfg!(target_os = "linux") {
            bail!("Spotify works on Windows and macOS only so far");
        }
        let _turn = self.turn.lock().unwrap_or_else(PoisonError::into_inner);
        let number = self.number.fetch_add(1, Relaxed);
        let script = format!("ciel({number}, {}, {variables})", json!(operation));
        let (tell, hear) = mpsc::channel();
        let order = Order::Ask {
            number,
            script,
            tell,
        };
        let sent = self.orders.send(order);
        sent.map_err(|_| anyhow!("Ciel is closing"))?;
        let said = hear.recv_timeout(PATIENCE);
        let mut said = said.map_err(|_| anyhow!("Spotify didn’t answer"))?;
        match said["status"].as_u64() {
            Some(200) => Ok(said["body"].take()),
            Some(401) => Err(SignedOut.into()),
            Some(429) => bail!("Spotify is busy. Try again in a while"),
            Some(0) | None => bail!("Spotify didn’t answer: {}", said["problem"]),
            Some(status) => bail!("Spotify answered with error {status}"),
        }
    }

    /// Closes the page and deletes its files, the sign-in with them.
    pub fn forget(&self) {
        self.clips().clear();
        let _ = self.orders.send(Order::Forget);
    }

    /// The song's Canvas on Spotify, when signed in there and the switch is on. Waits for
    /// the answer, as `ask` does.
    pub fn clip(&self, runtime: &Runtime, track: &Track) -> Option<String> {
        if !signed_in(runtime) || !canvas_wanted(runtime) {
            return None;
        }
        if let Some(found) = self.clips().get(&track.video_id) {
            return found.clone();
        }
        let ask = |operation: &str, variables| self.ask(operation, variables);
        let found = ciel_core::spotify::canvas(ask, track)
            .inspect_err(|problem| eprintln!("spotify canvas: {problem:#}"))
            .ok()?;
        self.clips().insert(track.video_id.clone(), found.clone());
        found
    }

    fn clips(&self) -> MutexGuard<'_, HashMap<String, Option<String>>> {
        self.clips.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Where Spotify's page keeps its files, the sign-in among them.
pub fn folder(profile: &Path) -> PathBuf {
    profile.join("spotify")
}

fn remove(folder: PathBuf) {
    thread::spawn(move || {
        // The page's files stay in use for a moment after it closes.
        for _ in 0..TRIES {
            if !folder.exists() || std::fs::remove_dir_all(&folder).is_ok() {
                return;
            }
            thread::sleep(LOOK_AGAIN);
        }
        eprintln!("spotify: its files go when Ciel opens next");
    });
}

/// The page, and the folder it was given, which lives as long as it does.
type Page = (WebView, WebContext);

fn open(folder: &Path, say: UnboundedSender<String>) -> Result<Page> {
    let mut context = WebContext::new(Some(folder.to_owned()));
    let page = WebViewBuilder::new_with_web_context(&mut context)
        .with_visible(false)
        .with_focused(false)
        .with_initialization_script(script::SCRIPT)
        .with_ipc_handler(move |said| {
            if said.uri().host() == Some("open.spotify.com") {
                let _ = say.send(said.into_body());
            }
        })
        .with_url(PLAYER)
        .build_as_child(&*window().window)?;
    Ok((page, context))
}

/// Carries questions to the page and its answers back.
async fn serve(folder: PathBuf, mut orders: UnboundedReceiver<Order>) {
    let (say, mut said) = unbounded_channel();
    let mut page: Option<Page> = None;
    let mut ready = false;
    let mut asked: Option<(u64, String, mpsc::Sender<Value>)> = None;
    // Also after the page opened itself anew, which forgets the question.
    let send = |page: &Option<Page>, asked: &Option<(u64, String, mpsc::Sender<Value>)>| {
        if let (Some((page, _)), Some((_, script, _))) = (page, asked) {
            let _ = page.evaluate_script(script);
        }
    };
    loop {
        tokio::select! {
            order = orders.recv() => match order {
                None => break,
                Some(Order::Forget) => {
                    (page, asked) = (None, None);
                    remove(folder.clone());
                }
                Some(Order::Ask { number, script, tell }) => {
                    asked = Some((number, script, tell));
                    if page.is_none() {
                        ready = false;
                        match open(&folder, say.clone()) {
                            Ok(opened) => page = Some(opened),
                            Err(problem) => {
                                eprintln!("spotify: {problem:#}");
                                // Whoever is waiting hears at once.
                                asked = None;
                            }
                        }
                    } else if ready {
                        send(&page, &asked);
                    }
                }
            },
            Some(message) = said.recv() => {
                let Ok(message) = serde_json::from_str::<Value>(&message) else {
                    continue;
                };
                if message["ready"] == true {
                    ready = true;
                    send(&page, &asked);
                } else if let Some((.., tell)) =
                    asked.take_if(|(number, ..)| message["number"].as_u64() == Some(*number))
                {
                    let _ = tell.send(message);
                }
            }
            () = tokio::time::sleep(IDLE) => (page, asked) = (None, None),
        }
    }
}

/// Whether a Spotify account is signed in here.
pub fn signed_in(runtime: &Runtime) -> bool {
    runtime.online().store().extension.get(NAME).is_some()
}

/// The "Spotify Canvas" switch, saved as version 2 saved it.
pub fn canvas_wanted(runtime: &Runtime) -> bool {
    let store = runtime.online().store();
    let kept = store.settings.get("spotify");
    kept.and_then(|kept| kept["canvas"].as_bool())
        .unwrap_or(true)
}

/// Makes Spotify's page available everywhere.
pub fn use_spotify() {
    let runtime = use_runtime();
    let (spotify, orders) = use_hook(|| {
        let (orders, heard) = unbounded_channel();
        let spotify = Spotify {
            orders,
            number: Arc::default(),
            turn: Arc::default(),
            clips: Arc::default(),
        };
        (spotify, std::rc::Rc::new(std::cell::Cell::new(Some(heard))))
    });
    use_context_provider(|| spotify.clone());
    use_future(move || {
        let heard = orders.take();
        let profile = runtime.online().profile().to_owned();
        let signed_in = runtime.online().store().extension.get(NAME).is_some();
        async move {
            // What may be left of a sign-in that was ended.
            if !signed_in && folder(&profile).exists() {
                remove(folder(&profile));
            }
            if let Some(heard) = heard {
                serve(folder(&profile), heard).await;
            }
        }
    });
}
