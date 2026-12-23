//! Keeps the player and the party in step, as version 2 did: the user's actions are sent
//! to the party (`publish`), and the party's changes move this player (`reconcile`),
//! every 700 ms and on each change.

use std::time::{Duration, Instant};

use ciel_core::{
    model::{Named, Track},
    party::{Client, PartyTrack, State, queue_index},
    player::{Entry, Tier},
};
use serde_json::json;

use crate::player::Player;

const DRIFT_LIMIT_MS: i64 = 1_200;
const DRIFT_STRIKES: u32 = 2;
const DRIFT_COOLDOWN: Duration = Duration::from_secs(6);
const PAUSED_TOLERANCE_MS: i64 = 400;
const ALIGN_TOLERANCE_MS: i64 = 120;
const SEEK_REPORT_FLOOR_MS: i64 = 1_000;
/// After a button press, wait this long for the party to echo it before following the
/// party again.
const INTENT_QUIET: Duration = Duration::from_millis(4_500);
/// After the party moved the player, the time for the player to say it did.
const SETTLE: Duration = Duration::from_millis(400);
const MAX_UPCOMING: usize = 25;

fn to_party(track: &Track, tier: Tier, duration_ms: Option<u64>) -> PartyTrack {
    PartyTrack {
        video_id: track.video_id.clone(),
        title: track.title.clone(),
        artist: track.artist_line(),
        thumbnail_url: track.thumbnail.clone(),
        duration_ms: duration_ms.or(track.duration_sec.map(|seconds| (seconds * 1000.0) as u64)),
        from_autoplay: tier == Tier::Autoplay,
    }
}

fn from_party(track: &PartyTrack) -> (Track, Tier) {
    let artists = if track.artist.is_empty() {
        vec![]
    } else {
        vec![Named {
            name: track.artist.clone(),
            id: None,
        }]
    };
    let song = Track {
        video_id: track.video_id.clone(),
        title: track.title.clone(),
        artists,
        duration_sec: track.duration_ms.map(|ms| (ms / 1000) as f64),
        thumbnail: track.thumbnail_url.clone(),
        ..Track::default()
    };
    (
        song,
        if track.from_autoplay {
            Tier::Autoplay
        } else {
            Tier::User
        },
    )
}

/// What the player last said about itself.
#[derive(Default)]
pub(super) struct Local {
    pub entries: Vec<Entry>,
    pub at: usize,
    pub loading: bool,
    pub duration: u32,
}

/// The queue before the party, played again on leaving it.
struct Stash {
    entries: Vec<Entry>,
    at: usize,
    position: f64,
    playing: bool,
}

#[derive(Default)]
pub(super) struct Follower {
    quiet_until: Option<Instant>,
    await_playback: i64,
    await_queue: i64,
    aligned_seq: i64,
    anchor: (i64, i64, String, bool),
    loading: Option<String>,
    strikes: u32,
    cooldown_until: Option<Instant>,
    settled_at: Option<Instant>,
    code: Option<String>,
    stash: Option<Stash>,
}

/// Where this player is: the song, the ms, and whether it moves.
fn heard(player: &Player) -> Option<(String, i64, bool)> {
    player
        .clock
        .now()
        .map(|(id, seconds, playing)| (id, (seconds * 1000.0) as i64, playing))
}

impl Follower {
    /// A button was pressed: say so to the party in a moment, and don't follow it meanwhile.
    // shortcut: in a locked party a member's own pause is undone too, where version 2
    // keeps it; keep it if members ask.
    pub fn intent(&mut self, state: &State) -> bool {
        if state.code.is_none() || state.locked() {
            return false;
        }
        self.quiet_until = Some(Instant::now() + INTENT_QUIET);
        (self.await_playback, self.await_queue) = (i64::MAX, i64::MAX);
        true
    }

