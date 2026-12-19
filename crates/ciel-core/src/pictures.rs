//! Covers and other pictures from the internet.

use std::time::Duration;

use anyhow::Result;
use regex::Regex;
use ureq::Agent;

use crate::youtube::USER_AGENT;

const PATIENCE: Duration = Duration::from_secs(20);
/// Google draws its pictures at any width. These few are enough, and repeat often.
const WIDTHS: [u32; 5] = [60, 120, 226, 544, 1200];

#[derive(Clone)]
pub struct Pictures {
    agent: Agent,
}

impl Default for Pictures {
    fn default() -> Self {
        let config = Agent::config_builder()
            .user_agent(USER_AGENT)
            .timeout_global(Some(PATIENCE));
        Self {
            agent: config.build().into(),
        }
    }
}

impl Pictures {
    /// The picture's file, as it was sent.
    pub fn load(&self, address: &str) -> Result<Vec<u8>> {
        Ok(self.agent.get(address).call()?.body_mut().read_to_vec()?)
    }
}

/// The address of a copy about `pixels` wide, where Google offers one.
pub fn sized(address: &str, pixels: u32) -> String {
    let host = address.split('/').nth(2).unwrap_or_default();
    let google = ["googleusercontent.com", "ggpht.com"];
    if !google.iter().any(|name| host.ends_with(name)) {
        return address.to_owned();
    }
    let widest = WIDTHS[WIDTHS.len() - 1];
    let width = WIDTHS.into_iter().find(|width| *width >= pixels);
    let width = width.unwrap_or(widest);
    let ending = Regex::new("=[^=/]*$").expect("the pattern is fixed");
    let size = format!("=w{width}-h{width}-l90-rj");
    match ending.is_match(address) {
        true => ending.replace(address, size).into_owned(),
        false => address.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_google_for_the_width_it_needs() {
        let cover = "https://lh3.googleusercontent.com/abc-_=w120-h120-l90-rj";
        let wide = "https://lh3.googleusercontent.com/abc-_=w226-h226-l90-rj";
        assert_eq!(sized(cover, 200), wide);
        assert!(sized(cover, 9000).ends_with("=w1200-h1200-l90-rj"));
        for left_alone in [
            "https://i.ytimg.com/vi/abc/hq720.jpg?sqp=x",
            "https://yt3.ggpht.com/no-ending",
            "https://googleusercontent.com.example.org/a=w60",
            "",
        ] {
            assert_eq!(sized(left_alone, 200), left_alone);
        }
    }
}
