//! A song sent in pieces (HLS or DASH), assembled into one `.flac` or `.m4a` file.
//! Protected (DRM) streams are refused.
//!
//! shortcut: the whole song downloads before it plays. Only MP4 pieces are supported, as
//! the decoder cannot read MPEG-TS.

use std::{
    sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed},
    thread,
};

use anyhow::{Context, Result, anyhow, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use roxmltree::{Document, Node};
use serde_json::Value;
use ureq::Agent;
use url::Url;

use crate::downloads::mp4::boxes;

mod flac;

const MOST_PIECES: usize = 20_000;
const MOST_BYTES: u64 = 512 << 20;
const AT_ONCE: usize = 8;
const LOCKED: &str = "This song is locked by its owner";
const UNREADABLE: &str = "The addon sends this song in a way Ciel can’t play";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind {
    Hls,
    Dash,
}

/// Whether a stream is sent in pieces: what the add-on says, else how its address ends.
pub(super) fn kind(answer: &Value, address: &str) -> Option<Kind> {
    let stated = ["manifest", "mediaType", "format"]
        .iter()
        .find_map(|key| answer[*key].as_str().filter(|said| !said.is_empty()));
    match &*stated.unwrap_or_default().to_lowercase() {
        "hls" | "m3u8" | "application/x-mpegurl" | "application/vnd.apple.mpegurl" => {
            return Some(Kind::Hls);
        }
        "dash" | "mpd" | "application/dash+xml" => return Some(Kind::Dash),
        _ => {}
    }
    let url = Url::parse(address).ok()?;
    let path = url.path().to_lowercase();
    if path.ends_with(".m3u8") {
        return Some(Kind::Hls);
    }
    path.ends_with(".mpd").then_some(Kind::Dash)
}

#[derive(Debug, PartialEq)]
enum Plan {
    /// The MP4 header, then the sound in order.
    Pieces(Vec<String>),
    /// The song is one file after all.
    Whole(String),
    /// A list of qualities: the best one's own list.
    List(String),
}

/// The whole song behind the list at `address`.
pub(super) fn song(agent: &Agent, address: &str, kind: Kind) -> Result<Vec<u8>> {
    let left = AtomicU64::new(MOST_BYTES);
    let mut address = address.to_owned();
    // A quality list leads to a piece list, not to another quality list.
    for _ in 0..2 {
        let text = String::from_utf8(fetch(agent, &address, &left)?).context(UNREADABLE)?;
        let base = Url::parse(&address)
            .ok()
            .filter(|url| url.scheme() != "data");
        let plan = match kind {
            Kind::Hls => hls(&text, base.as_ref())?,
            Kind::Dash => dash(&text, base.as_ref())?,
        };
        match plan {
            Plan::List(best) => address = best,
            Plan::Whole(file) => return fetch(agent, &file, &left),
            Plan::Pieces(pieces) => return assemble(&all(agent, &pieces, &left)?),
        }
    }
    bail!(UNREADABLE)
}

fn fetch(agent: &Agent, address: &str, left: &AtomicU64) -> Result<Vec<u8>> {
    let bytes = match address.strip_prefix("data:") {
        Some(data) => {
            let (kind, body) = data.split_once(',').context(UNREADABLE)?;
            ensure!(kind.ends_with(";base64"), UNREADABLE);
            STANDARD.decode(body.trim()).context(UNREADABLE)?
        }
        None => {
            let answer = agent.get(address).call();
            let mut answer = answer.map_err(|_| anyhow!("The song’s server didn’t answer"))?;
            let status = answer.status();
            ensure!(
                status.is_success(),
                "The song’s server answered with error {}",
                status.as_u16()
            );
            let body = answer.body_mut().with_config().limit(left.load(Relaxed));
            body.read_to_vec()
                .map_err(|_| anyhow!("The song stopped arriving"))?
        }
    };
    left.try_update(Relaxed, Relaxed, |left| {
        left.checked_sub(bytes.len() as u64)
    })
    .map_err(|_| anyhow!("The addon’s song is too large"))?;
    Ok(bytes)
}

/// Downloads every piece, a few at a time, keeping their order.
fn all(agent: &Agent, addresses: &[String], left: &AtomicU64) -> Result<Vec<Vec<u8>>> {
    let next = AtomicUsize::new(0);
    let work = || {
        let mut got = Vec::new();
        loop {
            let at = next.fetch_add(1, Relaxed);
            let Some(address) = addresses.get(at) else {
                return Ok::<_, anyhow::Error>(got);
            };
            match fetch(agent, address, left) {
                Ok(bytes) => got.push((at, bytes)),
                Err(why) => {
                    // The other downloads stop too.
                    next.store(addresses.len(), Relaxed);
                    return Err(why);
                }
            }
        }
    };
    let mut got = thread::scope(|scope| {
        let workers: Vec<_> = (0..AT_ONCE.min(addresses.len()))
            .map(|_| scope.spawn(work))
            .collect();
        let mut got = Vec::new();
        for worker in workers {
            let done = worker.join().map_err(|_| anyhow!(UNREADABLE))?;
            got.extend(done?);
        }
        Ok::<_, anyhow::Error>(got)
    })?;
    got.sort_by_key(|(at, _)| *at);
    Ok(got.into_iter().map(|(_, bytes)| bytes).collect())
}

/// One file from the header and the pieces: FLAC comes out as a `.flac`, the rest stays MP4.
fn assemble(pieces: &[Vec<u8>]) -> Result<Vec<u8>> {
    let (header, sound) = pieces.split_first().context(UNREADABLE)?;
    if let Some(whole) = flac::assemble(header, sound)? {
        return Ok(whole);
    }
    let mut out = header.clone();
    for piece in sound {
        for part in boxes(piece, 0, piece.len()) {
            if !matches!(&part.kind, b"styp" | b"sidx") {
                out.extend_from_slice(&piece[part.offset..part.end()]);
            }
        }
    }
    Ok(out)
}

/// An address as written in a list, from that list's own address.
fn join(base: Option<&Url>, reference: &str) -> Result<String> {
    let url = match Url::parse(reference) {
        Ok(url) => url,
        Err(_) => base.context(UNREADABLE)?.join(reference)?,
    };
    ensure!(
        matches!(url.scheme(), "https" | "http" | "data"),
        UNREADABLE
    );
    Ok(url.into())
}

/// One `NAME=value` of a playlist tag, without its quotes.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let (at, _) = tag.match_indices(name).find(|(at, _)| {
        (*at == 0 || tag[..*at].ends_with(',')) && tag[at + name.len()..].starts_with('=')
    })?;
    let value = &tag[at + name.len() + 1..];
    match value.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next(),
        None => value.split(',').next(),
    }
}

