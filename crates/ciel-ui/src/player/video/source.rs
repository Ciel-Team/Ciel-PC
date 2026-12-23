//! Serves the page's `<video>` from YouTube's file in pieces, because YouTube slows
//! larger requests.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    thread,
};

use anyhow::{Context, Result};
use ciel_core::youtube::Stream;
use ciel_runtime::Runtime;
use dioxus::desktop::{
    use_asset_handler,
    wry::http::{Response, StatusCode, header},
};

use crate::state::use_runtime;

/// Where each video's file is, by song and height.
type Kept = Arc<Mutex<HashMap<(String, u32), Stream>>>;

/// Serves `/ciel-video/<song>/<height>`.
pub fn use_source() {
    let runtime = use_runtime();
    let kept = dioxus::prelude::use_hook(Kept::default);
    use_asset_handler("ciel-video", move |request, responder| {
        let path = request.uri().path().to_owned();
        let range = request
            .headers()
            .get(header::RANGE)
            .and_then(|range| range.to_str().ok())
            .map(str::to_owned);
        let (runtime, kept) = (runtime.clone(), kept.clone());
        thread::spawn(move || {
            responder.respond(
                answer(&runtime, &kept, &path, range.as_deref()).unwrap_or_else(|problem| {
                    eprintln!("music video {path}: {problem:#}");
                    let mut missing = Response::new(Vec::new());
                    *missing.status_mut() = StatusCode::NOT_FOUND;
                    missing
                }),
            );
        });
    });
}

/// The song and height a path names.
fn named(path: &str) -> Option<(&str, u32)> {
    let (id, height) = path.strip_prefix("/ciel-video/")?.split_once('/')?;
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    (id.len() == 11 && id.chars().all(plain)).then_some((id, height.parse().ok()?))
}

/// The first and past-the-last byte of "bytes=10-" or "bytes=10-19".
fn asked(range: Option<&str>) -> (u64, u64) {
    let pair = range
        .and_then(|range| range.strip_prefix("bytes="))
        .and_then(|range| range.split_once('-'));
    let (from, to) = pair.unwrap_or_default();
    let to = to
        .parse::<u64>()
        .map_or(u64::MAX, |last| last.saturating_add(1));
    (from.parse().unwrap_or(0), to)
}

fn answer(
    runtime: &Runtime,
    kept: &Kept,
    path: &str,
    range: Option<&str>,
) -> Result<Response<Vec<u8>>> {
    let (id, height) = named(path).context("no such video")?;
    let youtube = runtime.online().youtube()?;
    let key = (id.to_owned(), height);
    let known = kept
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&key)
        .cloned();
    let stream = match known {
        Some(stream) => stream,
        None => {
            let stream = youtube.video(id, height)?;
            kept.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(key.clone(), stream.clone());
            stream
        }
    };
    let (from, to) = asked(range);
    let to = to.min(stream.bytes);
    if from >= to {
        let mut past = Response::new(Vec::new());
        *past.status_mut() = StatusCode::RANGE_NOT_SATISFIABLE;
        return Ok(past);
    }
    let part = youtube.part(&stream, from, to).inspect_err(|_| {
        // Links stop working after some hours: the next ask gets a new one.
        kept.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&key);
    })?;
    let last = from + (part.len() as u64).saturating_sub(1);
    Ok(Response::builder()
        .status(StatusCode::PARTIAL_CONTENT)
        .header(header::CONTENT_TYPE, "video/mp4")
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, part.len())
        .header(
            header::CONTENT_RANGE,
            format!("bytes {from}-{last}/{}", stream.bytes),
        )
        .body(part)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_names_a_video_and_a_piece_of_it() {
        assert_eq!(
            named("/ciel-video/XFkzRNyygfk/720"),
            Some(("XFkzRNyygfk", 720))
        );
        assert_eq!(named("/ciel-video/../../x/720"), None);
        assert_eq!(named("/ciel-video/XFkzRNyygfk/tall"), None);
        assert_eq!(asked(Some("bytes=10-19")), (10, 20));
        assert_eq!(asked(Some("bytes=10-")), (10, u64::MAX));
        assert_eq!(asked(None), (0, u64::MAX));
    }
}
