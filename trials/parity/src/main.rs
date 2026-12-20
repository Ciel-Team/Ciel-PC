//! Do the Rust analyser and Ciel Android's C++ give the same numbers on the same songs?
//!
//! `cargo run -p trial-parity --release -- <song file or YouTube id>...`
//! Both get the same mono sound at Android's 11,025 Hz; every number they give is
//! compared, and the biggest gap in each is printed.
#![allow(unsafe_code)]

use std::{ffi::CStr, os::raw::c_char};

use anyhow::{Context, Result};
use ciel_audio::analysis::{analyse, resample::resample};
use serde_json::Value;

unsafe extern "C" {
    fn android_analyse(samples: *const f32, count: usize, rate: f64, duration: f64) -> *mut c_char;
    fn android_resample(
        input: *const f32,
        count: usize,
        from: f64,
        to: f64,
        length: *mut usize,
    ) -> *mut f32;
    fn android_free(pointer: *mut std::ffi::c_void);
}

const RATE: f64 = 11025.0;

fn android(samples: &[f32], duration: f64) -> Result<Value> {
    // SAFETY: the C++ copies the samples and hands back a string it allocated with malloc.
    let text = unsafe {
        let json = android_analyse(samples.as_ptr(), samples.len(), RATE, duration);
        let text = CStr::from_ptr(json).to_string_lossy().into_owned();
        android_free(json.cast());
        text
    };
    Ok(serde_json::from_str(&text)?)
}

fn android_resampled(samples: &[f32], from: f64) -> Vec<f32> {
    let mut length = 0;
    // SAFETY: as above; `length` floats come back.
    unsafe {
        let out = android_resample(samples.as_ptr(), samples.len(), from, RATE, &mut length);
        let copy = std::slice::from_raw_parts(out, length).to_vec();
        android_free(out.cast());
        copy
    }
}

/// Every place the two answers differ: a number by more than `tolerance`, or anything else.
fn differences(path: &str, rust: &Value, cpp: &Value, out: &mut Vec<(String, String)>) {
    match (rust, cpp) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (
                a.as_f64().unwrap_or(f64::NAN),
                b.as_f64().unwrap_or(f64::NAN),
            );
            if (a - b).abs() > 1e-6 * a.abs().max(b.abs()).max(1.0) {
                out.push((path.to_owned(), format!("{a} vs {b}")));
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                out.push((
                    path.to_owned(),
                    format!("{} vs {} entries", a.len(), b.len()),
                ));
            }
            for (i, (a, b)) in a.iter().zip(b).enumerate() {
                differences(&format!("{path}[{i}]"), a, b, out);
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            for (key, b) in b {
                match a.get(key) {
                    Some(a) => differences(&format!("{path}.{key}"), a, b, out),
                    None => out.push((format!("{path}.{key}"), "missing in Rust".into())),
                }
            }
        }
        (a, b) if a != b => out.push((path.to_owned(), format!("{a} vs {b}"))),
        _ => {}
    }
}

fn sound(name: &str) -> Result<Vec<u8>> {
    if std::path::Path::new(name).exists() {
        return Ok(std::fs::read(name)?);
    }
    // shortcut: a fresh connection when YouTube refuses one, until the reconnect fix lands.
    for _ in 0..4 {
        match ciel_core::youtube::YouTube::connect()?.read_m4a(name) {
            Ok(bytes) => return Ok(bytes),
            Err(problem) => eprintln!("{name}: {problem}, trying again"),
        }
    }
    anyhow::bail!("{name}: YouTube kept refusing")
}

fn main() -> Result<()> {
    let names: Vec<String> = std::env::args().skip(1).collect();
    anyhow::ensure!(!names.is_empty(), "name some song files or YouTube ids");
    let (mut same, mut total) = (0, 0);
    for name in &names {
        let bytes = sound(name)?;
        let frames = ciel_audio::decode_all(std::io::Cursor::new(bytes)).context("decoding")?;
        let mono: Vec<f32> = frames.iter().map(|[l, r]| (l + r) * 0.5).collect();
        let decoded = f64::from(ciel_audio::RATE);
        let duration = mono.len() as f64 / decoded;
        let ours = resample(&mono, decoded, RATE);
        let theirs = android_resampled(&mono, decoded);
        let gap = ours
            .iter()
            .zip(&theirs)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        let started = std::time::Instant::now();
        let rust = serde_json::to_value(analyse(&theirs, RATE, duration))?;
        let rust_time = started.elapsed();
        let started = std::time::Instant::now();
        let cpp = android(&theirs, duration)?;
        let cpp_time = started.elapsed();
        let mut found = Vec::new();
        differences("", &rust, &cpp, &mut found);
        println!(
            "{name}: {:.0} s, {} BPM, {}; resampled {} vs {} samples, widest gap {gap:.2e}; Rust {rust_time:.2?}, C++ {cpp_time:.2?}",
            duration,
            cpp["bpm"],
            cpp["key"],
            ours.len(),
            theirs.len(),
        );
        for (path, what) in found.iter().take(12) {
            println!("    {path}: {what}");
        }
        if found.is_empty() {
            println!("    every number the same");
            same += 1;
        } else {
            println!("    {} differences", found.len());
        }
        total += 1;
    }
    println!("{same} of {total} songs the same");
    Ok(())
}
