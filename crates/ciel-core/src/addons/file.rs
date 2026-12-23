//! The sound itself: one file on a server, or the pieces it is sent in.

use anyhow::{Context, Result, anyhow, bail};
use ureq::{Agent, http::Response};

use super::manifest;

/// A song file on a server, read one part at a time.
pub struct File {
    agent: Agent,
    address: String,
    pub bytes: u64,
    /// A song sent in pieces: how to fetch them, and then the assembled file.
    pieces: Option<manifest::Kind>,
    held: Vec<u8>,
}

impl File {
    pub(super) fn open(agent: Agent, address: String) -> Result<Self> {
        let bytes = 0;
        let (pieces, held) = (None, Vec::new());
        let mut file = Self {
            agent,
            address,
            bytes,
            pieces,
            held,
        };
        let answer = file.fetch(0, 1)?;
        let range = answer.headers().get("Content-Range");
        let whole = range.and_then(|range| range.to_str().ok()?.rsplit('/').next()?.parse().ok());
        file.bytes = whole.context("The addon didn’t say how long the song is")?;
        Ok(file)
    }

    pub(super) fn in_pieces(agent: Agent, address: String, kind: manifest::Kind) -> Self {
        Self {
            agent,
            address,
            bytes: 0,
            pieces: Some(kind),
            held: Vec::new(),
        }
    }

    /// Assembles a song sent in pieces, which downloads all of it. Only done when the
    /// copy is played or saved, never just to compare copies. A plain file needs nothing.
    pub fn ready(&mut self) -> Result<()> {
        if let Some(kind) = self.pieces {
            self.held = manifest::song(&self.agent, &self.address, kind)?;
            self.bytes = self.held.len() as u64;
            self.pieces = None;
        }
        Ok(())
    }

    /// The bytes from one position up to, but not including, another.
    pub fn read(&self, from: u64, to: u64) -> Result<Vec<u8>> {
        if !self.held.is_empty() {
            let end = (to as usize).min(self.held.len());
            return Ok(self.held[(from as usize).min(end)..end].to_vec());
        }
        let mut answer = self.fetch(from, to)?;
        let body = answer.body_mut().with_config().limit(to - from);
        body.read_to_vec()
            .map_err(|_| anyhow!("The song stopped arriving"))
    }

    fn fetch(&self, from: u64, to: u64) -> Result<Response<ureq::Body>> {
        let request = self.agent.get(&self.address);
        let range = format!("bytes={from}-{}", to.saturating_sub(1));
        let answer = request.header("Range", range).call();
        let answer = answer.map_err(|_| anyhow!("The song’s server didn’t answer"))?;
        match answer.status().as_u16() {
            206 => Ok(answer),
            200 => bail!("The song’s server only sends whole files"),
            status => bail!("The song’s server answered with error {status}"),
        }
    }
}
