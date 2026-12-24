//! Signing in: a second Ciel process shows Google's page in a plain window and returns
//! its cookies. Ciel never sees what you type, the page saves nothing to disk, and
//! cookies only travel between these two processes.

use std::{
    cell::{Cell, RefCell},
    env,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
    time::{Duration, Instant},
};

use crate::{
    accounts::SITES,
    i18n::{fill, tr},
    web_player::Site,
};
use anyhow::{Context, Result};
use ciel_core::youtube::{Cookies, MUSIC};
use dioxus::desktop::{
    LogicalSize,
    tao::{
        event::{Event, WindowEvent},
        event_loop::{ControlFlow, EventLoop},
        window::{Window, WindowBuilder},
    },
    wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder},
};

/// Starts Ciel as the sign-in window, followed by the folder for the page's files.
pub const FLAG: &str = "--sign-in";
const START: &str = "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F";
const LOOK: Duration = Duration::from_millis(500);
/// The same window for Spotify, whose page keeps its sign-in in the folder.
pub const SPOTIFY_FLAG: &str = "--sign-in-spotify";
const SPOTIFY: &str = "https://open.spotify.com/";
const SPOTIFY_START: &str =
    "https://accounts.spotify.com/login?continue=https%3A%2F%2Fopen.spotify.com%2F";
/// The window for another service, followed by its name and folder.
pub const SERVICE_FLAG: &str = "--sign-in-service";
/// How many looks pass between asking a service whether you are in.
const EVERY: u32 = 4;
const SIGNED_IN: &str = "signed in\n";

/// Shows Spotify's own sign-in and waits for it. Whether it finished.
pub fn spotify(folder: &Path) -> Result<bool> {
    waited(&[SPOTIFY_FLAG], folder)
}

/// Shows another service's own sign-in and waits for it. Whether it finished.
pub fn service(folder: &Path, key: &str) -> Result<bool> {
    waited(&[SERVICE_FLAG, key], folder)
}

fn waited(args: &[&str], folder: &Path) -> Result<bool> {
    let shown = Command::new(env::current_exe()?)
        .args(args)
        .arg(folder)
        .output()
        .context("Couldn’t open the sign-in window")?;
    Ok(shown.stdout == SIGNED_IN.as_bytes())
}

fn spotify_finished(page: &WebView) -> Option<String> {
    let there = page.url().ok()?.starts_with(SPOTIFY);
    let cookies = there.then(|| page.cookies_for_url(SPOTIFY).ok())??;
    let signed = cookies.iter().any(|cookie| cookie.name() == "sp_dc");
    signed.then(|| SIGNED_IN.to_owned())
}

