//! Voice levels from raw samples (#23).

use parsel_core::audio::{FRAME_MS, Level, LevelMeter};

const RATE: u32 = 48_000;
/// Samples in one frame at [`RATE`].
const FRAME: usize = (RATE as usize) * (FRAME_MS as usize) / 1000;

fn tone(len: usize, amplitude: f32) -> Vec<f32> {
    (0..len)
        .map(|i| amplitude * (i as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin())
        .collect()
}

#[test]
fn speech_is_voiced_and_silence_is_not() {
    let mut meter = LevelMeter::new(RATE);
    let mut samples = tone(FRAME, 0.2);
    samples.extend(tone(FRAME, 0.002)); // a quiet room, about -57 dBFS
    samples.extend(vec![0.0; FRAME]);

    let levels = meter.push(&samples);
    let voiced: Vec<bool> = levels.iter().map(|l| l.voiced).collect();
    assert_eq!(voiced, [true, false, false]);
    assert!(levels.iter().all(|l| l.ms == FRAME_MS));
}

#[test]
fn partial_frames_wait_for_the_next_push() {
    let mut meter = LevelMeter::new(RATE);
    let samples = tone(FRAME * 2, 0.2);

    let voiced = Level {
        ms: FRAME_MS,
        voiced: true,
    };

    assert!(meter.push(&samples[..FRAME / 2]).is_empty());
    // Completes the first frame; the second stays half full.
    assert_eq!(meter.push(&samples[FRAME / 2..FRAME * 3 / 2]), vec![voiced]);
    assert_eq!(meter.push(&samples[FRAME * 3 / 2..]), vec![voiced]);
}

#[test]
fn reset_drops_a_partial_frame() {
    let mut meter = LevelMeter::new(RATE);
    meter.push(&tone(FRAME - 10, 0.2));
    meter.reset();
    assert!(meter.push(&[0.0; 10]).is_empty());
    assert_eq!(
        meter.push(&vec![0.0; FRAME - 10]),
        vec![Level {
            ms: FRAME_MS,
            voiced: false
        }]
    );
}

#[test]
fn ten_seconds_add_up() {
    let mut meter = LevelMeter::new(16_000);
    let levels = meter.push(&vec![0.5; 16_000 * 10]);
    let total: u64 = levels.iter().map(|l| l.ms).sum();
    // 333 full 30 ms frames; the last 10 ms wait for more audio.
    assert_eq!(total, 9990);
}
