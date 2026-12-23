//! Tells the Ciel server this app is open, so it can count desktop users alongside phone
//! and web. Only a random install id and "pc" are sent, never anything about the user or
//! their music.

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

/// Reports the app as open or closing. The reply is how long to wait before the next
/// ping: between a minute and an hour, varied by 10% so many apps do not ping at once. If
/// the closing report is lost, the server forgets the app soon.
pub fn ping(id: &str, open: bool) -> Result<Duration> {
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