fn hls(text: &str, base: Option<&Url>) -> Result<Plan> {
    let lines: Vec<&str> = text.trim_start().lines().map(str::trim).collect();
    let starts = lines
        .first()
        .is_some_and(|line| line.starts_with("#EXTM3U"));
    ensure!(starts, UNREADABLE);
    let keys = lines.iter().filter_map(|line| {
        line.strip_prefix("#EXT-X-KEY:")
            .or_else(|| line.strip_prefix("#EXT-X-SESSION-KEY:"))
    });
    for key in keys {
        ensure!(attribute(key, "METHOD") == Some("NONE"), LOCKED);
    }
    let best = lines
        .windows(2)
        .filter_map(|pair| {
            let about = pair[0].strip_prefix("#EXT-X-STREAM-INF:")?;
            let speed = attribute(about, "BANDWIDTH").and_then(|b| b.parse::<u64>().ok());
            Some((speed.unwrap_or(0), pair[1]))
        })
        .max_by_key(|(speed, _)| *speed);
    if let Some((_, list)) = best {
        return Ok(Plan::List(join(base, list)?));
    }
    let map = lines
        .iter()
        .find_map(|line| line.strip_prefix("#EXT-X-MAP:"))
        .and_then(|map| attribute(map, "URI"))
        .context(UNREADABLE)?;
    let media: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    ensure!(!media.is_empty() && media.len() <= MOST_PIECES, UNREADABLE);
    // One file split into byte ranges is downloaded whole.
    if lines
        .iter()
        .any(|line| line.starts_with("#EXT-X-BYTERANGE"))
    {
        ensure!(media.iter().all(|piece| *piece == map), UNREADABLE);
        return Ok(Plan::Whole(join(base, map)?));
    }
    let pieces = [map].into_iter().chain(media);
    let pieces = pieces.map(|piece| join(base, piece));
    Ok(Plan::Pieces(pieces.collect::<Result<_>>()?))
}

fn child<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    node.children().find(|child| child.has_tag_name(name))
}

