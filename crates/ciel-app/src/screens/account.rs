//! The account menu: signing in and out, and choosing a channel.

use std::sync::{Arc, Mutex, PoisonError};

use ciel_core::{
    player::ANONYMOUS,
    youtube::{self, Channel, YouTube},
};
use slint::ComponentHandle;

use super::{Screen, list, tell};
use crate::{Account, App, Icons, MenuRow, Pages};

const SETTINGS: &str = "/settings";

/// The channels the menu's rows stand for.
type Channels = Arc<Mutex<Vec<Channel>>>;

pub fn join(app: &App, screen: &Screen) {
    let channels = Channels::default();
    // Known at once, since Home asks before YouTube has answered.
    show(app, &[], "", screen.online.account() != ANONYMOUS);
    refresh(screen, &channels);

    #[cfg(any(windows, target_os = "macos"))]
    let sign_in = sign_in(screen, &channels);
    #[cfg(not(any(windows, target_os = "macos")))]
    let sign_in = {
        let window = screen.window.clone();
        move || {
            let problem = anyhow::anyhow!("Signing in works on Windows and macOS only so far.");
            tell(&window.unwrap(), Err(problem));
        }
    };
    let screen = screen.clone();
    app.global::<Account>().on_picked(move |id| {
        let app = screen.window.unwrap();
        match id.as_str() {
            "settings" => app.global::<Pages>().invoke_open(SETTINGS.into()),
            "sign-in" => sign_in(),
            "sign-out" => {
                tell(&app, screen.online.sign_out());
                screen.player.account_changed();
                refresh(&screen, &channels);
                app.global::<Account>().set_signed_in(false);
                app.global::<Pages>().invoke_load_home();
            }
            id => choose(&app, &screen, &channels, id),
        }
    });
}

fn choose(app: &App, screen: &Screen, channels: &Channels, id: &str) {
    let known = channels.lock().unwrap_or_else(PoisonError::into_inner);
    let channel = known.iter().find(|channel| channel.id == id).cloned();
    drop(known);
    if let (Some(channel), Some(cookies)) = (channel, screen.online.cookies()) {
        tell(app, screen.online.sign_in(cookies, &channel));
        screen.player.account_changed();
        refresh(screen, channels);
        app.global::<Pages>().invoke_load_home();
    }
}

/// Asks who is signed in, then shows them in the sidebar and its menu.
fn refresh(screen: &Screen, channels: &Channels) {
    let (online, channels) = (screen.online.clone(), channels.clone());
    let chosen = online.account();
    let find = move |youtube: &YouTube| match youtube.cookies() {
        // Still signed in when YouTube won’t say as whom.
        Some(cookies) => {
            let found = online.accounts(&cookies).map(|found| found.list);
            Ok((found.unwrap_or_else(unknown), true))
        }
        None => Ok((Vec::new(), false)),
    };
    screen.ask(find, move |app, found| {
        let was = app.global::<Account>().get_signed_in();
        let (accounts, signed_in) = found.unwrap_or_else(|problem| (unknown(problem), was));
        show(app, &accounts, &chosen, signed_in);
        let all = accounts.into_iter().flat_map(|account| account.channels);
        *channels.lock().unwrap_or_else(PoisonError::into_inner) = all.collect();
    });
}

fn unknown(problem: anyhow::Error) -> Vec<youtube::Account> {
    eprintln!("account: {problem:#}");
    Vec::new()
}

fn show(app: &App, accounts: &[youtube::Account], chosen: &str, signed_in: bool) {
    let (account, icons) = (app.global::<Account>(), app.global::<Icons>());
    let mut channels = accounts.iter().flat_map(|account| &account.channels);
    let channel = channels.find(|channel| channel.id == chosen);
    let picture = channel.and_then(|channel| channel.picture.as_deref());
    account.set_name(channel.map_or("", |channel| &channel.name).into());
    account.set_picture(picture.unwrap_or_default().into());
    account.set_signed_in(signed_in);

    let row = |id: &str, text: &str| MenuRow {
        id: id.into(),
        text: text.into(),
        ..MenuRow::default()
    };
    let line = || MenuRow {
        kind: "line".into(),
        ..MenuRow::default()
    };
    let mut rows = vec![
        MenuRow {
            icon: icons.get_settings(),
            ..row("settings", "Settings")
        },
        line(),
    ];
    if !signed_in {
        rows.push(MenuRow {
            icon: icons.get_sign_in(),
            trailing: "↗".into(),
            ..row("sign-in", "Sign in with Google")
        });
    }
    for account in accounts {
        rows.push(MenuRow {
            kind: "heading".into(),
            ..row("", account.email.as_ref().unwrap_or(&account.name))
        });
        rows.extend(account.channels.iter().map(|channel| {
            MenuRow {
                picture: channel.picture.as_deref().unwrap_or_default().into(),
                checked: channel.id == chosen,
                trailing: channel
                    .login
                    .page_id
                    .as_ref()
                    .map_or("", |_| "Brand")
                    .into(),
                ..row(&channel.id, &channel.name)
            }
        }));
    }
    if signed_in {
        rows.push(line());
        rows.push(MenuRow {
            danger: true,
            ..row("sign-out", "Disconnect from Ciel")
        });
    }
    account.set_menu(list(rows));
}

#[cfg(any(windows, target_os = "macos"))]
fn sign_in(screen: &Screen, channels: &Channels) -> impl Fn() + 'static {
    use std::{cell::RefCell, rc::Rc};

    use crate::{
        Toast,
        sign_in::{GOOGLE, SignInWindow, empty_folder},
    };

    let open: Rc<RefCell<Option<SignInWindow>>> = Rc::default();
    let folder = empty_folder(screen.online.profile());
    let (screen, channels) = (screen.clone(), channels.clone());
    move || {
        let (here, asks, lists) = (open.clone(), screen.clone(), channels.clone());
        let opened = SignInWindow::open(GOOGLE, folder.clone(), move |cookies| {
            // Later, since this window's own timer is running right now.
            let Some(sign_in) = here.take() else { return };
            let _ = slint::spawn_local(async move { sign_in.close() });
            let app = asks.window.unwrap();
            app.global::<Toast>().invoke_say("Signing in…".into());
            let (online, screen, channels) = (asks.online.clone(), asks.clone(), lists.clone());
            asks.ask(
                move |_| online.sign_in_first(cookies),
                move |app, done| {
                    app.global::<Account>().set_signed_in(done.is_ok());
                    tell(app, done);
                    screen.player.account_changed();
                    refresh(&screen, &channels);
                    // What Home offers depends on who is asking.
                    app.global::<Pages>().invoke_load_home();
                },
            );
        });
        match opened {
            Ok(sign_in) => drop(open.replace(Some(sign_in))),
            problem => tell(&screen.window.unwrap(), problem.map(drop)),
        }
    }
}
