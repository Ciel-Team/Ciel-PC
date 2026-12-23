//! Writes FLAC that arrived in MP4 pieces back into a `.flac` file with a seek table, so
//! it can be seeked and tagged like any other.

use anyhow::{Context, Result, ensure};

use crate::downloads::mp4::boxes;

use super::UNREADABLE;

/// The inside of the box at the end of `path`.
fn inside<'a>(bytes: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    path.iter().try_fold(bytes, |here, kind| {
        let found = boxes(here, 0, here.len());
        let found = found.iter().find(|part| &part.kind == *kind)?;
        Some(&here[found.content()..found.end()])
    })
}

/// A four-byte number, if the box is long enough to hold it.
fn word(bytes: &[u8], at: usize) -> Option<u32> {
    let four = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes(four.try_into().ok()?))
}

/// The field that `tkhd` and `mdhd` keep after two dates, which are longer in version 1.
fn after_dates(bytes: &[u8]) -> Option<u32> {
    word(bytes, if bytes.first() == Some(&1) { 20 } else { 12 })
}

/// The metadata blocks of the song, when its header says it is FLAC.
fn blocks(header: &[u8]) -> Option<Vec<(u8, Vec<u8>)>> {
    let stsd = inside(
        header,
        &[b"moov", b"trak", b"mdia", b"minf", b"stbl", b"stsd"],
    )?;
    // Skip the box header and the entry's fixed fields.
    let entry = inside(stsd.get(8..)?, &[b"fLaC"])?;
    let held = inside(entry.get(28..)?, &[b"dfLa"])?;
    let mut rest = held.get(4..)?;
    let mut found = Vec::new();
    while let Some(head) = word(rest, 0) {
        let [first, length @ ..] = head.to_be_bytes();
        let length = u32::from_be_bytes([0, length[0], length[1], length[2]]) as usize;
        let body = rest.get(4..4 + length)?;
        found.push((first & 0x7f, body.to_vec()));
        rest = &rest[4 + length..];
        if first & 0x80 != 0 {
            break;
        }
    }
    let info = found.first()?;
    (info.0 == 0 && info.1.len() == 34).then_some(found)
}

/// The defaults for every frame of a track, unless a piece overrides them.
#[derive(Clone, Copy)]
struct Usual {
    track: u32,
    length: u32,
    size: u32,
}

/// Each frame of one `moof`, as where it is in the piece and how long it plays.
fn frames(piece: &[u8], moof: usize, held: &[u8], usual: Usual) -> Option<Vec<(usize, u32, u32)>> {
    let traf = inside(held, &[b"traf"])?;
    let tfhd = inside(traf, &[b"tfhd"])?;
    let flags = word(tfhd, 0)? & 0xff_ffff;
    if word(tfhd, 4)? != usual.track {
        return None;
    }
    let mut at = 8;
    let mut base = moof;
    if flags & 0x01 != 0 {
        let high = u64::from(word(tfhd, at)?);
        base = usize::try_from(high << 32 | u64::from(word(tfhd, at + 4)?)).ok()?;
        at += 8;
    }
    if flags & 0x02 != 0 {
        at += 4;
    }
    let mut length = usual.length;
    if flags & 0x08 != 0 {
        length = word(tfhd, at)?;
        at += 4;
    }
    let size = if flags & 0x10 != 0 {
        word(tfhd, at)?
    } else {
        usual.size
    };
    let trun = inside(traf, &[b"trun"])?;
    let flags = word(trun, 0)? & 0xff_ffff;
    let count = word(trun, 4)?;
    let mut at = 8;
    let mut place = base;
    if flags & 0x01 != 0 {
        place = base.checked_add_signed(word(trun, at)?.cast_signed() as isize)?;
        at += 4;
    }
    if flags & 0x04 != 0 {
        at += 4;
    }
    let mut out = Vec::new();
    for _ in 0..count {
        let (mut plays, mut bytes) = (length, size);
        if flags & 0x100 != 0 {
            plays = word(trun, at)?;
            at += 4;
        }
        if flags & 0x200 != 0 {
            bytes = word(trun, at)?;
            at += 4;
        }
        // The frame's flags and time offset, which FLAC does not use.
        at += 4 * (usize::from(flags & 0x400 != 0) + usize::from(flags & 0x800 != 0));
        let end = place.checked_add(bytes as usize)?;
        if bytes == 0 || end > piece.len() {
            return None;
        }
        out.push((place, bytes, plays));
        place = end;
    }
    Some(out)
}

/// The `.flac` file, or `None` when the song isn't FLAC.
pub(super) fn assemble(header: &[u8], pieces: &[Vec<u8>]) -> Result<Option<Vec<u8>>> {
    let Some(mut blocks) = blocks(header) else {
        return Ok(None);
    };
    // We write our own seek table below.
    blocks.retain(|(kind, _)| *kind != 3);
    let tkhd = inside(header, &[b"moov", b"trak", b"tkhd"]).and_then(after_dates);
    let clock = inside(header, &[b"moov", b"trak", b"mdia", b"mdhd"]).and_then(after_dates);
    let trex = inside(header, &[b"moov", b"mvex", b"trex"]);
    let usual = Usual {
        track: tkhd.context(UNREADABLE)?,
        length: trex.and_then(|trex| word(trex, 12)).unwrap_or(0),
        size: trex.and_then(|trex| word(trex, 16)).unwrap_or(0),
    };
    let info = &blocks[0].1;
    let rate = u64::from(word(info, 10).context(UNREADABLE)? >> 12);
    let clock = u64::from(clock.context(UNREADABLE)?);
    // The track may count time in units other than samples.
    let samples = |ticks: u64| match (clock, rate) {
        (0, _) | (_, 0) => ticks,
        _ => (u128::from(ticks) * u128::from(rate) / u128::from(clock)) as u64,
    };
    let step = (rate.max(44_100) / 2).max(1);

    let mut sound = Vec::new();
    let mut table = Vec::new();
    let (mut ticks, mut next) = (0_u64, 0_u64);
    for piece in pieces {
        for part in boxes(piece, 0, piece.len()) {
            if &part.kind != b"moof" {
                continue;
            }
            let held = &piece[part.content()..part.end()];
            let found = frames(piece, part.offset, held, usual).context(UNREADABLE)?;
            for (at, bytes, plays) in found {
                let (sample, long) = (samples(ticks), samples(u64::from(plays)));
                if sample >= next && (1..=0xffff).contains(&long) {
                    table.extend(sample.to_be_bytes());
                    table.extend((sound.len() as u64).to_be_bytes());
                    table.extend((long as u16).to_be_bytes());
                    next = sample + step;
                }
                sound.extend_from_slice(&piece[at..at + bytes as usize]);
                ticks += u64::from(plays);
            }
        }
    }
    ensure!(ticks > 0, "The addon’s song holds no sound");

    // The sample count: 36 bits starting at the low half of byte 13.
    let total = samples(ticks).to_be_bytes();
    let info = &mut blocks[0].1;
    info[13] = (info[13] & 0xf0) | (total[3] & 0x0f);
    info[14..18].copy_from_slice(&total[4..]);
    if !table.is_empty() {
        blocks.push((3, table));
    }

    let mut out = b"fLaC".to_vec();
    let last = blocks.len() - 1;
    for (at, (kind, body)) in blocks.iter().enumerate() {
        out.push(if at == last { kind | 0x80 } else { *kind });
        out.extend(&(body.len() as u32).to_be_bytes()[1..]);
        out.extend(body);
    }
    out.extend(sound);
    Ok(Some(out))
}
