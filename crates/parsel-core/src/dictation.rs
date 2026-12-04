//! The Dettatura state machine (#6, #22).
//!
//! A pure reducer: [`reduce`] takes the current [`State`], the time and an
//! [`Event`], and returns the next state plus the [`Effect`]s the app must
//! carry out (open the microphone, transcribe, paste, show the Indicatore...).
//! Time only enters through the `now` argument, so tests run on virtual time.

/// Milliseconds on a monotonic clock. The origin does not matter.
pub type Millis = u64;

/// How the hotkey starts and stops a Dettatura.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// Tap = Toggle, hold = Push-to-talk. The default.
    #[default]
    Hybrid,
    PushToTalk,
    Toggle,
}

/// User settings the state machine reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub mode: Mode,
    /// Beep at the start of a recording and on errors.
    pub sound: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::default(),
            sound: true,
        }
    }
}

/// Whether the Motore can transcribe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineStatus {
    Ready,
    /// The model is loading into memory: record anyway, transcribe later.
    Loading,
    /// No model on disk.
    ModelMissing,
}

/// What happened, as reported by the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The hotkey went down. Auto-repeat while held is ignored.
    KeyDown,
    KeyUp,
    Esc,
    /// Time passed. The app sends it regularly (e.g. every 100 ms).
    Tick,
    /// `ms` of audio were captured; `voiced` if they were above the voice
    /// threshold.
    AudioLevel {
        ms: Millis,
        voiced: bool,
    },
    Engine(EngineStatus),
    MicPlugged,
    MicUnplugged,
    TranscriptReady(String),
    TranscriptFailed(String),
    InsertResult(InsertOutcome),
    SettingsChanged(Settings),
}

/// How an [`Effect::Insert`] went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertOutcome {
    /// Pasted or typed into the focused window.
    Inserted,
    /// Fallback appunti: the text is on the clipboard for the user to paste.
    Copied,
    Failed,
}

/// What the app must do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    StartRecording,
    StopRecording,
    /// Transcribe the last recording.
    Transcribe,
    /// Abort the running transcription and drop its result.
    CancelTranscription,
    Insert(String),
    /// Take `Esc` globally: only while a Dettatura is running.
    CaptureEsc,
    ReleaseEsc,
    ShowIndicator(Indicator),
    HideIndicator,
    Beep(Beep),
    OpenModelSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Beep {
    Start,
    Error,
}

/// What the Indicatore shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Indicator {
    /// Recording. `latched` once a tap made it wait for a second press.
    /// `seconds_left` appears in the last 10 s before the limit.
    Listening {
        latched: bool,
        seconds_left: Option<u32>,
    },
    Transcribing,
    /// Recorded, waiting for the model to finish loading.
    WaitingForEngine,
    Outcome(Outcome),
}

/// How a Dettatura ended, shown for a moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Inserted,
    Copied,
    Cancelled,
    TooShort,
    Silence,
    Error(ErrorKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    ModelMissing,
    NoMicrophone,
    MicUnplugged,
    EngineFailed,
    InsertFailed,
}

/// Below this much audio, a Dettatura is "too short" and not transcribed.
pub const MIN_AUDIO_MS: Millis = 500;
/// Below this much voiced audio, a Dettatura is "silence" and not transcribed:
/// Whisper tends to invent sentences on silence.
pub const MIN_VOICE_MS: Millis = 300;

/// Whether a recording of `audio_ms`, `voiced_ms` of it voiced, ends without
/// being transcribed: [`Outcome::TooShort`] or [`Outcome::Silence`]. `None`
/// means it goes to the Motore. `parsel-bench` applies the same check to the
/// reference clips (#28).
pub fn gate(audio_ms: Millis, voiced_ms: Millis) -> Option<Outcome> {
    if audio_ms < MIN_AUDIO_MS {
        Some(Outcome::TooShort)
    } else if voiced_ms < MIN_VOICE_MS {
        Some(Outcome::Silence)
    } else {
        None
    }
}

/// In Ibrido, a press shorter than this is a tap (Toggle); longer, a hold
/// (Push-to-talk).
pub const HYBRID_TAP_MS: Millis = 300;
/// A Dettatura stops by itself and is transcribed after this long.
pub const MAX_MS: Millis = 60_000;
/// From here the Indicatore counts down the seconds left.
pub const WARN_MS: Millis = 50_000;

