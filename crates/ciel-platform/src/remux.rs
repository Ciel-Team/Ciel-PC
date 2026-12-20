//! Turns the split-up (fragmented) MP4 YouTube streams into an ordinary one, which Windows'
//! own reader plays. The pictures are copied as they are; only the index is rebuilt.
//!
//! shortcut: one track, under 4 GB, as YouTube's video-only files are.

use anyhow::{Context, Result, bail, ensure};

/// One box: its four-letter type, and what is inside it.
struct Part<'a> {
    kind: [u8; 4],
    body: &'a [u8],
    /// Where the box starts in the file.
    at: usize,
}

fn parts(bytes: &[u8], base: usize) -> Result<Vec<Part<'_>>> {
    let mut found = Vec::new();
    let mut at = 0;
    while at + 8 <= bytes.len() {
        let mut size = u32_at(bytes, at)? as usize;
        let kind = bytes[at + 4..at + 8].try_into()?;
        let mut head = 8;
        if size == 1 {
            size = u64_at(bytes, at + 8)? as usize;
            head = 16;
        } else if size == 0 {
            size = bytes.len() - at;
        }
        // A size near the top of the range must not wrap around the check.
        ensure!(
            size >= head && at.checked_add(size).is_some_and(|end| end <= bytes.len()),
            "a broken box in the video"
        );
        found.push(Part {
            kind,
            body: &bytes[at + head..at + size],
            at: base + at,
        });
        at += size;
    }
    Ok(found)
}

fn u32_at(bytes: &[u8], at: usize) -> Result<u32> {
    let four = bytes.get(at..at + 4).context("the video ends too soon")?;
    Ok(u32::from_be_bytes(four.try_into()?))
}

fn u64_at(bytes: &[u8], at: usize) -> Result<u64> {
    let eight = bytes.get(at..at + 8).context("the video ends too soon")?;
    Ok(u64::from_be_bytes(eight.try_into()?))
}

fn find<'a>(parts: &'a [Part<'a>], kind: &[u8; 4]) -> Result<&'a Part<'a>> {
    let name = String::from_utf8_lossy(kind);
    parts
        .iter()
        .find(|part| &part.kind == kind)
        .with_context(|| format!("the video has no {name}"))
}

fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    out
}

/// A full box: version and flags, then numbers.
fn table(kind: &[u8; 4], version: u8, numbers: &[u32]) -> Vec<u8> {
    let mut body = vec![version, 0, 0, 0];
    numbers
        .iter()
        .for_each(|n| body.extend_from_slice(&n.to_be_bytes()));
    boxed(kind, &body)
}

struct Sample {
    at: usize,
    size: u32,
    duration: u32,
    sync: bool,
    shift: i32,
}

