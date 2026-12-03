//! The Dettatura at work: the [`dictation`](crate::dictation) reducer wired to
//! the microphone, the Motore and the Inserimento (#23).
//!
//! One thread owns the [`Runtime`]: it receives [`Msg`]s (hotkey events,
//! worker results), feeds them to the reducer and carries out the effects.
//! The Motore and the Inserimento each run on a worker thread, so a
//! transcription or a paste never blocks the hotkey; their results come back
//! as messages.
//!
//! The app implements [`AudioSource`], [`Host`] and the workers' payloads
//! ([`Transcriber`], [`Inserter`]); tests use fakes.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use crate::audio::AudioSource;
use crate::dictation::{
    Beep, Effect, EngineStatus, Event, Indicator, InsertOutcome, Millis, Settings, State, reduce,
};
use crate::inserter::Inserter;
use crate::insertion::InsertSettings;
use crate::transcriber::{TranscribeOptions, Transcriber};

/// How often the runtime polls the microphone and sends [`Event::Tick`].
pub const TICK_MS: Millis = 50;

/// What the Dettatura takes from the settings (#26).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    pub dictation: Settings,
    pub transcribe: TranscribeOptions,
    pub insert: InsertSettings,
    /// A device name, or `None` for the system's default.
    pub microphone: Option<String>,
}

/// What the runtime receives.
#[derive(Debug)]
pub enum Msg {
    /// From the hotkey, or the Motore's loader.
    Event(Event),
    /// A transcription finished. `job` tells stale results apart.
    Transcribed {
        job: u64,
        result: Result<String, String>,
    },
    Inserted(InsertOutcome),
    /// The settings changed: they apply from the next Dettatura.
    Configure(Config),
    /// Stops [`Runtime::run`].
    Shutdown,
}

/// The parts of the app the Dettatura drives besides audio and workers.
pub trait Host {
    /// Takes `Esc` globally (`true`) or gives it back (`false`).
    fn capture_esc(&mut self, capture: bool);
    /// Shows the Indicatore, or hides it with `None`.
    fn show_indicator(&mut self, indicator: Option<Indicator>);
    fn beep(&mut self, beep: Beep);
    fn open_model_settings(&mut self);
}

/// Why the Motore could not start.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("model not found: {}", .0.display())]
    Missing(PathBuf),
    #[error("model failed to load: {0}")]
    Failed(String),
}

/// A recording for the Motore worker.
pub struct TranscribeJob {
    id: u64,
    pcm: Vec<f32>,
    options: TranscribeOptions,
}

/// A transcript for the Inserimento worker.
pub struct InsertJob {
    text: String,
    settings: InsertSettings,
}

