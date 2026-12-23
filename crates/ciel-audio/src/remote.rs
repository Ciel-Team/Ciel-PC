//! A file on a server, downloaded piece by piece and read like a local one.

use std::io::{self, Read, Seek, SeekFrom};

use symphonia::core::io::MediaSource;

/// One piece, about 30 seconds of sound.
const PIECE: u64 = 512 * 1024;

/// Fetches the bytes from the first place up to, but not including, the second.
type Fetch = dyn FnMut(u64, u64) -> io::Result<Vec<u8>> + Send + Sync;

pub struct RemoteFile {
    fetch: Box<Fetch>,
    length: u64,
    position: u64,
    piece: Vec<u8>,
    piece_start: u64,
}

impl RemoteFile {
    pub fn new(
        length: u64,
        fetch: impl FnMut(u64, u64) -> io::Result<Vec<u8>> + Send + Sync + 'static,
    ) -> Self {
        Self {
            fetch: Box::new(fetch),
            length,
            position: 0,
            piece: Vec::new(),
            piece_start: 0,
        }
    }
}

impl Read for RemoteFile {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.position >= self.length || out.is_empty() {
            return Ok(0);
        }
        let held = self.piece_start..self.piece_start + self.piece.len() as u64;
        if !held.contains(&self.position) {
            let end = (self.position + PIECE).min(self.length);
            self.piece = (self.fetch)(self.position, end)?;
            // A server that answers with nothing often answers the second time.
            if self.piece.is_empty() {
                self.piece = (self.fetch)(self.position, end)?;
            }
            self.piece_start = self.position;
            if self.piece.is_empty() {
                return Err(io::Error::other("The song stopped arriving"));
            }
        }
        let from = (self.position - self.piece_start) as usize;
        let count = out.len().min(self.piece.len() - from);
        out[..count].copy_from_slice(&self.piece[from..from + count]);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_answer_is_asked_for_again() {
        let mut asked = 0;
        let mut file = RemoteFile::new(4, move |_, _| {
            asked += 1;
            Ok(if asked == 1 { Vec::new() } else { vec![7; 4] })
        });
        let mut read = Vec::new();
        file.read_to_end(&mut read).unwrap();
        assert_eq!(read, [7; 4]);

        let mut silent = RemoteFile::new(4, |_, _| Ok(Vec::new()));
        let problem = silent.read_to_end(&mut read).unwrap_err();
        assert_eq!(problem.to_string(), "The song stopped arriving");
    }

    #[test]
    fn reads_like_the_whole_file() {
        let whole: Vec<u8> = (0..PIECE * 5 / 2).map(|n| (n % 251) as u8).collect();
        let source = whole.clone();
        let mut file = RemoteFile::new(whole.len() as u64, move |from, to| {
            Ok(source[from as usize..to as usize].to_vec())
        });
        let mut read = Vec::new();
        file.read_to_end(&mut read).unwrap();
        assert!(read == whole);
        file.seek(SeekFrom::End(-3)).unwrap();
        read.clear();
        file.read_to_end(&mut read).unwrap();
        assert_eq!(read, whole[whole.len() - 3..]);
    }
}
