//! A service's own web player, hidden while Ciel reads lists from it. You sign in on it,
//! and only it holds your sign-in.

use std::{
    fmt,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering::Relaxed},
        mpsc,
    },
    thread,
    time::Duration,
};

use anyhow::{Result, anyhow, bail};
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

/// Opening the page takes a few seconds by itself.
const PATIENCE: Duration = Duration::from_secs(45);
/// The page closes again when nothing happened for this long.
const IDLE: Duration = Duration::from_secs(120);
/// How often, and how long apart, to try removing files that are still in use.
const TRIES: usize = 20;
const LOOK_AGAIN: Duration = Duration::from_millis(500);

/// A service whose web player Ciel reads.
pub struct Site {
    /// Names its folder, and the account's name kept while signed in.
    pub key: &'static str,
    /// As people know it.
    pub name: &'static str,
    pub url: &'static str,
    /// Only messages from this host are heard.
    pub host: &'static str,
    /// Run in the page: it defines `ciel(number, operation, variables)`.
    pub script: &'static str,
}

/// The site sees nobody signed in.
#[derive(Debug)]
pub struct SignedOut(pub &'static str);

impl fmt::Display for SignedOut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Sign in to {} again", self.0)
    }
}

impl std::error::Error for SignedOut {}

enum Order {
    Ask {
        number: u64,
        script: String,
        tell: mpsc::Sender<Value>,
    },
    Close,
    Forget,
}

/// The way to the page, which only the window's own thread may touch.
#[derive(Clone)]
pub struct WebPlayer {
    site: &'static Site,
    orders: UnboundedSender<Order>,
    number: Arc<AtomicU64>,
    /// One question at a time.
    turn: Arc<Mutex<()>>,
}

impl WebPlayer {
    /// Asks through the page. Waits for the answer, so call this away from the window.
    pub fn ask(&self, operation: &str, variables: Value) -> Result<Value> {
        let name = self.site.name;
        // shortcut: nothing on Linux yet, because a hidden page there needs extra X11
        // work.
        if cfg!(target_os = "linux") {
            bail!("{name} works on Windows and macOS only so far");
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
        if matches!(said, Err(mpsc::RecvTimeoutError::Timeout)) {
            // It may have left its own site, where the script isn't.
            self.close();
        }
        let mut said = said.map_err(|_| anyhow!("{name} didn’t answer"))?;
        match said["status"].as_u64() {
            Some(200) => Ok(said["body"].take()),
            Some(401) => Err(SignedOut(name).into()),
            Some(429) => bail!("{name} is busy. Try again in a while"),
            Some(0) | None => bail!("{name} didn’t answer: {}", said["problem"]),
            Some(status) => bail!("{name} answered with error {status}"),
        }
    }

    /// Closes the page, keeping its files. The next question opens it anew.
    pub fn close(&self) {
        let _ = self.orders.send(Order::Close);
    }

    /// Closes the page and deletes its files, the sign-in with them.
    pub fn forget(&self) {
        let _ = self.orders.send(Order::Forget);
    }
}

/// Where the site's page keeps its files, the sign-in among them.
pub fn folder(profile: &Path, site: &Site) -> PathBuf {
    profile.join(site.key)
}

/// Where the signed-in account's name is kept.
pub fn name_key(site: &Site) -> String {
    format!("{}.name", site.key)
}

/// Whether an account is signed in here.
pub fn signed_in(runtime: &Runtime, site: &Site) -> bool {
    let store = runtime.online().store();
    store.extension.get(&name_key(site)).is_some()
}

/// The account's name, kept while signed in.
pub fn kept_name(runtime: &Runtime, site: &Site) -> Option<String> {
    let store = runtime.online().store();
    store
        .extension
        .get(&name_key(site))?
        .as_str()
        .map(str::to_owned)
}

/// Keeps the account's name, or with `None` forgets the sign-in happened.
pub fn keep_name(runtime: &Runtime, site: &Site, name: Option<&str>) {
    let mut store = runtime.online().store();
    match name {
        Some(name) => store.extension.set(&name_key(site), name.into()),
        None => store.extension.remove(&name_key(site)),
    }
    if let Err(problem) = store.extension.save() {
        eprintln!("{}: {problem:#}", site.key);
    }
}

/// Makes the site's page available. A hook: call it where the app starts.
pub fn use_web_player(site: &'static Site) -> WebPlayer {
    let runtime = use_runtime();
    let (player, orders) = use_hook(|| {
        let (orders, heard) = unbounded_channel();
        let player = WebPlayer {
            site,
            orders,
            number: Arc::default(),
            turn: Arc::default(),
        };
        (player, std::rc::Rc::new(std::cell::Cell::new(Some(heard))))
    });
    use_future(move || {
        let heard = orders.take();
        let folder = folder(runtime.online().profile(), site);
        let signed_in = signed_in(&runtime, site);
        async move {
            // What may be left of a sign-in that was ended.
            if !signed_in && folder.exists() {
                remove(site, folder.clone());
            }
            if let Some(heard) = heard {
                serve(site, folder, heard).await;
            }
        }
    });
    player
}

fn remove(site: &'static Site, folder: PathBuf) {
    thread::spawn(move || {
        // The page's files stay in use for a moment after it closes.
        for _ in 0..TRIES {
            if !folder.exists() || std::fs::remove_dir_all(&folder).is_ok() {
                return;
            }
            thread::sleep(LOOK_AGAIN);
        }
        eprintln!("{}: its files go when Ciel opens next", site.key);
    });
}

/// The page, and the folder it was given, which lives as long as it does.
type Page = (WebView, WebContext);

fn open(site: &'static Site, folder: &Path, say: UnboundedSender<String>) -> Result<Page> {
    let mut context = WebContext::new(Some(folder.to_owned()));
    let page = WebViewBuilder::new_with_web_context(&mut context)
        .with_visible(false)
        .with_focused(false)
        .with_initialization_script(site.script)
        .with_ipc_handler(move |said| {
            if said.uri().host() == Some(site.host) {
                let _ = say.send(said.into_body());
            }
        })
        .with_url(site.url)
        .build_as_child(&*window().window)?;
    Ok((page, context))
}

/// Carries questions to the page and its answers back.
async fn serve(site: &'static Site, folder: PathBuf, mut orders: UnboundedReceiver<Order>) {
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
                Some(Order::Close) => (page, asked) = (None, None),
                Some(Order::Forget) => {
                    (page, asked) = (None, None);
                    remove(site, folder.clone());
                }
                Some(Order::Ask { number, script, tell }) => {
                    asked = Some((number, script, tell));
                    if page.is_none() {
                        ready = false;
                        match open(site, &folder, say.clone()) {
                            Ok(opened) => page = Some(opened),
                            Err(problem) => {
                                eprintln!("{}: {problem:#}", site.key);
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