/// Starts the Motore worker: loads the model with `load`, reports
/// [`EngineStatus`], then transcribes jobs one at a time.
///
/// `load` runs on the worker thread, so the model never has to be `Send`.
pub fn spawn_transcriber<F>(load: F, tx: Sender<Msg>) -> Sender<TranscribeJob>
where
    F: FnOnce() -> Result<Box<dyn Transcriber>, LoadError> + Send + 'static,
{
    let (jobs, rx) = mpsc::channel::<TranscribeJob>();
    std::thread::Builder::new()
        .name("motore".into())
        .spawn(move || {
            let started = Instant::now();
            let mut transcriber = match load() {
                Ok(t) => {
                    tracing::info!(ms = started.elapsed().as_millis(), "Motore ready");
                    let _ = tx.send(Msg::Event(Event::Engine(EngineStatus::Ready)));
                    t
                }
                Err(e) => {
                    tracing::error!("Motore unavailable: {e}");
                    let _ = tx.send(Msg::Event(Event::Engine(EngineStatus::ModelMissing)));
                    return;
                }
            };
            for job in rx {
                let started = Instant::now();
                let result = transcriber
                    .transcribe(&job.pcm, &job.options)
                    .map(|t| t.text)
                    .map_err(|e| e.to_string());
                tracing::info!(
                    job = job.id,
                    audio_ms = job.pcm.len() as u64 * 1000 / u64::from(crate::audio::SAMPLE_RATE),
                    ms = started.elapsed().as_millis(),
                    ok = result.is_ok(),
                    "transcribed"
                );
                if tx
                    .send(Msg::Transcribed {
                        job: job.id,
                        result,
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .expect("spawn motore thread");
    jobs
}

/// Starts the Inserimento worker. `make` builds the [`Inserter`] on the
/// worker thread, so it may own thread-bound resources (a clipboard window).
pub fn spawn_inserter<I, F>(make: F, tx: Sender<Msg>) -> Sender<InsertJob>
where
    I: Inserter,
    F: FnOnce() -> I + Send + 'static,
{
    let (jobs, rx) = mpsc::channel::<InsertJob>();
    std::thread::Builder::new()
        .name("inserimento".into())
        .spawn(move || {
            let mut inserter = make();
            let origin = Instant::now();
            let now = || origin.elapsed().as_millis() as Millis;
            let mut due: Option<Millis> = None;
            loop {
                let received = match due {
                    Some(at) => rx.recv_timeout(Duration::from_millis(at.saturating_sub(now()))),
                    None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                };
                match received {
                    Ok(job) => {
                        let outcome = inserter.insert(now(), &job.text, job.settings);
                        tracing::info!(chars = job.text.chars().count(), ?outcome, "inserted");
                        if tx.send(Msg::Inserted(outcome)).is_err() {
                            break;
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break,
                }
                due = inserter.poll(now());
            }
            inserter.flush();
        })
        .expect("spawn inserimento thread");
    jobs
}

/// Owns the Dettatura's state and carries out its effects.
pub struct Runtime<A: AudioSource, H: Host> {
    /// `None` only while [`reduce`] has it.
    state: Option<State>,
    audio: A,
    host: H,
    transcribe: Sender<TranscribeJob>,
    insert: Sender<InsertJob>,
    /// The settings, but the reducer's own: the state has those.
    config: Config,
    recording: bool,
    /// Voiced and total audio of the current recording, for the log.
    voiced_ms: Millis,
    heard_ms: Millis,
    /// The last recording, until it is transcribed.
    pcm: Vec<f32>,
    /// Id of the transcription whose result is awaited. Bumped on cancel, so
    /// a late result no longer matches.
    job: u64,
}

impl<A: AudioSource, H: Host> Runtime<A, H> {
    /// A runtime whose Motore is still loading.
    pub fn new(
        config: Config,
        mut audio: A,
        host: H,
        transcribe: Sender<TranscribeJob>,
        insert: Sender<InsertJob>,
    ) -> Self {
        audio.select(config.microphone.clone());
        let mic = audio.available();
        Self {
            state: Some(State::new(config.dictation, EngineStatus::Loading, mic)),
            audio,
            host,
            transcribe,
            insert,
            config,
            recording: false,
            voiced_ms: 0,
            heard_ms: 0,
            pcm: Vec::new(),
            job: 0,
        }
    }

    /// Handles one message at `now`. Returns `false` on [`Msg::Shutdown`].
    pub fn handle(&mut self, now: Millis, msg: Msg) -> bool {
        match msg {
            Msg::Event(event) => {
                if event == Event::KeyDown && !self.recording {
                    // The reducer only knows about the microphone from events:
                    // check it before a press may start a recording.
                    let mic = if self.audio.available() {
                        Event::MicPlugged
                    } else {
                        Event::MicUnplugged
                    };
                    self.dispatch(now, mic);
                }
                self.dispatch(now, event);
            }
            Msg::Transcribed { job, result } => {
                if job != self.job {
                    tracing::debug!(job, current = self.job, "dropping a stale transcript");
                    return true;
                }
                let event = match result {
                    Ok(text) => Event::TranscriptReady(text),
                    Err(e) => {
                        tracing::error!("transcription failed: {e}");
                        Event::TranscriptFailed(e)
                    }
                };
                self.dispatch(now, event);
            }
            Msg::Inserted(outcome) => self.dispatch(now, Event::InsertResult(outcome)),
            Msg::Configure(config) => {
                tracing::info!(?config, "settings applied");
                if config.microphone != self.config.microphone {
                    self.audio.select(config.microphone.clone());
                }
                self.dispatch(now, Event::SettingsChanged(config.dictation));
                self.config = config;
            }
            Msg::Shutdown => {
                if self.recording {
                    self.audio.stop();
                    self.recording = false;
                }
                return false;
            }
        }
        true
    }

    /// Polls the microphone and lets time pass.
    pub fn tick(&mut self, now: Millis) {
        if self.recording {
            match self.audio.poll() {
                Ok(levels) => {
                    for l in levels {
                        self.heard_ms += l.ms;
                        if l.voiced {
                            self.voiced_ms += l.ms;
                        }
                        self.dispatch(
                            now,
                            Event::AudioLevel {
                                ms: l.ms,
                                voiced: l.voiced,
                            },
                        );
                    }
                }
                Err(e) => {
                    tracing::warn!("microphone lost: {e}");
                    self.dispatch(now, Event::MicUnplugged);
                }
            }
        }
        self.dispatch(now, Event::Tick);
    }

    /// Runs until [`Msg::Shutdown`] or until every sender is gone, ticking
    /// every [`TICK_MS`] on a monotonic clock.
    pub fn run(mut self, rx: Receiver<Msg>) {
        let origin = Instant::now();
        let now = || origin.elapsed().as_millis() as Millis;
        let mut next_tick = TICK_MS;
        loop {
            let wait = next_tick.saturating_sub(now());
            match rx.recv_timeout(Duration::from_millis(wait)) {
                Ok(msg) => {
                    if !self.handle(now(), msg) {
                        break;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            let t = now();
            if t >= next_tick {
                self.tick(t);
                next_tick = t + TICK_MS;
            }
        }
        tracing::info!("Dettatura runtime stopped");
    }

    /// Feeds `event` to the reducer and carries out the effects, including
    /// the events those effects cause (e.g. a microphone that fails to open).
    fn dispatch(&mut self, now: Millis, event: Event) {
        let mut queue = VecDeque::from([event]);
        while let Some(event) = queue.pop_front() {
            let state = self.state.take().expect("state is always put back");
            let (state, effects) = reduce(state, now, event);
            self.state = Some(state);
            for effect in effects {
                tracing::debug!(?effect, "effect");
                if let Some(follow_up) = self.apply(effect) {
                    queue.push_back(follow_up);
                }
            }
        }
    }

    fn apply(&mut self, effect: Effect) -> Option<Event> {
        match effect {
            Effect::StartRecording => {
                self.pcm.clear();
                self.voiced_ms = 0;
                self.heard_ms = 0;
                match self.audio.start() {
                    Ok(()) => self.recording = true,
                    Err(e) => {
                        tracing::error!("microphone failed to open: {e}");
                        return Some(Event::MicUnplugged);
                    }
                }
            }
            Effect::StopRecording => {
                if self.recording {
                    self.pcm = self.audio.stop();
                    self.recording = false;
                    tracing::info!(
                        heard_ms = self.heard_ms,
                        voiced_ms = self.voiced_ms,
                        "recording stopped"
                    );
                }
            }
            Effect::Transcribe => {
                self.job += 1;
                let job = TranscribeJob {
                    id: self.job,
                    pcm: std::mem::take(&mut self.pcm),
                    options: self.config.transcribe.clone(),
                };
                if self.transcribe.send(job).is_err() {
                    return Some(Event::TranscriptFailed("the Motore is not running".into()));
                }
            }
            Effect::CancelTranscription => {
                // Whisper cannot stop mid-run: let it finish, drop the result.
                self.job += 1;
            }
            Effect::Insert(text) => {
                let job = InsertJob {
                    text,
                    settings: self.config.insert,
                };
                if self.insert.send(job).is_err() {
                    return Some(Event::InsertResult(InsertOutcome::Failed));
                }
            }
            Effect::CaptureEsc => self.host.capture_esc(true),
            Effect::ReleaseEsc => self.host.capture_esc(false),
            Effect::ShowIndicator(indicator) => self.host.show_indicator(Some(indicator)),
            Effect::HideIndicator => self.host.show_indicator(None),
            Effect::Beep(beep) => self.host.beep(beep),
            Effect::OpenModelSettings => self.host.open_model_settings(),
        }
        None
    }
}
