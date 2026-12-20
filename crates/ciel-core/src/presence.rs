//! Telling the Ciel server this app is open, so it can count the desktop app beside the
//! phone and the web player (`GET /api/stats/live`), as Presence.kt and Ciel Desktop's
//! `livePresence.ts` do. Only a random id for this install and "pc" are sent, never
//! anything about the listener or what they play.

use std::time::Duration;

use anyhow::Result;
use serde_json::{Value, json};
use ureq::Agent;

/// Listen Together's server, which counts the apps too.
pub const SERVER: &str = "https://listen.ciel.party";
const DEFAULT_EVERY: u64 = 300;
const PATIENCE: Duration = Duration::from_secs(15);

/// A fresh id for this install, in the shape of a random UUID.
pub fn new_id() -> String {
    let mut id = fastrand::u128(..);
    // version 4, variant 10
    id = id & !(0xf << 76) | 4 << 76;
    id = id & !(0x3 << 62) | 0x2 << 62;
    let hex = format!("{id:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

/// Says this app is open, or closing; the answer is how long to wait before the next
/// ping, kept between a minute and an hour and spread by a tenth either way, so a
/// release that opens many apps at once doesn't ping all together.
pub fn ping(id: &str, open: bool) -> Result<Duration> {
    // Closing doesn't keep Ciel from quitting: if it's lost, the server forgets this app soon.
    let patience = if open {
        PATIENCE
    } else {
        Duration::from_secs(2)
    };
    let agent: Agent = Agent::config_builder()
        .timeout_global(Some(patience))
        .build()
        .into();
    let reply: Value = agent
        .post(format!("{SERVER}/api/presence"))
        .send_json(json!({ "id": id, "platform": "pc", "open": open }))?
        .body_mut()
        .read_json()?;
    let every = reply["intervalSec"]
        .as_u64()
        .unwrap_or(DEFAULT_EVERY)
        .clamp(60, 3600);

    Ok(Duration::from_secs(every * fastrand::u64(90..=110) / 100))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_looks_like_a_random_uuid_and_is_new_each_time() {
        let id = new_id();
        assert_eq!(id.len(), 36);
        assert_eq!(&id[14..15], "4");
        assert!("89ab".contains(&id[19..20]), "{id}");
        assert_ne!(id, new_id());
    }
}