    pub fn publish(&mut self, client: &Client, player: &Player, local: &Local) {
        let state = client.state();
        let Some(entry) = local.entries.get(local.at) else {
            return;
        };
        if state.code.is_none() {
            return;
        }
        let duration = (local.duration > 0).then(|| u64::from(local.duration) * 1000);
        let track = to_party(&entry.track, entry.tier, duration);
        let here = heard(player).filter(|(id, ..)| *id == track.video_id);
        let (position, playing) =
            here.map_or((0, true), |(_, ms, playing)| (ms, playing || local.loading));
        let upcoming = local.entries[local.at + 1..]
            .iter()
            .filter(|entry| entry.tier != Tier::Context);
        let items: Vec<PartyTrack> = local.entries[..=local.at]
            .iter()
            .map(|entry| to_party(&entry.track, entry.tier, None))
            .chain(
                upcoming
                    .take(MAX_UPCOMING)
                    .map(|entry| to_party(&entry.track, entry.tier, None)),
            )
            .collect();
        let (mut playback_controls, mut queue_controls) = (0, 0);
        let ids = |list: &[PartyTrack]| list.iter().map(|t| t.video_id.clone()).collect::<Vec<_>>();
        if ids(&items) != ids(&state.queue.items) {
            // shortcut: a moved song sends the whole queue where version 2 sends one
            // queueMove; both land the same.
            client.control(
                "setQueue",
                json!({ "queue": items, "queueIndex": local.at }),
            );
            queue_controls += 1;
        }
        let same_song = state
            .playback
            .track
            .as_ref()
            .is_some_and(|party| party.video_id == track.video_id);
        if !same_song {
            client.control(
                "setTrack",
                json!({ "track": track, "positionMs": position, "isPlaying": playing }),
            );
            playback_controls += 1;
        } else if state.playback.is_playing != playing {
            client.control(
                if playing { "play" } else { "pause" },
                json!({ "positionMs": position }),
            );
            playback_controls += 1;
        } else if client
            .position()
            .is_none_or(|party| (position - party).abs() > SEEK_REPORT_FLOOR_MS)
        {
            client.control("seek", json!({ "positionMs": position }));
            playback_controls += 1;
        }
        self.await_playback = state.playback.seq + playback_controls;
        self.await_queue = state.queue.seq + queue_controls;
        if playback_controls + queue_controls == 0 {
            self.quiet_until = None;
        }
    }

    /// Entering and leaving: the queue before the party comes back after it.
    fn crossed(&mut self, state: &State, player: &Player, local: &Local) {
        if state.code == self.code {
            return;
        }
        let entered = self.code.is_none();
        self.code = state.code.clone();
        if entered {
            let (position, playing) = heard(player).map_or((0.0, false), |(_, ms, playing)| {
                (ms as f64 / 1000.0, playing)
            });
            self.stash = (!local.entries.is_empty()).then(|| Stash {
                entries: local.entries.clone(),
                at: local.at,
                position,
                playing,
            });
            return;
        }
        let stash = self.stash.take();
        *self = Self::default();
        if state.code.is_some() {
            // From one party straight into another: the queue from before both is kept.
            (self.code, self.stash) = (state.code.clone(), stash);
            return;
        }
        let Some(stash) = stash else { return };
        let tracks: Vec<(Track, Tier)> = stash
            .entries
            .into_iter()
            .map(|entry| (entry.track, entry.tier))
            .collect();
        let (at, position, playing) = (stash.at, stash.position, stash.playing);
        player.quietly(|player| {
            player.edit(move |queue, _| queue.set_party(tracks, at));
            player.seek(position);
            player.set_playing(playing);
        });
    }