/// Every sample of every fragment, in order.
fn samples(file: &[u8], top: &[Part<'_>], defaults: (u32, u32, u32)) -> Result<Vec<Sample>> {
    let mut found = Vec::new();
    for moof in top.iter().filter(|part| &part.kind == b"moof") {
        let inner = parts(moof.body, moof.at + 8)?;
        let traf = parts(find(&inner, b"traf")?.body, 0)?;
        let tfhd = find(&traf, b"tfhd")?.body;
        let flags = u32_at(tfhd, 0)? & 0xff_ffff;
        let mut at = 8;
        let mut base = moof.at;
        if flags & 0x1 != 0 {
            base = u64_at(tfhd, at)? as usize;
            at += 8;
        }
        let (mut duration, mut size, mut sample_flags) = defaults;
        at += 4 * usize::from(flags & 0x2 != 0);
        let mut take = |on: u32, value: &mut u32| -> Result<()> {
            if flags & on != 0 {
                *value = u32_at(tfhd, at)?;
                at += 4;
            }
            Ok(())
        };
        take(0x8, &mut duration)?;
        take(0x10, &mut size)?;
        take(0x20, &mut sample_flags)?;
        for trun in traf.iter().filter(|part| &part.kind == b"trun") {
            let body = trun.body;
            let flags = u32_at(body, 0)? & 0xff_ffff;
            let count = u32_at(body, 4)?;
            let mut at = 8;
            let mut next = base;
            if flags & 0x1 != 0 {
                next = base
                    .checked_add_signed(u32_at(body, at)? as i32 as isize)
                    .context("a sample before the file")?;
                at += 4;
            }
            let mut first_flags = None;
            if flags & 0x4 != 0 {
                first_flags = Some(u32_at(body, at)?);
                at += 4;
            }
            for i in 0..count {
                let mut field = |on: u32, default: u32| -> Result<u32> {
                    if flags & on == 0 {
                        return Ok(default);
                    }
                    at += 4;
                    u32_at(body, at - 4)
                };
                let duration = field(0x100, duration)?;
                let size = field(0x200, size)?;
                let own = field(0x400, sample_flags)?;
                let shift = field(0x800, 0)? as i32;
                let own = if i == 0 {
                    first_flags.unwrap_or(own)
                } else {
                    own
                };
                // Every real sample holds something, which also keeps a damaged count from
                // listing billions of empty ones.
                ensure!(size > 0, "an empty sample in the video");
                ensure!(
                    next.checked_add(size as usize)
                        .is_some_and(|end| end <= file.len()),
                    "a sample past the end of the video"
                );
                found.push(Sample {
                    at: next,
                    size,
                    duration,
                    sync: own & 0x1_0000 == 0,
                    shift,
                });
                next += size as usize;
            }
        }
    }
    Ok(found)
}

/// Sets the duration in an mvhd, tkhd or mdhd, which hold it at different places.
fn with_duration(kind: &[u8; 4], body: &[u8], duration: u64) -> Vec<u8> {
    let mut body = body.to_vec();
    let long = body.first() == Some(&1);
    let at = match (kind, long) {
        (b"tkhd", false) => 20,
        (b"tkhd", true) => 28,
        (_, false) => 16,
        (_, true) => 24,
    };
    // A header too short to hold a duration is kept as it came.
    if let Some(place) = body.get_mut(at..at + if long { 8 } else { 4 }) {
        match long {
            true => place.copy_from_slice(&duration.to_be_bytes()),
            false => place.copy_from_slice(&(duration as u32).to_be_bytes()),
        }
    }
    boxed(kind, &body)
}

fn timescale(body: &[u8]) -> Result<u64> {
    Ok(u64::from(u32_at(body, if body[0] == 1 { 20 } else { 12 })?))
}

/// The new index, for the samples laid out one after another from `data`.
fn sample_table(stsd: &[u8], samples: &[Sample], data: u32) -> Vec<u8> {
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for sample in samples {
        match runs.last_mut() {
            Some((count, duration)) if *duration == sample.duration => *count += 1,
            _ => runs.push((1, sample.duration)),
        }
    }
    let flat = |pairs: &[(u32, u32)]| -> Vec<u32> {
        std::iter::once(pairs.len() as u32)
            .chain(pairs.iter().flat_map(|(a, b)| [*a, *b]))
            .collect()
    };
    let mut out = boxed(b"stsd", stsd);
    out.extend(table(b"stts", 0, &flat(&runs)));
    let sync: Vec<u32> = (1..=samples.len() as u32)
        .filter(|i| samples[*i as usize - 1].sync)
        .collect();
    if sync.len() < samples.len() {
        out.extend(table(
            b"stss",
            0,
            &[&[sync.len() as u32][..], &sync].concat(),
        ));
    }
    if samples.iter().any(|sample| sample.shift != 0) {
        let shifts: Vec<(u32, u32)> = samples.iter().map(|s| (1, s.shift as u32)).collect();
        out.extend(table(b"ctts", 1, &flat(&shifts)));
    }
    out.extend(table(b"stsc", 0, &[1, 1, samples.len() as u32, 1]));
    let sizes = samples.iter().map(|sample| sample.size);
    out.extend(table(
        b"stsz",
        0,
        &[0, samples.len() as u32]
            .into_iter()
            .chain(sizes)
            .collect::<Vec<_>>(),
    ));
    out.extend(table(b"stco", 0, &[1, data]));
    boxed(b"stbl", &out)
}

/// Copies a box, rebuilding the sample table inside it and leaving out what fragments need.
fn rebuild(part: &Part<'_>, table: &[u8], durations: (u64, u64)) -> Result<Vec<u8>> {
    Ok(match &part.kind {
        b"moov" | b"trak" | b"mdia" | b"minf" => {
            let mut body = Vec::new();
            for inner in parts(part.body, 0)? {
                body.extend(rebuild(&inner, table, durations)?);
            }
            boxed(&part.kind, &body)
        }
        b"mvex" => Vec::new(),
        b"stbl" => table.to_vec(),
        b"mvhd" | b"tkhd" => with_duration(&part.kind, part.body, durations.0),
        b"mdhd" => with_duration(&part.kind, part.body, durations.1),
        _ => boxed(&part.kind, part.body),
    })
}

/// The same video as one ordinary MP4.
pub fn unfragment(file: &[u8]) -> Result<Vec<u8>> {
    let top = parts(file, 0)?;
    let moov = find(&top, b"moov")?;
    let inside = parts(moov.body, 0)?;
    let Ok(mvex) = find(&inside, b"mvex") else {
        return Ok(file.to_vec());
    };
    let trex = parts(mvex.body, 0)?;
    let trex = find(&trex, b"trex")?.body;
    let defaults = (u32_at(trex, 12)?, u32_at(trex, 16)?, u32_at(trex, 20)?);
    let samples = samples(file, &top, defaults)?;
    if samples.is_empty() {
        bail!("the video has no pictures");
    }
    let trak = parts(find(&inside, b"trak")?.body, 0)?;
    let mdia = parts(find(&trak, b"mdia")?.body, 0)?;
    let minf = parts(find(&mdia, b"minf")?.body, 0)?;
    let stbl = parts(find(&minf, b"stbl")?.body, 0)?;
    let stsd = find(&stbl, b"stsd")?.body;
    let media = samples
        .iter()
        .map(|sample| u64::from(sample.duration))
        .sum::<u64>();
    let movie = media
        .checked_mul(timescale(find(&inside, b"mvhd")?.body)?)
        .context("the video's timing is broken")?
        / timescale(find(&mdia, b"mdhd")?.body)?.max(1);
    let ftyp = boxed(b"ftyp", find(&top, b"ftyp")?.body);
    // The index's size doesn't depend on where the data starts, so build it twice.
    let first = rebuild(moov, &sample_table(stsd, &samples, 0), (movie, media))?;
    let data = (ftyp.len() + first.len() + 8) as u32;
    let mut out = ftyp;
    out.extend(rebuild(
        moov,
        &sample_table(stsd, &samples, data),
        (movie, media),
    )?);
    let bytes: usize = samples.iter().map(|sample| sample.size as usize).sum();
    out.extend(((bytes + 8) as u32).to_be_bytes());
    out.extend(b"mdat");
    samples
        .iter()
        .for_each(|s| out.extend_from_slice(&file[s.at..s.at + s.size as usize]));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    mod stress;

    fn full(kind: &[u8; 4], flags: u32, numbers: &[u32]) -> Vec<u8> {
        let mut body = flags.to_be_bytes().to_vec();
        numbers
            .iter()
            .for_each(|n| body.extend_from_slice(&n.to_be_bytes()));
        boxed(kind, &body)
    }

    /// Two fragments of two samples each; the first sample of each is a key frame.
    fn fragmented() -> Vec<u8> {
        let stbl = boxed(b"stbl", &boxed(b"stsd", b"avc1"));
        let mdia = [full(b"mdhd", 0, &[0, 0, 1000, 0, 0]), boxed(b"minf", &stbl)].concat();
        let trak = [full(b"tkhd", 0, &[0, 0, 1, 0, 0]), boxed(b"mdia", &mdia)].concat();
        let mvex = boxed(b"mvex", &full(b"trex", 0, &[1, 1, 40, 0, 0x1_0000]));
        let moov = [
            full(b"mvhd", 0, &[0, 0, 100, 0]),
            boxed(b"trak", &trak),
            mvex,
        ]
        .concat();
        let mut file = [boxed(b"ftyp", b"dash"), boxed(b"moov", &moov)].concat();
        for data in [b"aaabb", b"cccdd"] {
            // tfhd: default base is the moof; trun: data offset, first-sample flags, sizes.
            let trun = full(b"trun", 0x205, &[2, 0, 0, 3, 2]);
            let traf = [full(b"tfhd", 0x2_0000, &[1]), trun].concat();
            let mut moof = boxed(b"moof", &boxed(b"traf", &traf));
            let offset = (moof.len() + 8) as u32;
            let at = moof.len() - 16;
            moof[at..at + 4].copy_from_slice(&offset.to_be_bytes());
            file.extend(moof);
            file.extend(boxed(b"mdat", data));
        }
        file
    }

    #[test]
    fn lays_the_fragments_out_as_one_plain_file() {
        let plain = unfragment(&fragmented()).unwrap();
        let top = parts(&plain, 0).unwrap();
        let kinds: Vec<_> = top.iter().map(|part| part.kind).collect();
        assert_eq!(kinds, [*b"ftyp", *b"moov", *b"mdat"]);
        assert_eq!(top[2].body, b"aaabbcccdd");
        let moov = parts(top[1].body, 0).unwrap();
        assert!(find(&moov, b"mvex").is_err());
        let trak = parts(find(&moov, b"trak").unwrap().body, 0).unwrap();
        let mdia = parts(find(&trak, b"mdia").unwrap().body, 0).unwrap();
        assert_eq!(timescale(find(&mdia, b"mdhd").unwrap().body).unwrap(), 1000);
        let minf = parts(find(&mdia, b"minf").unwrap().body, 0).unwrap();
        let stbl = parts(find(&minf, b"stbl").unwrap().body, 0).unwrap();
        // Four samples of 40, the first of each fragment a key frame, the data where mdat is.
        assert_eq!(
            find(&stbl, b"stts").unwrap().body[4..],
            [0, 0, 0, 1, 0, 0, 0, 4, 0, 0, 0, 40]
        );
        assert_eq!(
            find(&stbl, b"stss").unwrap().body[4..],
            [0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 3]
        );
        let stco = find(&stbl, b"stco").unwrap().body;
        assert_eq!(u32_at(stco, 8).unwrap() as usize, top[2].at + 8);
        let stsz = find(&stbl, b"stsz").unwrap().body;
        assert_eq!(u32_at(stsz, 8).unwrap(), 4);
        assert_eq!(u32_at(stsz, 12).unwrap(), 3);
    }
}
