//! Phase 0 trial: can Rust alone find, stream, decode and play YouTube's sound?
//!
//!     cargo run --release -p trial-sound                      checks the 20 test songs, silently
//!     cargo run --release -p trial-sound -- play <song id>    plays one through the speakers

mod decode;
mod speaker;
mod stream;
mod youtube;

use std::time::Instant;

use anyhow::{Result, ensure};
use decode::{CHANNELS, Sound};
use stream::RemoteFile;

/// The same 20 songs as the Debug page in today's Ciel; the last two are age-restricted.
const SONGS: [&str; 20] = [
    "ZEcqHA7dbwM",
    "xUNqsfFUwhY",
    "h4R4aSIAG0A",
    "BSTsnWoslP4",
    "7CTJcHjkq0E",
    "ZVgHPSyEIqk",
    "J7p4bzqLvCw",
    "3YgtjHZyCIQ",
    "kIft-LUHHVA",
    "NJAv_7lHUIU",
    "FM2ykrYbzqg",
    "HaEYUJ2aRHs",
    "juRFjpB5Ppg",
    "RHR0tKRxiyY",
    "gI7hyn18Xn8",
    "4wOLVrGHiIU",
    "H4RELGc9su8",
    "Y3SKjM_2M5k",
    "Tq92D6wQ1mg",
    "HtVdAasjOgU",
];

fn main() -> Result<()> {
    let agent = youtube::agent();
    let visitor = youtube::visitor_id(&agent)?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["play", id] => play(&agent, &visitor, id, 0.5),
        ["play", id, volume] => play(&agent, &visitor, id, volume.parse()?),
        _ => {
            let mut passed = 0;
            for id in SONGS {
                match check(&agent, &visitor, id) {
                    Ok(report) => {
                        passed += 1;
                        println!("PASS  {id}  {report}");
                    }
                    Err(error) => println!("FAIL  {id}  {error:#}"),
                }
            }
            println!("{passed} of {} songs play to the end", SONGS.len());
            Ok(())
        }
    }
}

/// Starts the song, jumps to 60%, goes back and decodes all of it, then replays it.
fn check(agent: &ureq::Agent, visitor: &str, id: &str) -> Result<String> {
    let clock = Instant::now();
    let song = youtube::resolve(agent, visitor, id)?;
    let mut sound = Sound::open(RemoteFile::new(agent.clone(), song.url, song.bytes))?;
    sound.next()?;
    let start = clock.elapsed().as_millis();

    let clock = Instant::now();
    jump(&mut sound, song.seconds * 0.6)?;
    let jump_time = clock.elapsed().as_millis();

    jump(&mut sound, 0.0)?;
    let (mut samples, mut loudest) = (0, 0f32);
    while let Some((_, part)) = sound.next()? {
        samples += part.len();
        loudest = part.iter().fold(loudest, |most, s| most.max(s.abs()));
    }
    let heard = samples as f64 / (CHANNELS as f64 * sound.sample_rate as f64);
    ensure!(
        (heard - song.seconds).abs() < 0.5,
        "only {heard:.1} s of {:.1} s",
        song.seconds
    );
    ensure!(loudest > 0.05, "decoded to silence");

    jump(&mut sound, 0.0)?;
    let codec = sound.codec();
    Ok(format!(
        "{codec}  {heard:5.1} s  first sound {start:4} ms  jump {jump_time:4} ms"
    ))
}

fn jump(sound: &mut Sound, target: f64) -> Result<()> {
    sound.seek(target)?;
    let landed = sound.next()?.map_or(f64::INFINITY, |(at, _)| at);
    ensure!(
        (landed - target).abs() < 0.5,
        "asked for {target:.1} s, landed on {landed:.1} s"
    );
    Ok(())
}

fn play(agent: &ureq::Agent, visitor: &str, id: &str, volume: f32) -> Result<()> {
    let song = youtube::resolve(agent, visitor, id)?;
    let mut sound = Sound::open(RemoteFile::new(agent.clone(), song.url, song.bytes))?;
    let (_speakers, queue) = speaker::open(sound.sample_rate, volume)?;
    while let Some((at, part)) = sound.next()? {
        for &sample in part {
            queue.send(sample)?;
        }
        eprint!("\r{at:5.1} of {:.1} s", song.seconds);
    }
    Ok(())
}
