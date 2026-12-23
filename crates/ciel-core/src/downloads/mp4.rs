//! Writes iTunes-style tags into an M4A or MP4 file, the same way version 2 did.

/// What goes into the file; empty text is left out.
#[derive(Clone, Debug, Default)]
pub struct Tagging {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub number: Option<u32>,
    pub lyrics: Option<String>,
    pub cover: Option<Vec<u8>>,
    /// Ciel writes the song's YouTube address here, to know it again.
    pub comment: Option<String>,
}

pub(crate) struct Box_ {
    pub offset: usize,
    header: usize,
    size: usize,
    /// The size field said "to the end of the file".
    open_ended: bool,
    pub kind: [u8; 4],
}

impl Box_ {
    pub fn content(&self) -> usize {
        self.offset + self.header
    }

    pub fn end(&self) -> usize {
        self.offset + self.size
    }
}

fn u32_at(bytes: &[u8], at: usize) -> usize {
    u32::from_be_bytes([0, 1, 2, 3].map(|i| bytes[at + i])) as usize
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from_be_bytes([0, 1, 2, 3, 4, 5, 6, 7].map(|i| bytes[at + i]))
}

pub(crate) fn boxes(bytes: &[u8], start: usize, end: usize) -> Vec<Box_> {
    let mut found = Vec::new();
    let mut at = start;
    while at + 8 <= end {
        let raw = u32_at(bytes, at);
        let kind = [4, 5, 6, 7].map(|i| bytes[at + i]);
        let (mut header, mut size) = (8, raw);
        if raw == 1 {
            if at + 16 > end {
                break;
            }
            (header, size) = (16, u64_at(bytes, at + 8) as usize);
        } else if raw == 0 {
            size = end - at;
        }
        if size < header || at.checked_add(size).is_none_or(|stop| stop > end) {
            break;
        }
        found.push(Box_ {
            offset: at,
            header,
            size,
            open_ended: raw == 0,
            kind,
        });
        at += size;
    }
    found
}

fn atom(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = ((8 + payload.len()) as u32).to_be_bytes().to_vec();
    out.extend_from_slice(kind);
    out.extend_from_slice(payload);
    out
}

/// The kinds of `data`: 1 text, 0 numbers, 13 JPEG, 14 PNG.
fn data(kind: u32, payload: &[u8]) -> Vec<u8> {
    let mut body = kind.to_be_bytes().to_vec();
    body.extend_from_slice(&[0; 4]);
    body.extend_from_slice(payload);
    atom(b"data", &body)
}

/// `©` is one byte in these names, as in Latin-1.
const fn named(name: &[u8; 3]) -> [u8; 4] {
    [0xa9, name[0], name[1], name[2]]
}

fn text(items: &mut Vec<u8>, kind: [u8; 4], value: Option<&str>) {
    if let Some(value) = value.map(str::trim).filter(|v| !v.is_empty()) {
        items.extend(atom(&kind, &data(1, value.as_bytes())));
    }
}

/// In version 2's order.
fn items(tags: &Tagging) -> Vec<u8> {
    let mut items = Vec::new();
    text(&mut items, named(b"nam"), Some(&tags.title));
    text(&mut items, named(b"ART"), Some(&tags.artist));
    text(&mut items, named(b"alb"), tags.album.as_deref());
    text(&mut items, *b"aART", tags.album_artist.as_deref());
    if let Some(number) = tags.number.filter(|n| *n > 0) {
        let mut payload = [0u8; 8];
        payload[2..4].copy_from_slice(&(number.min(0xffff) as u16).to_be_bytes());
        items.extend(atom(b"trkn", &data(0, &payload)));
    }
    text(&mut items, named(b"lyr"), tags.lyrics.as_deref());
    text(&mut items, named(b"cmt"), tags.comment.as_deref());
    if let Some(cover) = tags.cover.as_ref().filter(|c| !c.is_empty()) {
        let png = cover.starts_with(b"\x89PNG");
        items.extend(atom(b"covr", &data(if png { 14 } else { 13 }, cover)));
    }
    items
}

fn user_data(items: &[u8]) -> Vec<u8> {
    let mut handler = [0u8; 25];
    handler[8..12].copy_from_slice(b"mdir");
    let mut meta = vec![0u8; 4];
    meta.extend(atom(b"hdlr", &handler));
    meta.extend(atom(b"ilst", items));
    atom(b"udta", &atom(b"meta", &meta))
}

/// Where the sound starts, in the tables that must move when `moov` grows.
fn offset_tables(bytes: &[u8], parent: &Box_, out: &mut Vec<(usize, usize, bool)>) {
    const INSIDE: [&[u8; 4]; 5] = [b"moov", b"trak", b"mdia", b"minf", b"stbl"];
    for child in boxes(bytes, parent.content(), parent.end()) {
        match &child.kind {
            b"stco" | b"co64" => out.push((child.content(), child.end(), &child.kind == b"co64")),
            kind if INSIDE.contains(&kind) => offset_tables(bytes, &child, out),
            _ => {}
        }
    }
}

