//! Requests to add-on servers: with Ciel's verification when needed, and through a paired
//! phone when this computer gets no answer.

use anyhow::{Result, anyhow, bail};
use serde_json::Value;
use ureq::{http::Response, http::header::WWW_AUTHENTICATE};
use url::Url;

use super::Addons;

/// Fetches an add-on address through a paired phone: status and body, if a phone could.
pub type Relay = Box<dyn Fn(&str) -> Option<(u16, String)> + Send + Sync>;
pub static RELAY: std::sync::OnceLock<Relay> = std::sync::OnceLock::new();

/// The signature service, which any relaying phone may be asked to fetch.
const SIGNATURES: &str = "signature.ciel.party";

impl Addons {
    /// Error messages never include the address, which may contain a token.
    pub(super) fn ask(&self, address: &Url) -> Result<Value> {
        let (status, body) = self.fetch(address, false)?;
        match status {
            200..=299 => serde_json::from_str(&body)
                .map_err(|_| anyhow!("The addon sent something unreadable")),
            401 | 403 => bail!("This addon asks for a sign-in, which Ciel can’t give it"),
            404 => bail!("The addon has nothing at that address"),
            429 => bail!("The addon is busy. Try again in a moment"),
            status => bail!("The addon answered with error {status}"),
        }
    }

    /// One request, returning status and text. `verified` sends Ciel's headers at once;
    /// otherwise they are sent only when the server asks.
    pub fn fetch(&self, address: &Url, verified: bool) -> Result<(u16, String)> {
        let answer = self.direct(address, verified);
        let refused = answer.as_ref().map_or(true, |(status, _)| {
            matches!(status, 401 | 403 | 429 | 500..)
        });
        // A paired phone may be able to fetch what this computer could not.
        if refused
            && let Some(relayed @ (200..=299, _)) =
                RELAY.get().and_then(|relay| relay(address.as_str()))
        {
            return Ok(relayed);
        }
        answer
    }

    fn direct(&self, address: &Url, mut verified: bool) -> Result<(u16, String)> {
        let mut tries = 0;
        loop {
            let mut request = self
                .agent
                .get(address.as_str())
                .header("Accept", "application/json");
            if verified {
                for (name, value) in self.verify.headers(address)? {
                    request = request.header(name, value);
                }
                // Following a redirect would send the headers to another server.
                request = request.config().max_redirects(0).build();
            }
            let mut answer = request
                .call()
                .map_err(|_| anyhow!("The addon didn’t answer"))?;
            let status = answer.status().as_u16();
            if status == 401
                && let Some(why) = challenge(&answer)
            {
                let stale = matches!(&*why, "expired" | "invalid_token" | "stale_proof");
                if tries == 2 || (verified && !stale) {
                    bail!("This addon didn’t accept Ciel’s verification");
                }
                if verified {
                    self.verify.expire();
                }
                (verified, tries) = (true, tries + 1);
                continue;
            }
            let body = answer.body_mut().read_to_string();
            let body = body.map_err(|_| anyhow!("The addon sent something unreadable"))?;
            return Ok((status, body));
        }
    }
}

/// The error in a `WWW-Authenticate: Ciel` reply; empty the first time.
fn challenge(answer: &Response<ureq::Body>) -> Option<String> {
    let header = answer
        .headers()
        .get(WWW_AUTHENTICATE)?
        .to_str()
        .ok()?
        .trim();
    let scheme = header.get(..4)?;
    scheme.eq_ignore_ascii_case("ciel").then(|| {
        let after = header.split_once("error=\"").map(|(_, rest)| rest);
        let why = after.and_then(|rest| rest.split('"').next());
        why.unwrap_or_default().to_owned()
    })
}

/// Only the phone's own add-on addresses are sent to the phone.
pub fn relayed_by(address: &str, base: &str) -> bool {
    let (Ok(url), Ok(root)) = (Url::parse(address), Url::parse(base)) else {
        return false;
    };
    if url.scheme() != "https"
        || url.origin() != root.origin()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return false;
    }
    let pairs: Vec<(String, String)> = url.query_pairs().into_owned().collect();
    if !root
        .query_pairs()
        .into_owned()
        .all(|pair| pairs.contains(&pair))
    {
        return false;
    }
    let prefix = root.path().trim_end_matches('/');
    if url.host_str() == Some(SIGNATURES) && prefix.is_empty() {
        return matches!(url.path(), "/v1/health" | "/v1/signatures");
    }
    let Some(rest) = url
        .path()
        .strip_prefix(prefix)
        .and_then(|r| r.strip_prefix('/'))
    else {
        return false;
    };
    rest == "manifest.json"
        || rest == "search"
        || rest
            .strip_prefix("stream/")
            .is_some_and(|id| !id.is_empty() && !id.contains('/'))
}
