//! One request after another to the providers. They race each other, so nobody gets a
//! second try.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock, PoisonError},
    time::Duration,
};

use serde::de::DeserializeOwned;
use ureq::Agent;
use url::Url;

use crate::youtube::USER_AGENT;

const PATIENCE: Duration = Duration::from_secs(15);

type Page = Arc<OnceLock<Option<String>>>;

pub struct Web {
    agent: Agent,
    /// Two providers point at the same files, which then only need fetching once.
    files: Mutex<HashMap<String, Page>>,
}

impl Web {
    pub fn new() -> Self {
        let agent = Agent::config_builder().user_agent(USER_AGENT);
        Self {
            agent: agent.timeout_global(Some(PATIENCE)).build().into(),
            files: Mutex::default(),
        }
    }

    pub fn text(&self, url: &str) -> Option<String> {
        let request = self.agent.get(url).header("Accept", "*/*");
        request.call().ok()?.body_mut().read_to_string().ok()
    }

    pub fn file(&self, url: &str) -> Option<String> {
        let mut files = self.files.lock().unwrap_or_else(PoisonError::into_inner);
        let file = files.entry(url.to_owned()).or_default().clone();
        drop(files);
        file.get_or_init(|| self.text(url)).clone()
    }

    pub fn json<T: DeserializeOwned>(&self, url: &str, asked: &[(&str, &str)]) -> Option<T> {
        serde_json::from_str(&self.text(&address(url, asked)?)?).ok()
    }
}

/// The address with what is asked, leaving out what nobody knows.
pub fn address(url: &str, asked: &[(&str, &str)]) -> Option<String> {
    let asked = asked.iter().filter(|(_, value)| !value.is_empty());
    Some(Url::parse_with_params(url, asked).ok()?.into())
}