    pub fn reconcile(&mut self, client: &Client, player: &Player, local: &Local) {
        let state = client.state();
        self.crossed(&state, player, local);
        if state.code.is_none() {
            return;
        }
        let now = Instant::now();
        if state.playback.seq >= self.await_playback && state.queue.seq >= self.await_queue {
            self.quiet_until = None;
        }
        let waiting = |until: Option<Instant>| until.is_some_and(|until| now < until);
        if waiting(self.quiet_until) || self.settled_at.is_some_and(|at| now < at + SETTLE) {
            return;
        }
        let target = &state.playback;
        let Some(track) = &target.track else {
            // A new party with nothing playing: the host's song starts it.
            if state.you.as_ref().is_some_and(|you| you.is_host) && !local.entries.is_empty() {
                self.publish(client, player, local);
            }
            return;
        };
        let current = local
            .entries
            .get(local.at)
            .map(|entry| entry.track.video_id.as_str());
        if current != Some(track.video_id.as_str()) {
            return self.load(&state, track, player);
        }
        if self.loading.as_deref() == Some(track.video_id.as_str()) && local.loading {
            return;
        }
        self.loading = None;
        self.follow_queue(&state, track, player, local);
        let Some((_, position, playing)) = heard(player).filter(|(id, ..)| *id == track.video_id)
        else {
            return;
        };
        if !target.is_playing {
            if playing {
                self.act(player, |player| player.set_playing(false));
            }
            if (position - target.position_ms).abs() > PAUSED_TOLERANCE_MS {
                let to = target.position_ms as f64 / 1000.0;
                self.act(player, |player| player.seek(to));
            }
            return;
        }
        let Some(want) = client.position().filter(|_| state.clock_synced) else {
            return;
        };
        if !playing {
            if client.wait_to_start() > 0 {
                return;
            }
            self.act(player, |player| {
                player.seek(want as f64 / 1000.0);
                player.set_playing(true);
            });
            self.aligned_seq = target.seq;
            return;
        }
        let drift = position - want;
        if target.seq != self.aligned_seq {
            let anchor = (
                target.anchor_ms,
                target.position_ms,
                track.video_id.clone(),
                target.is_playing,
            );
            let moved = anchor != self.anchor;
            (self.aligned_seq, self.anchor) = (target.seq, anchor);
            if moved && drift.abs() > ALIGN_TOLERANCE_MS {
                return self.act(player, |player| player.seek(want as f64 / 1000.0));
            }
        }
        if drift.abs() <= DRIFT_LIMIT_MS {
            self.strikes = 0;
            return;
        }
        if waiting(self.cooldown_until) {
            return;
        }
        self.strikes += 1;
        if self.strikes >= DRIFT_STRIKES {
            (self.strikes, self.cooldown_until) = (0, Some(now + DRIFT_COOLDOWN));
            self.act(player, |player| player.seek(want as f64 / 1000.0));
        }
    }

    /// Whether the party just moved the player, so a change seen now came from the party.
    pub fn acted_lately(&self) -> bool {
        self.settled_at
            .is_some_and(|at| at.elapsed() < Duration::from_secs(1))
    }

    fn act(&mut self, player: &Player, act: impl FnOnce(&Player)) {
        self.settled_at = Some(Instant::now());
        player.quietly(act);
    }

    fn load(&mut self, state: &State, track: &PartyTrack, player: &Player) {
        if self.loading.as_deref() == Some(track.video_id.as_str()) {
            return;
        }
        self.loading = Some(track.video_id.clone());
        let at = queue_index(&state.queue, &state.playback, &track.video_id);
        let items = at.map_or_else(|| vec![track.clone()], |_| state.queue.items.clone());
        let tracks: Vec<(Track, Tier)> = items.iter().map(from_party).collect();
        let at = at.unwrap_or(0);
        self.act(player, |player| {
            player.edit(move |queue, _| queue.set_party(tracks, at))
        });
    }

    fn follow_queue(&mut self, state: &State, track: &PartyTrack, player: &Player, local: &Local) {
        let Some(at) = queue_index(&state.queue, &state.playback, &track.video_id) else {
            return;
        };
        let wanted: Vec<&PartyTrack> = state.queue.items[at + 1..]
            .iter()
            .take(MAX_UPCOMING)
            .collect();
        let ours = local.entries.get(local.at + 1..).unwrap_or_default();
        let same = ours.len() == wanted.len()
            && ours
                .iter()
                .zip(&wanted)
                .all(|(entry, party)| entry.track.video_id == party.video_id);
        if !same {
            let tracks: Vec<(Track, Tier)> = wanted.into_iter().map(from_party).collect();
            self.act(player, |player| {
                player.edit(move |queue, _| queue.set_upcoming(tracks))
            });
        }
    }
}
