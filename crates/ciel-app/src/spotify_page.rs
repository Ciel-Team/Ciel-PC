//! Spotify's own web player, open out of sight while Ciel reads playlists, as on Android.
//! The person signed in on it, and it stays the only one that holds their sign-in.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU64, Ordering::Relaxed},
        mpsc::{self, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Result, anyhow, bail};
use ciel_core::spotify::SignedOut;
use serde_json::{Value, json};
use slint::{ComponentHandle, Timer, winit_030::WinitWindowAccessor};
use wry::{WebContext, WebView, WebViewBuilder};

use crate::{App, sign_in::Service};

const PLAYER: &str = "https://open.spotify.com/";
/// Opening the page takes a few seconds by itself.
const PATIENCE: Duration = Duration::from_secs(45);
/// The page closes again when nothing was asked for this long.
const IDLE: Duration = Duration::from_secs(120);
/// How often, and how long apart, to try removing files that are still in use.
const TRIES: usize = 20;
const LOOK_AGAIN: Duration = Duration::from_millis(500);

/// One question at a time.
static TURN: Mutex<()> = Mutex::new(());
static NUMBER: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// Only the window's own thread may touch the page.
    static HERE: RefCell<Here> = RefCell::default();
}

#[derive(Default)]
struct Here {
    window: slint::Weak<App>,
    folder: PathBuf,
    page: Option<WebView>,
    opening: bool,
    ready: bool,
    asked: Option<Question>,
    last: Option<Instant>,
}

struct Question {
    number: u64,
    script: String,
    tell: Sender<Value>,
}

/// Where Spotify's page keeps its files, the sign-in among them.
pub fn folder(profile: &Path) -> PathBuf {
    profile.join("spotify")
}

pub fn join(app: &App, profile: &Path) {
    HERE.with_borrow_mut(|here| {
        here.window = app.as_weak();
        here.folder = folder(profile);
    });
}

/// Signing in on Spotify's own page.
pub fn service() -> Service<()> {
    Service {
        start: "https://accounts.spotify.com/login?continue=https%3A%2F%2Fopen.spotify.com%2F",
        // The page that reads the playlists later needs to find the sign-in.
        private: false,
        finished: |page| {
            let there = page.url().ok()?.starts_with(PLAYER);
            let cookies = there.then(|| page.cookies_for_url(PLAYER).ok())??;
            cookies.iter().any(|it| it.name() == "sp_dc").then_some(())
        },
    }
}

/// Asks through the page. Waits for the answer, so call this away from the window.
pub fn ask(operation: &str, variables: Value) -> Result<Value> {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let number = NUMBER.fetch_add(1, Relaxed);
    let script = format!("ciel({number}, {}, {variables})", json!(operation));
    let (tell, hear) = mpsc::channel();
    let question = Question {
        number,
        script,
        tell,
    };
    slint::invoke_from_event_loop(move || put(question))?;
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
pub fn forget(profile: &Path) {
    let page = HERE.with_borrow_mut(|here| here.page.take());
    drop(page);
    let folder = folder(profile);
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

fn put(question: Question) {
    let open = HERE.with_borrow_mut(|here| {
        here.asked = Some(question);
        here.last = Some(Instant::now());
        here.send();
        let open = here.page.is_none() && !here.opening;
        here.opening |= open;
        open
    });
    if open {
        let _ = slint::spawn_local(async {
            let page = open_page().await;
            HERE.with_borrow_mut(|here| {
                here.opening = false;
                match page {
                    Ok(page) => here.page = Some(page),
                    Err(problem) => {
                        eprintln!("spotify: {problem:#}");
                        // Whoever is waiting hears at once.
                        here.asked = None;
                    }
                }
                here.send();
            });
        });
    }
    Timer::single_shot(IDLE, || {
        let page = HERE.with_borrow_mut(|here| {
            let idle = here.last.is_some_and(|last| last.elapsed() >= IDLE);
            here.page.take_if(|_| idle && here.asked.is_none())
        });
        drop(page);
    });
}

async fn open_page() -> Result<WebView> {
    let (window, folder) = HERE.with_borrow_mut(|here| {
        here.ready = false;
        (here.window.clone(), here.folder.clone())
    });
    let app = window.upgrade().ok_or(anyhow!("Ciel is closing"))?;
    let parent = app.window().winit_window().await?;
    let mut context = WebContext::new(Some(folder));
    let page = WebViewBuilder::new_with_web_context(&mut context)
        .with_visible(false)
        .with_focused(false)
        .with_initialization_script(include_str!("spotify_page.js"))
        .with_ipc_handler(|said| {
            if said.uri().host() == Some("open.spotify.com") {
                hear(said.body());
            }
        })
        .with_url(PLAYER)
        .build_as_child(&*parent)?;
    Ok(page)
}

fn hear(said: &str) {
    let Ok(said) = serde_json::from_str::<Value>(said) else {
        return;
    };
    HERE.with_borrow_mut(|here| {
        if said["ready"] == true {
            here.ready = true;
            here.send();
        } else if let Some(asked) = here
            .asked
            .take_if(|it| said["number"].as_u64() == Some(it.number))
        {
            let _ = asked.tell.send(said);
        }
    });
}

impl Here {
    /// Also after the page opened itself anew, which forgets the question.
    fn send(&self) {
        if let (Some(page), Some(asked), true) = (&self.page, &self.asked, self.ready) {
            let _ = page.evaluate_script(&asked.script);
        }
    }
}
