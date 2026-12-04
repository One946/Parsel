//! The Dettatura state machine, scenario by scenario (#22).
//!
//! Each scenario is a table: at time `t`, event `e` must produce exactly the
//! effects listed. The scenarios are the 13 of the #6 prototype
//! (`prototypes/dictation-flow/index.html`), plus the edge cases of #6's
//! "Ciclo di una Dettatura" table.

use parsel_core::dictation::{
    Beep, Effect, EngineStatus, ErrorKind, Event, Indicator, InsertOutcome, Millis, Mode, Outcome,
    Settings, State, reduce,
};

use Effect::*;
use Event::*;

/// Runs `steps` from a fresh state and checks each step's effects.
fn run(state: State, steps: &[(Millis, Event, Vec<Effect>)]) -> State {
    let mut state = state;
    for (i, (now, event, expected)) in steps.iter().enumerate() {
        let (next, effects) = reduce(state, *now, event.clone());
        assert_eq!(
            &effects, expected,
            "step {i}: {event:?} at {now} ms produced the wrong effects"
        );
        state = next;
    }
    state
}

fn state(mode: Mode) -> State {
    State::new(Settings { mode, sound: true }, EngineStatus::Ready, true)
}

fn listening(latched: bool) -> Effect {
    ShowIndicator(Indicator::Listening {
        latched,
        seconds_left: None,
    })
}

fn outcome(o: Outcome) -> Effect {
    ShowIndicator(Indicator::Outcome(o))
}

fn start() -> Vec<Effect> {
    vec![
        StartRecording,
        CaptureEsc,
        Beep(Beep::Start),
        listening(false),
    ]
}

fn voice(ms: Millis) -> Event {
    AudioLevel { ms, voiced: true }
}

const TEXT: &str = "aggiungi un test per il parser";

#[test]
fn push_to_talk() {
    run(
        state(Mode::PushToTalk),
        &[
            (0, KeyDown, start()),
            (3000, voice(3000), vec![]),
            (
                3000,
                KeyUp,
                vec![
                    StopRecording,
                    Transcribe,
                    ShowIndicator(Indicator::Transcribing),
                ],
            ),
            (
                3800,
                TranscriptReady(TEXT.into()),
                vec![ReleaseEsc, Insert(TEXT.into())],
            ),
            (
                3850,
                InsertResult(InsertOutcome::Inserted),
                vec![outcome(Outcome::Inserted)],
            ),
            (4600, Tick, vec![]),
            (4650, Tick, vec![HideIndicator]),
        ],
    );
}

#[test]
fn accidental_press_is_too_short() {
    run(
        state(Mode::PushToTalk),
        &[
            (0, KeyDown, start()),
            (200, voice(200), vec![]),
            (
                200,
                KeyUp,
                vec![StopRecording, ReleaseEsc, outcome(Outcome::TooShort)],
            ),
            (1600, Tick, vec![]),
            (1700, Tick, vec![HideIndicator]),
        ],
    );
}

#[test]
fn silence_is_not_transcribed() {
    run(
        state(Mode::PushToTalk),
        &[
            (0, KeyDown, start()),
            (
                2000,
                AudioLevel {
                    ms: 2000,
                    voiced: false,
                },
                vec![],
            ),
            (3000, voice(200), vec![]),
            (
                3000,
                AudioLevel {
                    ms: 800,
                    voiced: false,
                },
                vec![],
            ),
            (
                3000,
                KeyUp,
                vec![StopRecording, ReleaseEsc, outcome(Outcome::Silence)],
            ),
            (5000, Tick, vec![HideIndicator]),
        ],
    );
}

#[test]
fn esc_cancels_while_listening() {
    run(
        state(Mode::PushToTalk),
        &[
            (0, KeyDown, start()),
            (2000, voice(2000), vec![]),
            (
                2000,
                Esc,
                vec![StopRecording, ReleaseEsc, outcome(Outcome::Cancelled)],
            ),
            // The hotkey is still held: auto-repeat and the release do nothing.
            (2100, KeyDown, vec![]),
            (2300, KeyUp, vec![]),
            (3000, Tick, vec![HideIndicator]),
        ],
    );
}