fn dash(text: &str, base: Option<&Url>) -> Result<Plan> {
    let list = Document::parse(text).context(UNREADABLE)?;
    let locked = list
        .descendants()
        .any(|node| node.has_tag_name("ContentProtection"));
    ensure!(!locked, LOCKED);
    let number = |node: Node, name: &str| node.attribute(name).and_then(|n| n.parse::<u64>().ok());
    let best = list
        .descendants()
        .filter(|node| node.has_tag_name("Representation"))
        .max_by_key(|node| number(*node, "bandwidth").unwrap_or(0))
        .context(UNREADABLE)?;
    // The representation, its set, its period and the whole list.
    let levels: Vec<Node> = best.ancestors().filter(Node::is_element).collect();
    let mut from = base.cloned();
    let mut moved = None;
    for level in levels.iter().rev() {
        let written = child(*level, "BaseURL").and_then(|node| node.text());
        if let Some(written) = written.map(str::trim).filter(|text| !text.is_empty()) {
            let next = join(from.as_ref(), written)?;
            from = Url::parse(&next).ok();
            moved = Some(next);
        }
    }
    let nearest = |name: &str| levels.iter().take(3).find_map(|level| child(*level, name));
    if let Some(template) = nearest("SegmentTemplate") {
        let id = best.attribute("id").unwrap_or_default();
        let bandwidth = best.attribute("bandwidth").unwrap_or_default();
        let initialization = template.attribute("initialization").context(UNREADABLE)?;
        let media = template.attribute("media").context(UNREADABLE)?;
        let mut at = number(template, "startNumber").unwrap_or(1);
        let mut pieces = vec![join(
            from.as_ref(),
            &expand(initialization, id, bandwidth, at, 0),
        )?];
        let mut push = |at: u64, time: u64| -> Result<()> {
            ensure!(pieces.len() <= MOST_PIECES, UNREADABLE);
            let piece = expand(media, id, bandwidth, at, time);
            pieces.push(join(from.as_ref(), &piece)?);
            Ok(())
        };
        if let Some(timeline) = child(template, "SegmentTimeline") {
            let mut time = 0_u64;
            for run in timeline.children().filter(|run| run.has_tag_name("S")) {
                time = number(run, "t").unwrap_or(time);
                let length = number(run, "d").unwrap_or(0);
                // A negative repeat ("until the end") is not supported, as in version 2.
                let repeats = run.attribute("r").map_or(Ok(0), str::parse::<u64>);
                for _ in 0..=repeats.context(UNREADABLE)?.min(MOST_PIECES as u64) {
                    push(at, time)?;
                    time = time.saturating_add(length);
                    at = at.saturating_add(1);
                }
            }
        } else {
            let scale = number(template, "timescale").unwrap_or(1);
            let length = number(template, "duration").unwrap_or(0);
            let whole = list.root_element().attribute("mediaPresentationDuration");
            let whole = seconds(whole.unwrap_or_default());
            ensure!(length > 0 && whole > 0.0, UNREADABLE);
            let count = (whole * scale as f64 / length as f64).ceil() as u64;
            for piece in 0..count.min(MOST_PIECES as u64 + 1) {
                push(at.saturating_add(piece), 0)?;
            }
        }
        ensure!(pieces.len() > 1, UNREADABLE);
        return Ok(Plan::Pieces(pieces));
    }
    if let Some(written) = nearest("SegmentList") {
        let header = child(written, "Initialization").and_then(|n| n.attribute("sourceURL"));
        let media = written
            .children()
            .filter_map(|node| node.attribute("media"))
            .take(MOST_PIECES);
        let pieces = [header.context(UNREADABLE)?].into_iter().chain(media);
        let pieces: Vec<String> = pieces
            .map(|piece| join(from.as_ref(), piece))
            .collect::<Result<_>>()?;
        ensure!(pieces.len() > 1, UNREADABLE);
        return Ok(Plan::Pieces(pieces));
    }
    moved.map(Plan::Whole).context(UNREADABLE)
}

/// Fills `$Number$` and the other names of a segment template, `$Number%05d$` with zeros.
fn expand(template: &str, id: &str, bandwidth: &str, number: u64, time: u64) -> String {
    let mut out = String::new();
    // The names sit between dollar signs: every other part.
    for (at, part) in template.split('$').enumerate() {
        if at % 2 == 0 {
            out += part;
            continue;
        }
        let (name, width) = part.split_once('%').unwrap_or((part, ""));
        let width = width.trim_end_matches('d').parse().unwrap_or(0).min(20);
        let value = match name {
            "RepresentationID" => id.to_owned(),
            "Bandwidth" => bandwidth.to_owned(),
            "Number" => number.to_string(),
            "Time" => time.to_string(),
            "" => "$".to_owned(),
            _ => format!("${part}$"),
        };
        out += &format!("{value:0>width$}");
    }
    out
}

/// The seconds of `PT1H2M3.5S`.
fn seconds(written: &str) -> f64 {
    let Some(time) = written.strip_prefix("PT") else {
        return 0.0;
    };
    let mut total = 0.0;
    let mut digits = String::new();
    for c in time.chars() {
        if c.is_ascii_digit() || c == '.' {
            digits.push(c);
            continue;
        }
        let number: f64 = digits.parse().unwrap_or(0.0);
        digits.clear();
        total += number
            * match c {
                'H' => 3600.0,
                'M' => 60.0,
                'S' => 1.0,
                _ => 0.0,
            };
    }
    total
}

#[cfg(test)]
mod tests;
