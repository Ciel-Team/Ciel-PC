use super::*;

/// A steady song: loud throughout, a grid from 0.5 s, the vocal mask covering the parts
/// the loops are looked for in, sung where `sung` says.
fn song(key: &str, bpm: f64, duration: f64, sung: &[(f64, f64)]) -> (Track, Region) {
    let beat = 60.0 / bpm;
    let fps = 10.0;
    let vocals = [0.0, duration - 70.0]
        .iter()
        .map(|&start| VocalWindow {
            start_sec: start,
            fps,
            curve: (0..700)
                .map(|i| f64::from(i) / fps + start)
                .map(|t| {
                    if sung.iter().any(|(a, b)| t >= *a && t < *b) {
                        0.8
                    } else {
                        0.05
                    }
                })
                .collect(),
        })
        .collect();
    let track = Track {
        key: key.into(),
        duration_sec: duration,
        bpm: Some(bpm),
        beat_interval_sec: Some(beat),
        first_downbeat_sec: Some(0.5),
        grid_confidence: 0.9,
        vocals,
        ..Track::default()
    };
    let rate = RATE as usize;
    let frames: Vec<Frame> = (0..(duration as usize * rate))
        .map(|i| [if i % 7 < 3 { 0.3 } else { -0.3 }; 2])
        .collect();
    (
        track,
        Region {
            start_sec: 0.0,
            duration,
            frames,
        },
    )
}

#[test]
fn loops_instrumental_bars_at_both_ends_and_ramps_between_them() {
    let (out, out_region) = song("out", 120.0, 200.0, &[(150.0, 192.0)]);
    let (inn, in_region) = song("in", 126.0, 180.0, &[(0.0, 9.0)]);
    let plan = plan_loop_mix(&out, &out_region, &inn, &in_region, 100.0, None, None).unwrap();
    // the latest clean 4 bars before the singing at 150 s, with a beat of air before it
    assert_eq!(plan.out.bars, 4);
    assert!(
        plan.out.loop_.1 <= 150.0 && plan.out.loop_.1 > 145.0,
        "{:?}",
        plan.out
    );
    // the incoming loop clear of the opening's singing and the beat before it
    assert!(
        plan.in_.loop_.0 - 60.0 / 126.0 >= 9.0 && plan.in_.loop_.0 < 12.0,
        "{:?}",
        plan.in_
    );
    assert_eq!(plan.fold, 1.0);
    assert_eq!(plan.ramp_bars, 3);
    let times = plan.times();
    assert!(times.beats.windows(2).all(|w| w[1] > w[0]));
    assert!(times.handoff < times.release && times.release < times.element);
    // the incoming loop wraps exactly on its own start
    let beat_16 = plan.beat_input(false, 16);
    assert!((beat_16.0 - plan.in_.loop_.0).abs() < 1e-9);
    assert!((plan.position(&times, true, 0.0).unwrap() - plan.out.loop_.0).abs() < 1e-9);
    assert_eq!(plan.position(&times, true, times.release), None);
}

#[test]
fn never_loops_a_word_and_leaves_music_videos_alone() {
    let (out, out_region) = song("out", 120.0, 200.0, &[(100.0, 200.0)]);
    let (inn, in_region) = song("in", 120.0, 180.0, &[]);
    assert_eq!(
        plan_loop_mix(&out, &out_region, &inn, &in_region, 100.0, None, None),
        None
    );
    let (out, out_region) = song("out", 120.0, 200.0, &[]);
    // the lyrics have the last word, over the mask
    let lyrics: SungSpans = vec![(160.0, 199.0)];
    let plan = plan_loop_mix(
        &out,
        &out_region,
        &inn,
        &in_region,
        100.0,
        Some(&lyrics),
        None,
    )
    .unwrap();
    assert!(
        plan.out.loop_.1 <= 160.0
            && plan.out.loop_.1 > 155.0
            && plan.out.checked_by == CheckedBy::Lyrics,
        "{:?}",
        plan.out
    );
    let video = Track {
        music_video: true,
        ..inn.clone()
    };
    assert_eq!(
        plan_loop_mix(&out, &out_region, &video, &in_region, 100.0, None, None),
        None
    );
}

#[test]
fn double_time_folds() {
    let (out, out_region) = song("out", 70.0, 200.0, &[]);
    let (inn, in_region) = song("in", 140.0, 180.0, &[]);
    let plan = plan_loop_mix(&out, &out_region, &inn, &in_region, 100.0, None, None).unwrap();
    assert_eq!((plan.fold, plan.ramp_bars), (2.0, 2));
    assert_eq!(plan.total_bars.fract(), 0.0);
}

#[test]
fn lines_become_padded_sung_spans() {
    let line = |time_ms, end_ms| Line {
        time_ms,
        end_ms,
        blank: false,
    };
    let spans = sung_spans(&[
        line(5000, None),
        line(1000, Some(3000)),
        Line {
            time_ms: 4000,
            end_ms: None,
            blank: true,
        },
        line(30_000, None),
    ]);
    assert_eq!(spans, vec![(0.85, 3.35), (4.85, 15.35), (29.85, 40.35)]);
}