/// How long each outcome stays on the Indicatore.
fn shown_for(outcome: Outcome) -> Millis {
    match outcome {
        Outcome::Inserted => 800,
        Outcome::Copied => 4000,
        Outcome::Cancelled => 1000,
        Outcome::TooShort => 1500,
        Outcome::Silence => 2000,
        Outcome::Error(_) => 3000,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Phase {
    Idle,
    Listening(Listening),
    /// Recorded; the model is still loading.
    WaitingForEngine,
    Transcribing,
    Inserting,
    Showing {
        until: Millis,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Listening {
    started_at: Millis,
    voiced_ms: Millis,
    /// A tap left it recording until the next press (Toggle, or Ibrido tap).
    latched: bool,
    /// Counting down to the limit, in the last [`WARN_MS`]..[`MAX_MS`].
    seconds_left: Option<u32>,
}

impl Listening {
    fn indicator(&self) -> Indicator {
        Indicator::Listening {
            latched: self.latched,
            seconds_left: self.seconds_left,
        }
    }
}

/// The hotkey while it is held down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Press {
    at: Millis,
    /// This press already did its job (e.g. stopped a latched Dettatura), so
    /// its release must do nothing.
    consumed: bool,
}

/// The state machine's state. Opaque: drive it with [`reduce`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    settings: Settings,
    phase: Phase,
    press: Option<Press>,
    engine: EngineStatus,
    mic: bool,
}

impl State {
    pub fn new(settings: Settings, engine: EngineStatus, mic: bool) -> Self {
        Self {
            settings,
            phase: Phase::Idle,
            press: None,
            engine,
            mic,
        }
    }

    /// A Dettatura is in progress: from the recording to the Inserimento.
    pub fn busy(&self) -> bool {
        matches!(
            self.phase,
            Phase::Listening(_) | Phase::WaitingForEngine | Phase::Transcribing | Phase::Inserting
        )
    }
}

/// Applies `event`, which happened at `now`.
pub fn reduce(state: State, now: Millis, event: Event) -> (State, Vec<Effect>) {
    let mut m = Machine {
        s: state,
        now,
        fx: Vec::new(),
    };
    m.handle(event);
    (m.s, m.fx)
}

/// One reduction step: the state being changed and the effects collected.
struct Machine {
    s: State,
    now: Millis,
    fx: Vec<Effect>,
}

impl Machine {
    fn handle(&mut self, event: Event) {
        match event {
            Event::KeyDown => self.key_down(),
            Event::KeyUp => self.key_up(),
            Event::Esc => {
                let undo = match self.s.phase {
                    Phase::Listening(_) => Some(Effect::StopRecording),
                    Phase::Transcribing => Some(Effect::CancelTranscription),
                    // Recorded, not transcribing yet: just drop it.
                    Phase::WaitingForEngine => None,
                    _ => return,
                };
                self.fx.extend(undo);
                self.fx.push(Effect::ReleaseEsc);
                self.show(Outcome::Cancelled);
            }
            Event::Tick => self.tick(),
            Event::MicPlugged => self.s.mic = true,
            Event::MicUnplugged => self.mic_unplugged(),
            Event::Engine(status) => {
                self.s.engine = status;
                if status == EngineStatus::ModelMissing && self.s.phase == Phase::WaitingForEngine {
                    self.fx.push(Effect::ReleaseEsc);
                    self.model_missing();
                } else {
                    self.transcribe_if_ready();
                }
            }
            Event::AudioLevel { ms, voiced } => {
                if let Phase::Listening(l) = &mut self.s.phase
                    && voiced
                {
                    l.voiced_ms += ms;
                }
            }
            Event::TranscriptReady(text) => {
                // A result after Esc (or any stale one) is dropped.
                if self.s.phase != Phase::Transcribing {
                    return;
                }
                self.fx.push(Effect::ReleaseEsc);
                let text = text.trim();
                if text.is_empty() {
                    self.show(Outcome::Silence);
                } else {
                    self.s.phase = Phase::Inserting;
                    self.fx.push(Effect::Insert(text.to_owned()));
                }
            }
            Event::TranscriptFailed(_) => {
                if self.s.phase == Phase::Transcribing {
                    self.fx.push(Effect::ReleaseEsc);
                    self.show(Outcome::Error(ErrorKind::EngineFailed));
                }
            }
            Event::SettingsChanged(settings) => self.s.settings = settings,
            Event::InsertResult(result) => {
                if self.s.phase == Phase::Inserting {
                    let outcome = match result {
                        InsertOutcome::Inserted => Outcome::Inserted,
                        InsertOutcome::Copied => Outcome::Copied,
                        InsertOutcome::Failed => Outcome::Error(ErrorKind::InsertFailed),
                    };
                    self.show(outcome);
                }
            }
        }
    }

    fn key_down(&mut self) {
        // Auto-repeat while held.
        if self.s.press.is_some() {
            return;
        }
        let mut press = Press {
            at: self.now,
            consumed: true,
        };
        match &self.s.phase {
            Phase::Listening(l) if l.latched => self.finish(),
            // No queueing: a press while busy is ignored (#6).
            Phase::Listening(_)
            | Phase::WaitingForEngine
            | Phase::Transcribing
            | Phase::Inserting => {}
            Phase::Idle | Phase::Showing { .. } => {
                press.consumed = false;
                self.start();
            }
        }
        self.s.press = Some(press);
    }

    fn key_up(&mut self) {
        let Some(press) = self.s.press.take() else {
            return;
        };
        let Phase::Listening(l) = &mut self.s.phase else {
            return;
        };
        if press.consumed {
            return;
        }
        let tap = match self.s.settings.mode {
            Mode::PushToTalk => false,
            Mode::Toggle => true,
            Mode::Hybrid => self.now - press.at < HYBRID_TAP_MS,
        };
        if tap {
            l.latched = true;
            let indicator = l.indicator();
            self.fx.push(Effect::ShowIndicator(indicator));
        } else {
            self.finish();
        }
    }

    fn start(&mut self) {
        if self.s.engine == EngineStatus::ModelMissing {
            self.model_missing();
            return;
        }
        if !self.s.mic {
            self.show(Outcome::Error(ErrorKind::NoMicrophone));
            return;
        }
        let listening = Listening {
            started_at: self.now,
            voiced_ms: 0,
            latched: false,
            seconds_left: None,
        };
        let indicator = listening.indicator();
        self.s.phase = Phase::Listening(listening);
        self.fx.push(Effect::StartRecording);
        self.fx.push(Effect::CaptureEsc);
        if self.s.settings.sound {
            self.fx.push(Effect::Beep(Beep::Start));
        }
        self.fx.push(Effect::ShowIndicator(indicator));
    }

    fn finish(&mut self) {
        let Phase::Listening(Listening {
            started_at,
            voiced_ms,
            ..
        }) = self.s.phase
        else {
            return;
        };
        self.fx.push(Effect::StopRecording);
        if let Some(outcome) = gate(self.now - started_at, voiced_ms) {
            self.fx.push(Effect::ReleaseEsc);
            self.show(outcome);
            return;
        }
        if self.s.engine == EngineStatus::ModelMissing {
            // The model went away while recording (it failed to reload).
            self.fx.push(Effect::ReleaseEsc);
            self.model_missing();
            return;
        }
        self.s.phase = Phase::WaitingForEngine;
        self.transcribe_if_ready();
        if self.s.phase == Phase::WaitingForEngine {
            self.fx
                .push(Effect::ShowIndicator(Indicator::WaitingForEngine));
        }
    }

    /// Starts the transcription of a finished recording once the Motore is ready.
    fn transcribe_if_ready(&mut self) {
        if self.s.phase == Phase::WaitingForEngine && self.s.engine == EngineStatus::Ready {
            self.s.phase = Phase::Transcribing;
            self.fx.push(Effect::Transcribe);
            self.fx.push(Effect::ShowIndicator(Indicator::Transcribing));
        }
    }

    fn model_missing(&mut self) {
        self.show(Outcome::Error(ErrorKind::ModelMissing));
        self.fx.push(Effect::OpenModelSettings);
    }

    fn mic_unplugged(&mut self) {
        self.s.mic = false;
        let Phase::Listening(l) = &self.s.phase else {
            return;
        };
        // Transcribe what was captured, if it is long enough.
        if self.now - l.started_at >= MIN_AUDIO_MS {
            self.finish();
        } else {
            self.fx.push(Effect::StopRecording);
            self.fx.push(Effect::ReleaseEsc);
            self.show(Outcome::Error(ErrorKind::MicUnplugged));
        }
    }

    fn tick(&mut self) {
        match &mut self.s.phase {
            Phase::Showing { until } if self.now >= *until => {
                self.s.phase = Phase::Idle;
                self.fx.push(Effect::HideIndicator);
            }
            Phase::Listening(l) => {
                let elapsed = self.now - l.started_at;
                if elapsed >= MAX_MS {
                    self.finish();
                } else if elapsed >= WARN_MS {
                    let left = (MAX_MS - elapsed).div_ceil(1000) as u32;
                    if l.seconds_left != Some(left) {
                        l.seconds_left = Some(left);
                        let indicator = l.indicator();
                        self.fx.push(Effect::ShowIndicator(indicator));
                    }
                }
            }
            _ => {}
        }
    }

    fn show(&mut self, outcome: Outcome) {
        if matches!(outcome, Outcome::Error(_)) && self.s.settings.sound {
            self.fx.push(Effect::Beep(Beep::Error));
        }
        self.s.phase = Phase::Showing {
            until: self.now + shown_for(outcome),
        };
        self.fx
            .push(Effect::ShowIndicator(Indicator::Outcome(outcome)));
    }
}