#[test]
fn esc_cancels_while_transcribing() {
    run(
        state(Mode::PushToTalk),
        &[
            (0, KeyDown, start()),
            (3000, voice(3000), vec![]),
            (
                3000,
                KeyUp,
                vec![
                    StopRecording,
                    Transcribe,
                    ShowIndicator(Indicator::Transcribing),
                ],
            ),
            (
                3200,
                Esc,
                vec![CancelTranscription, ReleaseEsc, outcome(Outcome::Cancelled)],
            ),
            // A result that still arrives is dropped.
            (3500, TranscriptReady(TEXT.into()), vec![]),
            (4200, Tick, vec![HideIndicator]),
        ],
    );
}

#[test]
fn toggle() {
    run(
        state(Mode::Toggle),
        &[
            (0, KeyDown, start()),
            (100, KeyUp, vec![listening(true)]),
            (6000, voice(5000), vec![]),
            (
                6000,
                KeyDown,
                vec![
                    StopRecording,
                    Transcribe,
                    ShowIndicator(Indicator::Transcribing),
                ],
            ),
            (6100, KeyUp, vec![]),
            (
                7000,
                TranscriptReady(TEXT.into()),
                vec![ReleaseEsc, Insert(TEXT.into())],
            ),
        ],
    );
}

#[test]
fn hybrid_tap_latches_and_hold_is_push_to_talk() {
    let transcribing = vec![
        StopRecording,
        Transcribe,
        ShowIndicator(Indicator::Transcribing),
    ];
    run(
        state(Mode::Hybrid),
        &[
            // Tap (200 ms): behaves as Toggle.
            (0, KeyDown, start()),
            (200, KeyUp, vec![listening(true)]),
            (3200, voice(3000), vec![]),
            (3200, KeyDown, transcribing.clone()),
            (3300, KeyUp, vec![]),
            (
                4000,
                TranscriptReady(TEXT.into()),
                vec![ReleaseEsc, Insert(TEXT.into())],
            ),
            (
                4050,
                InsertResult(InsertOutcome::Inserted),
                vec![outcome(Outcome::Inserted)],
            ),
            (5000, Tick, vec![HideIndicator]),
            // Hold (3 s): behaves as Push-to-talk.
            (6000, KeyDown, start()),
            (9000, voice(3000), vec![]),
            (9000, KeyUp, transcribing),
        ],
    );
}

#[test]
fn hybrid_is_the_default_mode() {
    assert_eq!(Settings::default().mode, Mode::Hybrid);
}

#[test]
fn hotkey_is_ignored_while_transcribing() {
    run(
        state(Mode::PushToTalk),
        &[
            (0, KeyDown, start()),
            (2000, voice(2000), vec![]),
            (
                2000,
                KeyUp,
                vec![
                    StopRecording,
                    Transcribe,
                    ShowIndicator(Indicator::Transcribing),
                ],
            ),
            (2200, KeyDown, vec![]),
            (2700, KeyUp, vec![]),
            (
                3000,
                TranscriptReady(TEXT.into()),
                vec![ReleaseEsc, Insert(TEXT.into())],
            ),
            // Nor while the text is being inserted.
            (3010, KeyDown, vec![]),
            (3020, KeyUp, vec![]),
            (
                3050,
                InsertResult(InsertOutcome::Inserted),
                vec![outcome(Outcome::Inserted)],
            ),
        ],
    );
}

#[test]
fn hotkey_during_an_outcome_starts_a_new_dictation() {
    run(
        state(Mode::PushToTalk),
        &[
            (0, KeyDown, start()),
            (
                200,
                KeyUp,
                vec![StopRecording, ReleaseEsc, outcome(Outcome::TooShort)],
            ),
            (500, KeyDown, start()),
        ],
    );
}

#[test]
fn clipboard_fallback_is_shown_for_four_seconds() {
    run(
        state(Mode::PushToTalk),
        &[
            (0, KeyDown, start()),
            (3000, voice(3000), vec![]),
            (
                3000,
                KeyUp,
                vec![
                    StopRecording,
                    Transcribe,
                    ShowIndicator(Indicator::Transcribing),
                ],
            ),
            (
                4000,
                TranscriptReady(TEXT.into()),
                vec![ReleaseEsc, Insert(TEXT.into())],
            ),
            // e.g. the focused window is elevated, or the mode is clipboard-only.
            (
                4100,
                InsertResult(InsertOutcome::Copied),
                vec![outcome(Outcome::Copied)],
            ),
            (8000, Tick, vec![]),
            (8100, Tick, vec![HideIndicator]),
        ],
    );
}

