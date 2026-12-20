//! Listen Together: the page, and the party kept beside the player.

mod follow;

use std::{
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    thread,
    time::{Duration, Instant},
};

use ciel_core::{
    party::{Client, Connection, Identity, PartyError, State, invite, read_invite, user_id},
    player::ANONYMOUS,
    presence,
};
use serde_json::json;
use slint::{ComponentHandle, ModelRc, VecModel, Weak};

use self::follow::{Follower, Local};
use super::Screen;
use crate::{
    Account, App, Party as Page, PartyMember, Toast,
    player::{Player, Shown},
};

/// A button's change goes to the party this long after, once the player has made it.
const PUBLISH_AFTER: Duration = Duration::from_millis(300);
const TICK: Duration = Duration::from_millis(100);
const RECONCILE_EVERY: u32 = 7;

#[derive(Clone)]
pub struct Party {
    pub client: Client,
    follower: Arc<Mutex<Follower>>,
    local: Arc<Mutex<Local>>,
    publish_at: Arc<Mutex<Option<Instant>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Party {
    pub fn new(app: &App) -> Self {
        let window = app.as_weak();
        let shown: Arc<OnceLock<Client>> = Arc::default();
        let client = Client::new({
            let shown = shown.clone();
            move || {
                if let Some(client) = shown.get() {
                    show(&window, client.state());
                }
            }
        });
        let _ = shown.set(client.clone());
        Self {
            client,
            follower: Arc::default(),
            local: Arc::default(),
            publish_at: Arc::default(),
        }
    }

    fn soon(&self) {
        *lock(&self.publish_at) = Some(Instant::now() + PUBLISH_AFTER);
    }

    /// What the player says, kept for the party; called on the player's thread.
    pub fn look(&self, shown: &Shown) {
        let mut local = lock(&self.local);
        match shown {
            Shown::Now(now) => (local.loading, local.duration) = (now.loading, now.duration),
            Shown::Queue(entries, at) => {
                (local.entries, local.at) = (entries.clone(), *at);
                drop(local);
                // A song that ended, or AutoPlay adding: changes no button told the party of.
                let state = self.client.state();
                let mut follower = lock(&self.follower);
                if !follower.acted_lately() && follower.intent(&state) {
                    self.soon();
                }
            }
        }
    }

    /// Follows the party on a thread of its own, every 700 ms.
    pub fn run(&self, player: Arc<Player>) {
        let party = self.clone();
        player.on_intent(move || {
            if lock(&party.follower).intent(&party.client.state()) {
                party.soon();
            }
        });
        let party = self.clone();
        thread::spawn(move || {
            let mut ticks = 0u32;
            loop {
                thread::sleep(TICK);
                ticks += 1;
                let due = lock(&party.publish_at)
                    .take_if(|at| Instant::now() >= *at)
                    .is_some();
                let local = lock(&party.local);
                let mut follower = lock(&party.follower);
                if due {
                    follower.publish(&party.client, &player, &local);
                }
                if ticks.is_multiple_of(RECONCILE_EVERY) {
                    follower.reconcile(&party.client, &player, &local);
                }
            }
        });
    }
}

fn show(window: &Weak<App>, state: State) {
    ciel_core::choices::set(&ciel_core::choices::IN_PARTY, state.code.is_some());
    let _ = window.upgrade_in_event_loop(move |app| {
        let page = app.global::<Page>();
        let code = state.code.clone().unwrap_or_default();
        page.set_invite(
            if code.is_empty() {
                String::new()
            } else {
                invite(&code, state.server.as_deref())
            }
            .into(),
        );
        page.set_code(code.into());
        page.set_connection(
            match state.connection {
                Connection::Offline => "",
                Connection::Connecting => "connecting",
                Connection::Live => "live",
            }
            .into(),
        );
        page.set_host(state.you.as_ref().is_some_and(|you| you.is_host));
        page.set_host_only(state.host_only_control);
        page.set_max_members(state.max_members as i32);
        page.set_problem(state.error.clone().unwrap_or_default().into());
        let members: Vec<PartyMember> = state
            .members
            .iter()
            .map(|member| PartyMember {
                id: member.member_id.clone().into(),
                name: member.display_name.clone().into(),
                picture: member.avatar_url.clone().unwrap_or_default().into(),
                host: member.is_host,
                connected: member.connected,
            })
            .collect();
        page.set_members(ModelRc::new(VecModel::from(members)));
    });
}

/// Who joins, as 2.x makes it: a hash of the YouTube login and channel, never either.
fn identity(app: &App, screen: &Screen) -> Result<Identity, PartyError> {
    let channel = screen.online.account();
    let account = app.global::<Account>();
    if channel == ANONYMOUS || !account.get_signed_in() {
        return Err(PartyError {
            code: "not_signed_in".into(),
            message: "Sign in to YouTube Music to listen together.".into(),
        });
    }
    let user_id = user_id(&channel);
    let mut store = screen.online.store();
    let kept = store
        .settings
        .get("partyDeviceId")
        .and_then(|id| id.as_str().map(str::to_owned));
    let device_id = kept.unwrap_or_else(|| {
        let id = presence::new_id();
        store.settings.set("partyDeviceId", json!(id));
        id
    });
    let picture = account.get_picture().to_string();
    Ok(Identity {
        user_id,
        device_id,
        display_name: account.get_name().to_string(),
        avatar_url: picture.starts_with("http").then_some(picture),
    })
}

/// Starts or joins on a thread, since the server can take a moment.
fn enter(
    app: &App,
    screen: &Screen,
    enter: impl FnOnce(&Client, &Identity) -> Result<String, PartyError> + Send + 'static,
) {
    let page = app.global::<Page>();
    let me = match identity(app, screen) {
        Ok(me) => me,
        Err(problem) => return app.global::<Toast>().invoke_say(problem.message.into()),
    };
    page.set_busy(true);
    let (client, window) = (screen.party.client.clone(), app.as_weak());
    thread::spawn(move || {
        let done = enter(&client, &me);
        let _ = window.upgrade_in_event_loop(move |app| {
            app.global::<Page>().set_busy(false);
            if let Err(problem) = done {
                app.global::<Toast>().invoke_say(problem.message.into());
            }
        });
    });
}

pub fn join(app: &App, screen: &Screen) {
    let page = app.global::<Page>();
    let (window, party) = (app.as_weak(), screen.clone());
    page.on_start(move || {
        let Some(app) = window.upgrade() else { return };
        let autoplay = app.global::<crate::Music>().get_now().autoplay;
        enter(&app, &party, move |client, me| client.create(me, autoplay));
    });
    let (window, party) = (app.as_weak(), screen.clone());
    page.on_join(move |typed| {
        let Some(app) = window.upgrade() else { return };
        let typed = typed.to_string();
        let (code, server) = read_invite(&typed).unwrap_or((typed, None));
        enter(&app, &party, move |client, me| {
            client.join(&code, server.as_deref(), me)
        });
    });
    let client = screen.party.client.clone();
    page.on_leave(move || client.leave());
    let client = screen.party.client.clone();
    page.on_host_only_changed(move |on| {
        client.control("setHostOnlyControl", json!({ "enabled": on }))
    });
    let client = screen.party.client.clone();
    page.on_kick(move |id| client.control("kick", json!({ "memberId": id.as_str() })));
}