/// Which sign-in window this process is.
pub enum Who {
    YouTubeMusic,
    Spotify,
    Service(&'static Site),
}

/// Whose window these arguments ask for, and the folder for its page.
pub fn asked(args: &[String]) -> Option<(Who, PathBuf)> {
    match args {
        [flag, folder, ..] if flag == FLAG => Some((Who::YouTubeMusic, folder.into())),
        [flag, folder, ..] if flag == SPOTIFY_FLAG => Some((Who::Spotify, folder.into())),
        [flag, key, folder, ..] if flag == SERVICE_FLAG => {
            let site = SITES.iter().find(|site| site.key == key)?;
            Some((Who::Service(site), folder.into()))
        }
        _ => None,
    }
}

/// Whether a service's script answered that someone is signed in.
fn worked(message: &str) -> bool {
    let said = serde_json::from_str::<serde_json::Value>(message);
    said.is_ok_and(|said| said["status"] == 200)
}

/// Shows the window and waits for it. `None` if it was closed before signing in.
pub fn ask(profile: &Path) -> Result<Option<Cookies>> {
    let folder = profile.join("sign-in");
    let shown = Command::new(env::current_exe()?)
        .arg(FLAG)
        .arg(&folder)
        .output()
        .context("Couldn’t open the sign-in window")?;
    // Windows may still hold these for a moment; they go next time if so.
    let _ = std::fs::remove_dir_all(&folder);
    Ok(read(&String::from_utf8_lossy(&shown.stdout)))
}

fn read(lines: &str) -> Option<Cookies> {
    let pairs = lines.lines().filter_map(|line| line.split_once('\t'));
    let cookies = Cookies::new(pairs.map(|(name, value)| (name.into(), value.into())));
    cookies.signing_secret()?;
    Some(cookies)
}

/// The cookies as lines, once sign-in reaches YouTube Music.
fn finished(page: &WebView) -> Option<String> {
    if !page.url().ok()?.starts_with(&format!("{MUSIC}/")) {
        return None;
    }
    let cookies = page.cookies_for_url(MUSIC).ok()?;
    let lines: String = cookies
        .iter()
        .map(|cookie| format!("{}\t{}\n", cookie.name(), cookie.value()))
        .collect();
    read(&lines).map(|_| lines)
}

fn page(window: &Window, builder: WebViewBuilder<'_>) -> Result<WebView> {
    #[cfg(target_os = "linux")]
    {
        use dioxus::desktop::{tao::platform::unix::WindowExtUnix, wry::WebViewBuilderExtUnix};
        let inside = window
            .default_vbox()
            .context("The window has no place for the page")?;
        Ok(builder.build_gtk(inside)?)
    }
    #[cfg(not(target_os = "linux"))]
    Ok(builder.build(window)?)
}

/// The sign-in window itself. Ends the process when it closes.
pub fn show(folder: PathBuf, who: Who) -> Result<()> {
    let event_loop = EventLoop::new();
    let (title, start, width) = match who {
        Who::Spotify => (tr("Sign in to Spotify").to_owned(), SPOTIFY_START, 480.0),
        Who::YouTubeMusic => (tr("Sign in to YouTube Music").to_owned(), START, 480.0),
        // Its own site, which has its own way to sign in and needs the room.
        Who::Service(site) => {
            let title = fill("Sign in to {service}", &[("service", &site.name)]);
            (title, site.url, 1000.0)
        }
    };
    let window = WindowBuilder::new()
        .with_title(title)
        .with_inner_size(LogicalSize::new(width, 720.0))
        .build(&event_loop)?;
    let popup: Rc<RefCell<Option<String>>> = Rc::default();
    let popups = popup.clone();
    let mut context = WebContext::new(Some(folder));
    let signed: Rc<Cell<bool>> = Rc::default();
    let builder = WebViewBuilder::new_with_web_context(&mut context)
        // Keeps a service's sign-in where its hidden page will look for it.
        .with_incognito(matches!(who, Who::YouTubeMusic))
        .with_url(start);
    let builder = match who {
        Who::Service(site) => {
            let signed = signed.clone();
            builder
                // Without a handler wry blocks pop-ups. A sign-in in one needs to stay a
                // pop-up, to talk back to its page.
                .with_new_window_req_handler(|_, _| NewWindowResponse::Allow)
                .with_initialization_script(site.script)
                .with_ipc_handler(move |said| {
                    if said.uri().host() == Some(site.host) && worked(said.body()) {
                        signed.set(true);
                    }
                })
        }
        // Keep pop-ups in this window.
        _ => builder.with_new_window_req_handler(move |url, _| {
            *popups.borrow_mut() = Some(url);
            NewWindowResponse::Deny
        }),
    };
    let page = page(&window, builder)?;
    let mut looks = 0u32;
    let mut next = Instant::now() + LOOK;
    event_loop.run(move |event, _, flow| {
        // Kept alive while the event loop runs.
        let _ = (&window, &context);
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *flow = ControlFlow::Exit;
            return;
        }
        if Instant::now() >= next {
            next = Instant::now() + LOOK;
            looks = looks.wrapping_add(1);
            if let Some(url) = popup.take() {
                let _ = page.load_url(&url);
            } else if let Some(lines) = match who {
                Who::Spotify => spotify_finished(&page),
                Who::YouTubeMusic => finished(&page),
                Who::Service(_) => {
                    if looks.is_multiple_of(EVERY) {
                        let _ = page.evaluate_script("window.ciel && window.ciel(0, 'me', {})");
                    }
                    signed.get().then(|| SIGNED_IN.to_owned())
                }
            } {
                let mut out = std::io::stdout();
                let _ = out.write_all(lines.as_bytes()).and_then(|()| out.flush());
                *flow = ControlFlow::Exit;
                return;
            }
        }
        *flow = ControlFlow::WaitUntil(next);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(words: &[&str]) -> Option<(Who, PathBuf)> {
        let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
        asked(&words)
    }

    #[test]
    fn the_arguments_say_whose_sign_in_to_show() {
        assert!(matches!(of(&[FLAG, "f"]), Some((Who::YouTubeMusic, f)) if f == Path::new("f")));
        assert!(matches!(of(&[SPOTIFY_FLAG, "f"]), Some((Who::Spotify, _))));
        let deezer = of(&[SERVICE_FLAG, "deezer", "f"]);
        assert!(
            matches!(deezer, Some((Who::Service(site), f)) if site.key == "deezer" && f == Path::new("f"))
        );
        assert!(of(&[SERVICE_FLAG, "nobody", "f"]).is_none());
        assert!(of(&["--preview-profile=x"]).is_none());
    }

    #[test]
    fn only_a_reply_that_worked_ends_a_sign_in() {
        assert!(worked(r#"{"number":0,"status":200,"body":{"name":""}}"#));
        assert!(!worked(r#"{"number":0,"status":401}"#));
        assert!(!worked(r#"{"ready":true}"#));
        assert!(!worked("not json"));
    }

    #[test]
    fn only_a_finished_sign_in_is_taken() {
        assert!(read("SAPISID\tabc\nSID\tdef\n").is_some());
        assert!(read("SID\tdef\n").is_none());
        assert!(read("").is_none());
    }
}
