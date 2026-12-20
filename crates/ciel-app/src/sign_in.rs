//! A window with a service's own sign-in page. Ciel never sees what is typed there. Of
//! Google's, it gets the cookies YouTube Music leaves once it worked.

use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use anyhow::Result;
use ciel_core::youtube::{Cookies, MUSIC};
use slint::{
    CloseRequestResponse, ComponentHandle, Timer, TimerMode, winit_030::WinitWindowAccessor,
};
use wry::{
    NewWindowResponse, Rect, WebContext, WebView, WebViewBuilder,
    dpi::{LogicalPosition, LogicalSize},
};

use crate::SignIn;

const START: &str = "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F";
const LOOK: Duration = Duration::from_millis(500);

/// Whose page it is, and how to tell that it worked.
pub struct Service<T> {
    pub start: &'static str,
    /// Whether the page forgets everything when it closes.
    pub private: bool,
    /// `None` while the person is still signing in.
    pub finished: fn(&WebView) -> Option<T>,
}

pub const GOOGLE: Service<Cookies> = Service {
    start: START,
    private: true,
    finished,
};

/// Open for as long as this is kept.
pub struct SignInWindow {
    window: SignIn,
    _timer: Timer,
}

impl SignInWindow {
    pub fn open<T: 'static>(
        service: Service<T>,
        folder: PathBuf,
        done: impl Fn(T) + 'static,
    ) -> Result<Self> {
        let window = SignIn::new()?;
        window.show()?;
        let page: Rc<RefCell<Option<WebView>>> = Rc::default();
        let closing = page.clone();
        window.window().on_close_requested(move || {
            closing.take();
            CloseRequestResponse::HideWindow
        });
        let popup: Rc<RefCell<Option<String>>> = Rc::default();

        let (handle, showing, popups) = (window.clone_strong(), page.clone(), popup.clone());
        slint::spawn_local(async move {
            let opened = async {
                let parent = handle.window().winit_window().await?;
                let mut context = WebContext::new(Some(folder));
                let size = handle.window().size();
                let size = size.to_logical(handle.window().scale_factor());
                let page = WebViewBuilder::new_with_web_context(&mut context)
                    .with_incognito(service.private)
                    .with_bounds(Rect {
                        position: LogicalPosition::new(0, 0).into(),
                        size: LogicalSize::new(size.width, size.height).into(),
                    })
                    .with_url(service.start)
                    // Pop-ups stay in this window, as they do in 2.x.
                    .with_new_window_req_handler(move |url, _| {
                        *popups.borrow_mut() = Some(url);
                        NewWindowResponse::Deny
                    })
                    .build_as_child(&*parent)?;
                *showing.borrow_mut() = Some(page);
                anyhow::Ok(())
            };
            if let Err(problem) = opened.await {
                eprintln!("sign-in: {problem:#}");
                let _ = handle.hide();
            }
        })?;

        let timer = Timer::default();
        timer.start(TimerMode::Repeated, LOOK, move || {
            let Ok(page) = page.try_borrow() else { return };
            let Some(page) = &*page else { return };
            if let Some(url) = popup.take() {
                let _ = page.load_url(&url);
            } else if let Some(found) = (service.finished)(page) {
                done(found);
            }
        });
        Ok(Self {
            window,
            _timer: timer,
        })
    }

    pub fn close(self) {
        let _ = self.window.hide();
    }
}

/// Where the page keeps its own files. Windows holds on to them until Ciel closes, so
/// what is left from last time goes when Ciel starts.
pub fn empty_folder(profile: &Path) -> PathBuf {
    let folder = profile.join("sign-in");
    let _ = fs::remove_dir_all(&folder);
    folder
}

fn finished(page: &WebView) -> Option<Cookies> {
    if !page.url().ok()?.starts_with(&format!("{MUSIC}/")) {
        return None;
    }
    let cookies = page.cookies_for_url(MUSIC).ok()?;
    let pair = |cookie: &wry::cookie::Cookie| (cookie.name().into(), cookie.value().into());
    let cookies = Cookies::new(cookies.iter().map(pair));
    cookies.signing_secret()?;
    Some(cookies)
}