#[test]
fn records_while_the_engine_loads_and_transcribes_when_ready() {
    run(
        State::new(Settings::default(), EngineStatus::Loading, true),
        &[
            (0, KeyDown, start()),
            (3000, voice(3000), vec![]),
            (
                3000,
                KeyUp,
                vec![StopRecording, ShowIndicator(Indicator::WaitingForEngine)],
            ),
            (
                6000,
                Engine(EngineStatus::Ready),
                vec![Transcribe, ShowIndicator(Indicator::Transcribing)],
            ),
            (
                7000,
                TranscriptReady(TEXT.into()),
                vec![ReleaseEsc, Insert(TEXT.into())],
            ),
        ],
    );
}

fn error(kind: ErrorKind) -> Vec<Effect> {
    vec![Beep(Beep::Error), outcome(Outcome::Error(kind))]
}

#[test]
fn missing_model_does_not_record_and_opens_settings() {
    let mut expected = error(ErrorKind::ModelMissing);
    expected.push(OpenModelSettings);
    run(
        State::new(Settings::default(), EngineStatus::ModelMissing, true),
        &[
            (0, KeyDown, expected),
            (100, KeyUp, vec![]),
            (3000, Tick, vec![HideIndicator]),
        ],
    );
}

#[test]
fn microphone_missing_then_unplugged_mid_dictation() {
    run(
        State::new(
            Settings {
                mode: Mode::PushToTalk,
                sound: true,
            },
            EngineStatus::Ready,
            false,
        ),
        &[
            // No microphone: immediate error.
            (0, KeyDown, error(ErrorKind::NoMicrophone)),
            (100, KeyUp, vec![]),
            (3000, Tick, vec![HideIndicator]),
            // Plugged back in, then unplugged after 2 s of speech: transcribe
            // what was captured.
            (4000, MicPlugged, vec![]),
            (5000, KeyDown, start()),
            (7000, voice(2000), vec![]),
            (
                7000,
                MicUnplugged,
                vec![
                    StopRecording,
                    Transcribe,
                    ShowIndicator(Indicator::Transcribing),
                ],
            ),
            (7100, KeyUp, vec![]),
        ],
    );
}

#[test]
fn microphone_unplugged_before_half_a_second_is_an_error() {
    let mut expected = vec![StopRecording, ReleaseEsc];
    expected.extend(error(ErrorKind::MicUnplugged));
    run(
        state(Mode::PushToTalk),
        &[
            (0, KeyDown, start()),
            (300, voice(300), vec![]),
            (300, MicUnplugged, expected),
            (400, KeyUp, vec![]),
            // Unplugged while idle: the next press reports it.
            (4000, Tick, vec![HideIndicator]),
            (5000, KeyDown, error(ErrorKind::NoMicrophone)),
        ],
    );
}

#[test]
fn sixty_second_limit_warns_then_stops_and_transcribes() {
    let left = |s| {
        vec![ShowIndicator(Indicator::Listening {
            latched: true,
            seconds_left: Some(s),
        })]
    };
    run(
        state(Mode::Toggle),
        &[
            (0, KeyDown, start()),
            (100, KeyUp, vec![listening(true)]),
            (30_000, voice(30_000), vec![]),
            (49_900, Tick, vec![]),
            (50_000, Tick, left(10)),
            (50_500, Tick, vec![]),
            (51_000, Tick, left(9)),
            (59_000, Tick, left(1)),
            (59_900, Tick, vec![]),
            (
                60_000,
                Tick,
                vec![
                    StopRecording,
                    Transcribe,
                    ShowIndicator(Indicator::Transcribing),
                ],
            ),
        ],
    );
}

/// Runs a push-to-talk Dettatura of 3 s up to the transcription.
fn until_transcribing(settings: Settings) -> State {
    let mut s = State::new(settings, EngineStatus::Ready, true);
    for (now, event) in [(0, KeyDown), (3000, voice(3000)), (3000, KeyUp)] {
        s = reduce(s, now, event).0;
    }
    s
}

const PTT: Settings = Settings {
    mode: Mode::PushToTalk,
    sound: true,
};

#[test]
fn engine_failure_is_an_error() {
    let mut expected = vec![ReleaseEsc];
    expected.extend(error(ErrorKind::EngineFailed));
    run(
        until_transcribing(PTT),
        &[(3500, TranscriptFailed("out of memory".into()), expected)],
    );
}

