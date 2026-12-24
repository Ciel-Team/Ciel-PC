//! Runs a whole mix through the mixer and checks that the two songs' beats line up.

use std::sync::{
    Arc,
    mpsc::{Sender, channel},
};

use super::*;
use crate::{
    automix::{Now, Track, plan},
    mix::{Heard, Mixer, Order},
};

/// Clicks on one side (0 left, 1 right) on a grid from `downbeat`, `seconds` long.
fn clicks(side: usize, bpm: f64, downbeat: f64, seconds: f64) -> Vec<Frame> {
    let rate = f64::from(RATE);
    let beat = 60.0 / bpm;
    (0..(seconds * rate) as usize)
        .map(|i| {
            let t = i as f64 / rate - downbeat;
            let on = t >= 0.0 && (t % beat) * rate < 48.0;
            let mut frame = [0.0; 2];
            frame[side] = if on { 0.9 } else { 0.0 };
            frame
        })
        .collect()
}

fn voice(frames: &[Frame]) -> Voice {
    let (send, receive) = channel();
    frames.iter().for_each(|f| send.send(*f).unwrap());
    Voice {
        frames: receive,
        heard: Arc::new(Heard::default()),
        start: 0,
    }
}

fn song(bpm: f64, downbeat: f64) -> Track {
    Track {
        duration_sec: 120.0,
        bpm: Some(bpm),
        beat_interval_sec: Some(60.0 / bpm),
        first_downbeat_sec: Some(downbeat),
        grid_confidence: 0.9,
        intro_end_sec: Some(10.0),
        outro_start_sec: Some(100.0),
        ..Track::default()
    }
}

/// Where the clicks on `side` are, from the first loud frame of each.
fn onsets(out: &[Frame], side: usize, threshold: f32) -> Vec<f64> {
    let mut found = Vec::new();
    let mut quiet = 0;
    for (i, frame) in out.iter().enumerate() {
        if frame[side].abs() > threshold && quiet > 2000 {
            found.push(i as f64 / f64::from(RATE));
            quiet = 0;
        }
        quiet = if frame[side].abs() > threshold {
            0
        } else {
            quiet + 1
        };
    }
    found
}

#[test]
fn a_blend_lands_the_incoming_beats_on_the_outgoing_ones() {
    let (from, to) = (song(124.0, 0.5), song(118.0, 0.3));
    let plan = plan(
        &from,
        &to,
        16.0,
        Now {
            position: 0.0,
            rate: 1.0,
            ahead: 0.0,
        },
        false,
    );
    assert_eq!(plan.style, Style::Blend);
    let lead = Deck::lead();
    let incoming = clicks(1, 118.0, 0.3, 120.0);
    let opened = ((plan.mix_in - lead) * f64::from(RATE)).round() as usize;
    let deck = Deck::song(voice(&incoming[opened..]), plan.rate, 0);
    let start_at = (plan.mix_out * f64::from(RATE)).round() as u64;
    let (mix, clock) = Mix::blend(plan.clone(), Incoming::stretched(deck), start_at);
    let (orders, receive): (Sender<Order>, _) = channel();
    let mut mixer = Mixer::new(receive);
    orders
        .send(Order::Play(voice(&clicks(0, 124.0, 0.5, 120.0))))
        .unwrap();
    orders.send(Order::Volume(1.0)).unwrap();
    orders.send(Order::Mix(Box::new(mix))).unwrap();
    let length = ((plan.mix_out + plan.duration) * f64::from(RATE)) as usize;
    let mut out = vec![0.0; length * 2];
    mixer.fill(&mut out);
    let out: Vec<Frame> = out.chunks(2).map(|c| [c[0], c[1]]).collect();
    assert!((clock.seconds().unwrap() - plan.duration).abs() < 0.01);
    // The second half of the blend, where both songs are clearly heard.
    let from_t = plan.mix_out + plan.duration / 2.0;
    let beats: Vec<f64> = onsets(&out, 0, 0.1)
        .into_iter()
        .filter(|t| *t > from_t)
        .collect();
    let coming: Vec<f64> = onsets(&out, 1, 0.1)
        .into_iter()
        .filter(|t| *t > from_t)
        .collect();
    assert!(
        beats.len() > 20 && coming.len() > 20,
        "{} {}",
        beats.len(),
        coming.len()
    );
    let mut worst: f64 = 0.0;
    for t in &coming {
        let beat = 60.0 / 124.0;
        let k = ((t - 0.5) / beat).round();
        let nearest = (0.5 + k * beat - t).abs();
        assert!(
            nearest < 0.010,
            "an incoming beat at {t:.3} s is {:.1} ms off",
            nearest * 1000.0
        );
        worst = worst.max(nearest);
    }
    println!(
        "{} incoming beats, the furthest {:.2} ms off",
        coming.len(),
        worst * 1000.0
    );
}

