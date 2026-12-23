//! Signing in: a second Ciel process shows Google's page in a plain window and returns
//! its cookies. Ciel never sees what you type, the page saves nothing to disk, and
//! cookies only travel between these two processes.

use std::{
    cell::RefCell,
    env,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
    time::{Duration, Instant},
};

use crate::i18n::tr;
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
const SIGNED_IN: &str = "signed in\n";

/// Shows Spotify's own sign-in and waits for it. Whether it finished.
pub fn spotify(folder: &Path) -> Result<bool> {
    let shown = Command::new(env::current_exe()?)
        .arg(SPOTIFY_FLAG)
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
pub fn show(folder: PathBuf, spotify: bool) -> Result<()> {
    let event_loop = EventLoop::new();
    let (title, start) = match spotify {
        true => (tr("Sign in to Spotify"), SPOTIFY_START),
        false => (tr("Sign in to YouTube Music"), START),
    };
    let window = WindowBuilder::new()
        .with_title(title)
        .with_inner_size(LogicalSize::new(480.0, 720.0))
        .build(&event_loop)?;
    let popup: Rc<RefCell<Option<String>>> = Rc::default();
    let popups = popup.clone();
    let mut context = WebContext::new(Some(folder));
    let builder = WebViewBuilder::new_with_web_context(&mut context)
        // Keeps Spotify's sign-in where its hidden page will look for it.
        .with_incognito(!spotify)
        .with_url(start)
        // Keep pop-ups in this window.
        .with_new_window_req_handler(move |url, _| {
            *popups.borrow_mut() = Some(url);
            NewWindowResponse::Deny
        });
    let page = page(&window, builder)?;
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
            if let Some(url) = popup.take() {
                let _ = page.load_url(&url);
            } else if let Some(lines) = match spotify {
                true => spotify_finished(&page),
                false => finished(&page),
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

    #[test]
    fn only_a_finished_sign_in_is_taken() {
        assert!(read("SAPISID\tabc\nSID\tdef\n").is_some());
        assert!(read("SID\tdef\n").is_none());
        assert!(read("").is_none());
    }
}
