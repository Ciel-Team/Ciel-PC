//! Listen Together: the party kept beside the player.

mod follow;

use std::{
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    thread,
    time::{Duration, Instant},
};

use ciel_core::{
    choices,
    party::{Client, Identity, PartyError, Preview, State, read_invite, user_id},
    player::ANONYMOUS,
    presence,
};
use serde_json::json;
use tokio::sync::watch;

use self::follow::{Follower, Local};
use crate::{
    online::Online,
    player::{Player, Shown},
};

/// A button's change goes to the party this long after, once the player has made it.
const PUBLISH_AFTER: Duration = Duration::from_millis(300);
const TICK: Duration = Duration::from_millis(100);
const RECONCILE_EVERY: u32 = 7;

#[derive(Clone)]
pub struct Party {
    client: Client,
    follower: Arc<Mutex<Follower>>,
    local: Arc<Mutex<Local>>,
    publish_at: Arc<Mutex<Option<Instant>>>,
    state: watch::Receiver<State>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Default for Party {
    fn default() -> Self {
        Self::new()
    }
}

impl Party {
    pub fn new() -> Self {
        let (say, state) = watch::channel(State::default());
        let shown: Arc<OnceLock<Client>> = Arc::default();
        let client = Client::new({
            let shown = shown.clone();
            move || {
                if let Some(client) = shown.get() {
                    let state = client.state();
                    choices::set(&choices::IN_PARTY, state.code.is_some());
                    say.send_replace(state);
                }
            }
        });
        let _ = shown.set(client.clone());
        Self {
            client,
            follower: Arc::default(),
            local: Arc::default(),
            publish_at: Arc::default(),
            state,
        }
    }

    /// The party as it is, and each time it changes.
    pub fn watch(&self) -> watch::Receiver<State> {
        self.state.clone()
    }

    fn soon(&self) {
        *lock(&self.publish_at) = Some(Instant::now() + PUBLISH_AFTER);
    }

    /// What the player says, kept for the party; called on the player's thread.
    pub(crate) fn look(&self, shown: &Shown) {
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
    pub(crate) fn run(&self, player: Arc<Player>) {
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

    /// Who joins, as version 2 makes it: a hash of the YouTube login and channel, never either.
    pub fn identity(
        online: &Online,
        name: String,
        picture: Option<String>,
    ) -> Result<Identity, PartyError> {
        let channel = online.account();
        if channel == ANONYMOUS || online.cookies().is_none() {
            return Err(PartyError {
                code: "not_signed_in".into(),
                message: "Sign in to YouTube Music to listen together.".into(),
            });
        }
        let mut store = online.store();
        let kept = store
            .settings
            .get("partyDeviceId")
            .and_then(|id| id.as_str().map(str::to_owned));
        let device_id = kept.unwrap_or_else(|| {
            let id = presence::new_id();
            store.settings.set("partyDeviceId", json!(id));
            id
        });
        Ok(Identity {
            user_id: user_id(&channel),
            device_id,
            display_name: name,
            avatar_url: picture.filter(|p| p.starts_with("http")),
        })
    }

    /// Starts a party. Asks the server, so call it off the window.
    pub fn create(&self, me: &Identity, autoplay: bool) -> Result<String, PartyError> {
        self.client.create(me, autoplay)
    }

    /// Starts a party on a server of the person's own.
    pub fn create_at(
        &self,
        server: &str,
        me: &Identity,
        autoplay: bool,
    ) -> Result<String, PartyError> {
        self.client.create_at(server, me, autoplay)
    }

    /// Who is in the party behind a code, before joining it.
    pub fn preview(&self, code: &str, server: Option<&str>) -> Result<Preview, PartyError> {
        self.client.preview(code, server)
    }

    pub fn set_autoplay(&self, on: bool) {
        self.client.control("setAutoplay", json!({ "enabled": on }));
    }

    /// Joins by a six-letter code or an invite link.
    pub fn join(&self, typed: &str, me: &Identity) -> Result<String, PartyError> {
        let (code, server) = read_invite(typed).unwrap_or((typed.to_owned(), None));
        self.client.join(&code, server.as_deref(), me)
    }

    pub fn leave(&self) {
        self.client.leave();
    }

    /// Whether only the host may control what plays.
    pub fn set_host_only(&self, on: bool) {
        self.client
            .control("setHostOnlyControl", json!({ "enabled": on }));
    }

    pub fn kick(&self, member: &str) {
        self.client.control("kick", json!({ "memberId": member }));
    }
}