/// Puts the tags at the end of `moov`, replacing tags already there. A file that isn't
/// MP4 comes back untouched, as in version 2.
pub fn tag(bytes: &[u8], tags: &Tagging) -> Vec<u8> {
    let items = items(tags);
    let Some(moov) = boxes(bytes, 0, bytes.len())
        .into_iter()
        .find(|b| &b.kind == b"moov")
    else {
        return bytes.to_vec();
    };
    if items.is_empty() {
        return bytes.to_vec();
    }
    let udta = user_data(&items);
    let children = boxes(bytes, moov.content(), moov.end());
    let old = children.last().filter(|last| &last.kind == b"udta");
    let replace_from = old.map_or(moov.end(), |old| old.offset);
    let delta = udta.len() as i64 - old.map_or(0, |old| old.size) as i64;
    let mut out = bytes[..replace_from].to_vec();
    if !moov.open_ended {
        let size = (moov.size as i64 + delta) as u64;
        match moov.header {
            16 => out[moov.offset + 8..moov.offset + 16].copy_from_slice(&size.to_be_bytes()),
            _ => out[moov.offset..moov.offset + 4].copy_from_slice(&(size as u32).to_be_bytes()),
        }
    }
    let mut tables = Vec::new();
    offset_tables(bytes, &moov, &mut tables);
    let shift = |offset: u64| match offset >= moov.end() as u64 {
        true => (offset as i64 + delta) as u64,
        false => offset,
    };
    for (content, end, wide) in tables {
        // A table too short for its own header is left as it is.
        if content + 8 > end {
            continue;
        }
        let count = u32_at(bytes, content + 4);
        let width = if wide { 8 } else { 4 };
        for i in 0..count {
            let at = content + 8 + i * width;
            if at + width > end {
                break;
            }
            if wide {
                let moved = shift(u64_at(bytes, at));
                out[at..at + 8].copy_from_slice(&moved.to_be_bytes());
            } else {
                let moved = shift(u32_at(bytes, at) as u64) as u32;
                out[at..at + 4].copy_from_slice(&moved.to_be_bytes());
            }
        }
    }
    out.extend(udta);
    out.extend_from_slice(&bytes[moov.end()..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ftyp`, a `moov` holding one chunk table, then the sound.
    fn file() -> Vec<u8> {
        let mut table = vec![0u8; 4];
        table.extend(1u32.to_be_bytes());
        table.extend([0; 4]);
        let stbl = atom(b"stbl", &atom(b"stco", &table));
        let moov = atom(
            b"moov",
            &atom(b"trak", &atom(b"mdia", &atom(b"minf", &stbl))),
        );
        let mut bytes = atom(b"ftyp", b"M4A ");
        let sound_at = bytes.len() + moov.len() + 8;
        let mut moov = moov;
        let at = moov.len() - 4;
        moov[at..].copy_from_slice(&(sound_at as u32).to_be_bytes());
        bytes.extend(moov);
        bytes.extend(atom(b"mdat", b"SOUND"));
        bytes
    }

    #[test]
    fn tags_and_moves_the_sound_table_along() {
        let tags = Tagging {
            title: "Song".into(),
            artist: "Singer".into(),
            number: Some(3),
            cover: Some(b"\x89PNG....".to_vec()),
            ..Tagging::default()
        };
        let tagged = tag(&file(), &tags);
        let top = boxes(&tagged, 0, tagged.len());
        let kinds: Vec<_> = top.iter().map(|b| b.kind).collect();
        assert_eq!(kinds, [*b"ftyp", *b"moov", *b"mdat"]);
        let sound = &top[2];
        let mut tables = Vec::new();
        offset_tables(&tagged, &top[1], &mut tables);
        assert_eq!(u32_at(&tagged, tables[0].0 + 8), sound.content());
        assert_eq!(&tagged[sound.content()..], b"SOUND");
        let text = String::from_utf8_lossy(&tagged);
        assert!(text.contains("Song") && text.contains("Singer") && text.contains("covr"));
        // Tagging again replaces, rather than adds.
        assert_eq!(tag(&tagged, &tags), tagged);
    }

    #[test]
    fn a_damaged_song_is_never_a_panic() {
        use crate::stress::survives;
        let tags = Tagging {
            title: "Song".into(),
            cover: Some(b"PNG".to_vec()),
            ..Tagging::default()
        };
        let hurt = |file: &mut Vec<u8>, rng: &mut fastrand::Rng| {
            if file.is_empty() {
                return;
            }
            let at = rng.usize(..file.len());
            let size: [u8; 4] = match rng.u8(..3) {
                0 => [0, 0, 0, 1],
                1 => [0, 0, 0, rng.u8(..16)],
                _ => rng.u32(..).to_be_bytes(),
            };
            match rng.u8(..6) {
                // A box's size: wrong, tiny, or 1 with a 64-bit size after it.
                4 => file
                    .splice(at..(at + 4).min(file.len()), size)
                    .for_each(drop),
                5 => {
                    file.splice(at..(at + 4).min(file.len()), [0, 0, 0, 1])
                        .for_each(drop);
                    let wide = (at + 8).min(file.len());
                    file.splice(wide..(wide + 8).min(file.len()), [0xff; 8])
                        .for_each(drop);
                }
                0 => file[at] = 0xff,
                1 => file[at] = 0,
                2 => file[at] ^= 1 << rng.u8(..8),
                _ => file.truncate(at),
            }
        };
        survives("mp4 tag", &file(), 20_000, hurt, |bytes| {
            drop(tag(bytes, &tags))
        });
    }

    #[test]
    fn leaves_other_files_alone() {
        let flac = b"fLaC0000".to_vec();
        assert_eq!(tag(&flac, &Tagging::default()), flac);
    }
}
