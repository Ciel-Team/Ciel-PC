//! A song on YouTube's servers, readable and seekable like a file.

use std::io::{self, Read, Seek, SeekFrom};

use symphonia::core::io::MediaSource;

/// One request's worth, about 30 seconds of sound.
const CHUNK: u64 = 512 * 1024;

pub struct RemoteFile {
    agent: ureq::Agent,
    url: String,
    length: u64,
    position: u64,
    chunk: Vec<u8>,
    chunk_start: u64,
}

impl RemoteFile {
    pub fn new(agent: ureq::Agent, url: String, length: u64) -> Self {
        Self {
            agent,
            url,
            length,
            position: 0,
            chunk: Vec::new(),
            chunk_start: 0,
        }
    }

    fn fetch(&mut self) -> io::Result<()> {
        let end = (self.position + CHUNK).min(self.length) - 1;
        self.chunk = self
            .agent
            .get(&self.url)
            .header("Range", format!("bytes={}-{end}", self.position))
            .call()
            .and_then(|mut response| response.body_mut().read_to_vec())
            .map_err(|error| match error {
                ureq::Error::StatusCode(403) if self.position > 0 => {
                    io::Error::other("YouTube only lets this visitor hear the start of songs")
                }
                other => io::Error::other(other),
            })?;
        if self.chunk.is_empty() {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        self.chunk_start = self.position;
        Ok(())
    }
}

impl Read for RemoteFile {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.position >= self.length || out.is_empty() {
            return Ok(0);
        }
        let held = self.chunk_start..self.chunk_start + self.chunk.len() as u64;
        if !held.contains(&self.position) {
            self.fetch()?;
        }
        let from = (self.position - self.chunk_start) as usize;
        let count = out.len().min(self.chunk.len() - from);
        out[..count].copy_from_slice(&self.chunk[from..from + count]);
        self.position += count as u64;
        Ok(count)
    }
}

impl Seek for RemoteFile {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.position.checked_add_signed(n),
            SeekFrom::End(n) => self.length.checked_add_signed(n),
        };
        self.position = target.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.position)
    }
}

impl MediaSource for RemoteFile {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.length)
    }
}