/// The middle song is still in its deck when its own turn to leave comes.
#[test]
fn the_mix_after_a_stretched_one_lands_on_the_beat_too() {
    let frames = |seconds: f64| (seconds * f64::from(RATE)).round() as u64;
    let (first, middle, last) = (song(124.0, 0.5), song(118.0, 0.3), song(118.0, 0.7));
    let start = Now {
        position: 0.0,
        rate: 1.0,
        ahead: 0.0,
    };
    let (one, two) = (
        plan(&first, &middle, 4.0, start, false),
        plan(&middle, &last, 4.0, start, false),
    );
    let opened = one.mix_in - Deck::lead();
    let sound = clicks(0, 118.0, 0.3, 120.0);
    let deck = Deck::song(voice(&sound[frames(opened) as usize..]), one.rate, 0);
    let (mix, _) = Mix::blend(one.clone(), Incoming::stretched(deck), frames(one.mix_out));
    let (orders, receive): (Sender<Order>, _) = channel();
    let mut mixer = Mixer::new(receive);
    let silence = vec![[0.0; 2]; frames(120.0) as usize];
    orders.send(Order::Play(voice(&silence))).unwrap();
    orders.send(Order::Volume(1.0)).unwrap();
    orders.send(Order::Mix(Box::new(mix))).unwrap();
    let mut before = vec![0.0; frames(one.mix_out + one.duration + 30.0) as usize * 2];
    mixer.fill(&mut before);

    let sound = clicks(1, 118.0, 0.7, 120.0);
    let deck = Deck::song(
        voice(&sound[frames(two.mix_in - Deck::lead()) as usize..]),
        two.rate,
        0,
    );
    let start_at = frames(two.mix_out - opened + Deck::lag(1.0));
    let (mix, clock) = Mix::blend(two.clone(), Incoming::stretched(deck), start_at);
    orders.send(Order::Mix(Box::new(mix))).unwrap();
    let mut out = vec![0.0; frames(60.0) as usize * 2];
    while clock.seconds().is_none_or(|t| t < two.duration / 4.0) {
        mixer.fill(&mut out[..128]);
    }
    let left = frames(two.duration / 2.0) as usize;
    mixer.fill(&mut out[..left * 2]);
    let heard: Vec<Frame> = out[..left * 2].chunks(2).map(|c| [c[0], c[1]]).collect();
    let (leaving, coming) = (onsets(&heard, 0, 0.1), onsets(&heard, 1, 0.1));
    assert!(leaving.len() > 4 && coming.len() > 4);
    let nearest = |t: &f64| {
        let gaps = leaving.iter().map(|beat| (beat - t).abs());
        gaps.fold(f64::MAX, f64::min)
    };
    // The first or last beat's partner may fall outside what was recorded.
    let inside = &coming[1..coming.len() - 1];
    let worst = inside.iter().map(nearest).fold(0.0, f64::max);
    assert!(worst < 0.010, "{:.1} ms off", worst * 1000.0);
}

/// The player waits for a mix to be over before it moves on by itself.
#[test]
fn a_mix_is_over_even_when_the_song_ran_out_before_it() {
    let frames = |seconds: f64| (seconds * f64::from(RATE)) as u64;
    // A song with time to spare, then one that ends before the mix was due.
    for (first_seconds, start_at) in [(3.0, 0), (0.5, frames(2.0))] {
        let plan = Plan {
            style: Style::Crossfade,
            mix_out: 0.0,
            mix_in: 0.0,
            duration: 1.0,
            rate: 1.0,
            swap_db: 0.0,
            bar: 0.5,
            reason: None,
        };
        let sound = vec![[0.1; 2]; frames(3.0) as usize];
        let (orders, receive): (Sender<Order>, _) = channel();
        let mut mixer = Mixer::new(receive);
        let first = voice(&sound[..frames(first_seconds) as usize]);
        orders.send(Order::Play(first)).unwrap();
        let (mix, clock) = Mix::blend(plan, Incoming::plain(voice(&sound)), start_at);
        orders.send(Order::Mix(Box::new(mix))).unwrap();
        mixer.fill(&mut vec![0.0; frames(3.0) as usize * 2]);
        assert!(clock.over(), "{first_seconds} s: {:?}", clock.seconds());
    }
}
