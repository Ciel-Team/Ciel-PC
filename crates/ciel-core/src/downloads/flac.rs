//! Tags and cover art written into a FLAC file, as its Vorbis comments and picture blocks.

use super::Tagging;

const STREAMINFO: u8 = 0;
const PADDING: u8 = 1;
const COMMENTS: u8 = 4;
const PICTURE: u8 = 6;
/// A block's length is three bytes.
const MOST_BLOCK: usize = 0xFF_FFFF;

fn comments(tags: &Tagging) -> Vec<u8> {
    let number = tags.number.map(|number| number.to_string());
    let all = [
        ("TITLE", Some(tags.title.as_str())),
        ("ARTIST", Some(tags.artist.as_str())),
        ("ALBUM", tags.album.as_deref()),
        ("ALBUMARTIST", tags.album_artist.as_deref()),
        ("TRACKNUMBER", number.as_deref()),
        ("LYRICS", tags.lyrics.as_deref()),
        ("COMMENT", tags.comment.as_deref()),
    ];
    let written: Vec<String> = all
        .into_iter()
        .filter_map(|(key, value)| Some(format!("{key}={}", value.filter(|v| !v.is_empty())?)))
        .collect();
    let mut block = Vec::new();
    let text = |text: &str, block: &mut Vec<u8>| {
        block.extend((text.len() as u32).to_le_bytes());
        block.extend(text.as_bytes());
    };
    text("Ciel", &mut block);
    block.extend((written.len() as u32).to_le_bytes());
    for one in &written {
        text(one, &mut block);
    }
    block
}

fn picture(cover: &[u8]) -> Vec<u8> {
    let kind = match cover.starts_with(b"\x89PNG") {
        true => "image/png",
        false => "image/jpeg",
    };
    let mut block = Vec::new();
    block.extend(3_u32.to_be_bytes());
    block.extend((kind.len() as u32).to_be_bytes());
    block.extend(kind.as_bytes());
    // No description, and its size left for the player to read from the picture.
    block.extend([0; 20]);
    block.extend((cover.len() as u32).to_be_bytes());
    block.extend(cover);
    block
}

/// The file with these tags in place of its own, or as it was if it isn't laid out as a
/// FLAC file should be.
pub(super) fn tag(bytes: &[u8], tags: &Tagging) -> Vec<u8> {
    let mut at = 4;
    let mut kept: Vec<(u8, &[u8])> = Vec::new();
    loop {
        let Some(head) = bytes.get(at..at + 4) else {
            return bytes.to_vec();
        };
        let length = u32::from_be_bytes([0, head[1], head[2], head[3]]) as usize;
        let Some(data) = bytes.get(at + 4..at + 4 + length) else {
            return bytes.to_vec();
        };
        let kind = head[0] & 0x7F;
        if ![PADDING, COMMENTS, PICTURE].contains(&kind) {
            kept.push((kind, data));
        }
        at += 4 + length;
        if head[0] & 0x80 != 0 {
            break;
        }
    }
    if kept.first().is_none_or(|(kind, _)| *kind != STREAMINFO) {
        return bytes.to_vec();
    }
    let comments = comments(tags);
    let cover = tags.cover.as_deref().filter(|cover| !cover.is_empty());
    let picture = cover.map(picture);
    kept.push((COMMENTS, &comments));
    if let Some(picture) = &picture {
        kept.push((PICTURE, picture));
    }
    kept.retain(|(_, data)| data.len() <= MOST_BLOCK);
    let mut out = b"fLaC".to_vec();
    let last = kept.len() - 1;
    for (place, (kind, data)) in kept.into_iter().enumerate() {
        out.push(if place == last { kind | 0x80 } else { kind });
        out.extend(&(data.len() as u32).to_be_bytes()[1..]);
        out.extend(data);
    }
    out.extend(&bytes[at..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_the_comments_and_keeps_the_sound() {
        let mut file = b"fLaC".to_vec();
        file.extend([0x00, 0, 0, 34]);
        file.extend([7; 34]);
        file.extend([0x81, 0, 0, 2, 0, 0]);
        file.extend(b"SOUND");
        let tags = Tagging {
            title: "Song".into(),
            comment: Some("https://a.test".into()),
            ..Tagging::default()
        };
        let tagged = tag(&file, &tags);
        assert!(tagged.ends_with(b"SOUND"));
        let text = String::from_utf8_lossy(&tagged);
        assert!(text.contains("TITLE=Song") && text.contains("COMMENT=https://a.test"));
        // Tagging again leaves one set, and the stream's description first.
        let again = tag(&tagged, &tags);
        assert_eq!(again, tagged);
        assert_eq!(again[4] & 0x7F, STREAMINFO);
        assert_eq!(tag(b"fLaC\x00", &tags), b"fLaC\x00");
    }
}