#[test]
fn empty_transcript_counts_as_silence() {
    run(
        until_transcribing(PTT),
        &[(
            3500,
            TranscriptReady("  ".into()),
            vec![ReleaseEsc, outcome(Outcome::Silence)],
        )],
    );
}

#[test]
fn insert_failure_is_an_error() {
    run(
        until_transcribing(PTT),
        &[
            (
                3500,
                TranscriptReady(TEXT.into()),
                vec![ReleaseEsc, Insert(TEXT.into())],
            ),
            (
                3600,
                InsertResult(InsertOutcome::Failed),
                error(ErrorKind::InsertFailed),
            ),
        ],
    );
}

#[test]
fn no_beeps_with_sound_off() {
    let quiet = Settings {
        mode: Mode::PushToTalk,
        sound: false,
    };
    run(
        State::new(quiet, EngineStatus::Ready, false),
        &[
            (
                0,
                KeyDown,
                vec![outcome(Outcome::Error(ErrorKind::NoMicrophone))],
            ),
            (100, KeyUp, vec![]),
            (4000, MicPlugged, vec![]),
            (
                4000,
                KeyDown,
                vec![StartRecording, CaptureEsc, listening(false)],
            ),
        ],
    );
}

#[test]
fn settings_change_applies_to_the_next_press() {
    run(
        state(Mode::PushToTalk),
        &[
            (
                0,
                SettingsChanged(Settings {
                    mode: Mode::Toggle,
                    sound: true,
                }),
                vec![],
            ),
            (100, KeyDown, start()),
            (200, KeyUp, vec![listening(true)]),
        ],
    );
}

#[test]
fn model_lost_while_waiting_for_the_engine_is_an_error() {
    let mut expected = vec![ReleaseEsc];
    expected.extend(error(ErrorKind::ModelMissing));
    expected.push(OpenModelSettings);
    run(
        State::new(PTT, EngineStatus::Loading, true),
        &[
            (0, KeyDown, start()),
            (3000, voice(3000), vec![]),
            (
                3000,
                KeyUp,
                vec![StopRecording, ShowIndicator(Indicator::WaitingForEngine)],
            ),
            (4000, Engine(EngineStatus::ModelMissing), expected),
        ],
    );
}

#[test]
fn model_lost_while_recording_is_an_error_when_the_recording_ends() {
    // The model failed to reload while the user spoke (#27): nothing will
    // transcribe, so the Dettatura must not wait for the Motore.
    let mut expected = vec![StopRecording, ReleaseEsc];
    expected.extend(error(ErrorKind::ModelMissing));
    expected.push(OpenModelSettings);
    run(
        State::new(PTT, EngineStatus::Ready, true),
        &[
            (0, KeyDown, start()),
            (500, Engine(EngineStatus::Loading), vec![]),
            (1500, Engine(EngineStatus::ModelMissing), vec![]),
            (3000, voice(3000), vec![]),
            (3000, KeyUp, expected),
        ],
    );
}

#[test]
fn busy_from_the_recording_to_the_insertion() {
    let s = state(Mode::PushToTalk);
    assert!(!s.busy());
    let (s, _) = reduce(s, 0, KeyDown);
    assert!(s.busy());
    let (s, _) = reduce(s, 3000, voice(3000));
    let (s, _) = reduce(s, 3000, KeyUp);
    assert!(s.busy());
    let (s, _) = reduce(s, 3500, TranscriptReady(TEXT.into()));
    assert!(s.busy(), "inserting");
    let (s, _) = reduce(s, 3600, InsertResult(InsertOutcome::Inserted));
    assert!(!s.busy(), "showing the outcome");
}

#[test]
fn gate_matches_the_thresholds() {
    use parsel_core::dictation::{MIN_AUDIO_MS, MIN_VOICE_MS, gate};
    assert_eq!(gate(MIN_AUDIO_MS - 1, 10_000), Some(Outcome::TooShort));
    assert_eq!(gate(MIN_AUDIO_MS, MIN_VOICE_MS - 1), Some(Outcome::Silence));
    assert_eq!(gate(MIN_AUDIO_MS, MIN_VOICE_MS), None);
    assert_eq!(gate(10_000, 0), Some(Outcome::Silence));
}
