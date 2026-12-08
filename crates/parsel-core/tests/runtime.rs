//! The runtime: the Dettatura reducer wired to audio, Motore and Inserimento
//! (#23), with fakes behind the four seams of #18.
//!
//! Time is virtual (`now` is passed in); the Motore and the Inserimento run on
//! their real worker threads, and their answers are pumped by hand.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use parsel_core::audio::{AudioError, AudioSource, FRAME_MS, Level};
use parsel_core::dictation::{
    Beep, EngineStatus, ErrorKind, Event, Indicator, InsertOutcome, Millis, Outcome,
};
use parsel_core::inserter::Inserter;
use parsel_core::insertion::InsertSettings;
use parsel_core::runtime::{Config, Host, LoadError, Msg, Runtime, spawn_inserter, spawn_motore};
use parsel_core::{TranscribeError, TranscribeOptions, Transcriber, Transcript};

// --- Fakes -----------------------------------------------------------------

#[derive(Default)]
struct Mic {
    available: bool,
    start_error: Option<AudioError>,
    recording: bool,
    /// Levels the next poll returns.
    levels: Vec<Level>,
    /// Error the next poll returns.
    poll_error: Option<AudioError>,
    /// What `stop` returns.
    pcm: Vec<f32>,
    starts: usize,
    /// What `select` chose.
    device: Option<String>,
}

#[derive(Clone)]
struct FakeAudio(Rc<RefCell<Mic>>);

impl AudioSource for FakeAudio {
    fn available(&mut self) -> bool {
        self.0.borrow().available
    }
    fn start(&mut self) -> Result<(), AudioError> {
        let mut mic = self.0.borrow_mut();
        if let Some(e) = mic.start_error.clone() {
            return Err(e);
        }
        mic.recording = true;
        mic.starts += 1;
        Ok(())
    }
    fn poll(&mut self) -> Result<Vec<Level>, AudioError> {
        let mut mic = self.0.borrow_mut();
        if let Some(e) = mic.poll_error.take() {
            return Err(e);
        }
        Ok(std::mem::take(&mut mic.levels))
    }
    fn select(&mut self, device: Option<String>) {
        self.0.borrow_mut().device = device;
    }
    fn stop(&mut self) -> Vec<f32> {
        let mut mic = self.0.borrow_mut();
        mic.recording = false;
        mic.pcm.clone()
    }
}

/// What the host was asked to do, in order.
#[derive(Debug, Clone, PartialEq)]
enum Call {
    Esc(bool),
    Indicator(Option<Indicator>),
    Beep(Beep),
    ModelSettings,
}

#[derive(Clone, Default)]
struct FakeHost(Rc<RefCell<Vec<Call>>>);

impl FakeHost {
    fn take(&self) -> Vec<Call> {
        std::mem::take(&mut self.0.borrow_mut())
    }
    fn last_indicator(&self) -> Option<Option<Indicator>> {
        self.0.borrow().iter().rev().find_map(|c| match c {
            Call::Indicator(i) => Some(*i),
            _ => None,
        })
    }
}

impl Host for FakeHost {
    fn capture_esc(&mut self, capture: bool) {
        self.0.borrow_mut().push(Call::Esc(capture));
    }
    fn show_indicator(&mut self, indicator: Option<Indicator>) {
        self.0.borrow_mut().push(Call::Indicator(indicator));
    }
    fn beep(&mut self, beep: Beep) {
        self.0.borrow_mut().push(Call::Beep(beep));
    }
    fn open_model_settings(&mut self) {
        self.0.borrow_mut().push(Call::ModelSettings);
    }
}

/// Answers with the next text of a script, after the gate lets it through.
/// Every load makes a new one, sharing the script.
struct FakeMotore {
    texts: Arc<Mutex<Vec<&'static str>>>,
    gate: Arc<Mutex<Option<Receiver<()>>>>,
    heard: Arc<Mutex<Vec<usize>>>,
    options: Arc<Mutex<Vec<TranscribeOptions>>>,
}

impl Transcriber for FakeMotore {
    fn transcribe(
        &mut self,
        pcm: &[f32],
        options: &TranscribeOptions,
    ) -> Result<Transcript, TranscribeError> {
        if let Some(gate) = &*self.gate.lock().unwrap() {
            gate.recv().unwrap();
        }
        self.options.lock().unwrap().push(options.clone());
        self.heard.lock().unwrap().push(pcm.len());
        Ok(Transcript {
            text: self.texts.lock().unwrap().remove(0).to_owned(),
            language: None,
        })
    }
}

struct FakeInserter(Arc<Mutex<Vec<(String, InsertSettings)>>>);

impl Inserter for FakeInserter {
    fn insert(
        &mut self,
        _now: parsel_core::dictation::Millis,
        text: &str,
        settings: InsertSettings,
    ) -> InsertOutcome {
        self.0.lock().unwrap().push((text.to_owned(), settings));
        InsertOutcome::Inserted
    }
}

// --- Harness ---------------------------------------------------------------

struct Rig {
    rt: Runtime<FakeAudio, FakeHost>,
    rx: Receiver<Msg>,
    mic: Rc<RefCell<Mic>>,
    host: FakeHost,
    heard: Arc<Mutex<Vec<usize>>>,
    options: Arc<Mutex<Vec<TranscribeOptions>>>,
    inserted: Arc<Mutex<Vec<(String, InsertSettings)>>>,
    /// The model files the Motore loaded, in order.
    loads: Arc<Mutex<Vec<PathBuf>>>,
}

struct Options {
    texts: Vec<&'static str>,
    gate: Option<Receiver<()>>,
    model_missing: bool,
    mic_available: bool,
    unload_after: Option<Duration>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            texts: vec!["ciao mondo"],
            gate: None,
            model_missing: false,
            mic_available: true,
            unload_after: None,
        }
    }
}

fn rig(opts: Options) -> Rig {
    let (tx, rx) = mpsc::channel();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let options = Arc::new(Mutex::new(Vec::new()));
    let inserted = Arc::new(Mutex::new(Vec::new()));

    let texts = Arc::new(Mutex::new(opts.texts));
    let gate = Arc::new(Mutex::new(opts.gate));
    let loads = Arc::new(Mutex::new(Vec::new()));
    let (h, o, l) = (heard.clone(), options.clone(), loads.clone());
    let model = (!opts.model_missing).then(|| PathBuf::from("model.gguf"));
    let transcribe = spawn_motore(
        move |path: &Path| -> Result<Box<dyn Transcriber>, LoadError> {
            l.lock().unwrap().push(path.to_owned());
            if path.ends_with("missing.gguf") {
                return Err(LoadError::Missing(path.to_owned()));
            }
            Ok(Box::new(FakeMotore {
                texts: texts.clone(),
                gate: gate.clone(),
                heard: h.clone(),
                options: o.clone(),
            }))
        },
        model,
        opts.unload_after,
        tx.clone(),
    );
    let sink = inserted.clone();
    let insert = spawn_inserter(move || FakeInserter(sink), tx.clone());

    let mic = Rc::new(RefCell::new(Mic {
        available: opts.mic_available,
        pcm: vec![0.1; 16_000],
        ..Default::default()
    }));
    let host = FakeHost::default();
    let rt = Runtime::new(
        Config::default(),
        FakeAudio(mic.clone()),
        host.clone(),
        transcribe,
        insert,
    );
    let mut rig = Rig {
        rt,
        rx,
        mic,
        host,
        heard,
        options,
        inserted,
        loads,
    };
    // The loader reports the Motore's status first.
    rig.pump(0);
    rig.host.take();
    rig
}

impl Rig {
    /// Handles the next message from the workers.
    fn pump(&mut self, now: Millis) {
        let msg = self
            .rx
            .recv_timeout(Duration::from_secs(5))
            .expect("no message from the workers");
        assert!(self.rt.handle(now, msg));
    }

    fn event(&mut self, now: Millis, event: Event) {
        assert!(self.rt.handle(now, Msg::Event(event)));
    }

    /// Feeds `ms` of voiced audio, polled at `now`.
    fn speak(&mut self, now: Millis, ms: Millis) {
        let frames = ms / FRAME_MS;
        self.mic.borrow_mut().levels = vec![
            Level {
                ms: FRAME_MS,
                voiced: true
            };
            frames as usize
        ];
        self.rt.tick(now);
    }

    fn inserted(&self) -> Vec<String> {
        self.inserted
            .lock()
            .unwrap()
            .iter()
            .map(|(text, _)| text.clone())
            .collect()
    }

    /// Nothing more comes from the workers.
    fn quiet(&self) {
        assert!(
            self.rx.recv_timeout(Duration::from_millis(200)).is_err(),
            "unexpected message from the workers"
        );
    }
}

// --- Scenarios -------------------------------------------------------------

#[test]
fn hold_records_transcribes_and_pastes() {
    let mut r = rig(Options::default());

    r.event(0, Event::KeyDown);
    assert!(r.mic.borrow().recording);
    assert_eq!(
        r.host.take(),
        vec![
            Call::Esc(true),
            Call::Beep(Beep::Start),
            Call::Indicator(Some(Indicator::Listening {
                latched: false,
                seconds_left: None
            })),
        ]
    );

    r.speak(900, 900);
    r.event(1000, Event::KeyUp);
    assert!(!r.mic.borrow().recording);
    assert_eq!(r.host.last_indicator(), Some(Some(Indicator::Transcribing)));

    r.pump(1500); // transcript
    r.pump(1600); // insert result
    assert_eq!(r.inserted(), vec!["ciao mondo"]);
    assert_eq!(*r.heard.lock().unwrap(), vec![16_000]);
    let calls = r.host.take();
    assert!(calls.contains(&Call::Esc(false)));
    assert_eq!(
        calls.last(),
        Some(&Call::Indicator(Some(Indicator::Outcome(
            Outcome::Inserted
        ))))
    );

    // The outcome goes away on a later tick.
    r.rt.tick(3000);
    assert_eq!(r.host.last_indicator(), Some(None));
}

#[test]
fn tap_latches_and_second_press_stops() {
    let mut r = rig(Options::default());

    r.event(0, Event::KeyDown);
    r.event(100, Event::KeyUp);
    assert!(r.mic.borrow().recording, "a tap keeps recording");
    r.speak(2000, 1500);
    r.event(2100, Event::KeyDown);
    assert!(!r.mic.borrow().recording);
    r.event(2200, Event::KeyUp);

    r.pump(2500);
    r.pump(2600);
    assert_eq!(r.inserted(), vec!["ciao mondo"]);
}

#[test]
fn esc_drops_a_running_transcription_and_its_late_result() {
    let (open, gate) = mpsc::channel();
    let mut r = rig(Options {
        texts: vec!["vecchio", "nuovo"],
        gate: Some(gate),
        ..Default::default()
    });

    r.event(0, Event::KeyDown);
    r.speak(900, 900);
    r.event(1000, Event::KeyUp);
    r.event(1200, Event::Esc);
    assert_eq!(
        r.host.last_indicator(),
        Some(Some(Indicator::Outcome(Outcome::Cancelled)))
    );

    // A new Dettatura reaches Transcribing before the old result comes back.
    r.event(3000, Event::KeyDown);
    r.speak(3900, 900);
    r.event(4000, Event::KeyUp);
    open.send(()).unwrap();
    open.send(()).unwrap();
    r.pump(4500); // "vecchio": stale, dropped
    assert!(r.inserted().is_empty());
    r.pump(4600); // "nuovo"
    r.pump(4700); // insert result
    assert_eq!(r.inserted(), vec!["nuovo"]);
}

#[test]
fn esc_while_listening_discards_the_recording() {
    let mut r = rig(Options::default());

    r.event(0, Event::KeyDown);
    r.speak(900, 900);
    r.event(1000, Event::Esc);
    assert!(!r.mic.borrow().recording);
    r.event(1100, Event::KeyUp);
    r.quiet();
    assert!(r.inserted().is_empty());
}

#[test]
fn silence_is_not_transcribed() {
    let mut r = rig(Options::default());

    r.event(0, Event::KeyDown);
    r.mic.borrow_mut().levels = vec![
        Level {
            ms: FRAME_MS,
            voiced: false
        };
        40
    ];
    r.rt.tick(1200);
    r.event(1200, Event::KeyUp);
    assert_eq!(
        r.host.last_indicator(),
        Some(Some(Indicator::Outcome(Outcome::Silence)))
    );
    r.quiet();
    assert!(r.heard.lock().unwrap().is_empty());
}

#[test]
fn no_microphone_then_plugged_in() {
    let mut r = rig(Options {
        mic_available: false,
        ..Default::default()
    });

    r.event(0, Event::KeyDown);
    r.event(100, Event::KeyUp);
    assert_eq!(r.mic.borrow().starts, 0);
    assert_eq!(
        r.host.last_indicator(),
        Some(Some(Indicator::Outcome(Outcome::Error(
            ErrorKind::NoMicrophone
        ))))
    );

    r.mic.borrow_mut().available = true;
    r.event(5000, Event::KeyDown);
    assert!(r.mic.borrow().recording);
}

#[test]
fn microphone_that_fails_to_open() {
    let mut r = rig(Options::default());
    r.mic.borrow_mut().start_error = Some(AudioError::Stream("busy".into()));

    r.event(0, Event::KeyDown);
    let calls = r.host.take();
    assert!(calls.contains(&Call::Esc(false)), "{calls:?}");
    assert_eq!(
        calls.last(),
        Some(&Call::Indicator(Some(Indicator::Outcome(Outcome::Error(
            ErrorKind::MicUnplugged
        )))))
    );
}

#[test]
fn microphone_unplugged_mid_dictation_keeps_what_was_said() {
    let mut r = rig(Options::default());

    r.event(0, Event::KeyDown);
    r.speak(900, 900);
    r.mic.borrow_mut().poll_error = Some(AudioError::Disconnected("gone".into()));
    r.rt.tick(1000);
    assert!(!r.mic.borrow().recording);

    r.pump(1500);
    r.pump(1600);
    assert_eq!(r.inserted(), vec!["ciao mondo"]);
}

#[test]
fn missing_model_opens_the_model_settings() {
    let mut r = rig(Options {
        model_missing: true,
        ..Default::default()
    });

    r.event(0, Event::KeyDown);
    assert!(!r.mic.borrow().recording);
    assert!(r.host.take().contains(&Call::ModelSettings));
}

#[test]
fn shutdown_stops_the_loop() {
    let mut r = rig(Options::default());
    assert!(!r.rt.handle(0, Msg::Shutdown));
}

#[test]
fn settings_apply_from_the_next_dettatura() {
    let mut r = rig(Options {
        texts: vec!["uno", "due"],
        ..Default::default()
    });

    r.event(0, Event::KeyDown);
    r.speak(900, 900);
    r.event(1000, Event::KeyUp);
    r.pump(1500);
    r.pump(1600);

    let config = Config {
        dictation: parsel_core::dictation::Settings {
            mode: parsel_core::dictation::Mode::Toggle,
            sound: false,
        },
        transcribe: TranscribeOptions {
            language: Some("it".into()),
            prompt: Some("Tauri, Svelte".into()),
            spoken: vec!["it".into(), "en".into()],
        },
        insert: InsertSettings {
            mode: parsel_core::insertion::InsertMode::Type,
            auto_send: true,
            ..Default::default()
        },
        microphone: Some("USB mic".into()),
    };
    assert!(r.rt.handle(2000, Msg::Configure(config.clone())));
    assert_eq!(r.mic.borrow().device.as_deref(), Some("USB mic"));
    r.rt.tick(5000);
    r.host.take();

    // Toggle: a long press latches instead of stopping on release; no beep.
    r.event(6000, Event::KeyDown);
    r.event(7000, Event::KeyUp);
    assert!(r.mic.borrow().recording);
    assert!(!r.host.take().contains(&Call::Beep(Beep::Start)));
    r.speak(7500, 900);
    r.event(8000, Event::KeyDown);
    r.event(8100, Event::KeyUp);
    r.pump(8500);
    r.pump(8600);

    let options = r.options.lock().unwrap().clone();
    assert_eq!(
        options,
        vec![TranscribeOptions::default(), config.transcribe]
    );
    let inserted = r.inserted.lock().unwrap().clone();
    assert_eq!(
        inserted,
        vec![
            ("uno".to_owned(), InsertSettings::default()),
            ("due".to_owned(), config.insert),
        ]
    );
}

// --- Model in memory (#27) -------------------------------------------------

/// The Motore's next status report.
fn engine_status(r: &mut Rig) -> EngineStatus {
    match r
        .rx
        .recv_timeout(Duration::from_secs(5))
        .expect("no status")
    {
        Msg::Event(Event::Engine(status)) => {
            assert!(r.rt.handle(0, Msg::Event(Event::Engine(status))));
            status
        }
        other => panic!("expected a Motore status, got {other:?}"),
    }
}

#[test]
fn an_idle_model_is_dropped_and_reloaded_while_recording() {
    let mut r = rig(Options {
        texts: vec!["uno", "due"],
        unload_after: Some(Duration::from_millis(100)),
        ..Default::default()
    });
    r.event(0, Event::KeyDown);
    r.speak(900, 900);
    r.event(1000, Event::KeyUp);
    r.pump(1500);
    r.pump(1600);
    assert_eq!(r.inserted(), vec!["uno"]);
    r.rt.tick(5000);

    // Idle past the timeout: the model leaves memory, quietly.
    std::thread::sleep(Duration::from_millis(300));
    r.quiet();

    // The next Dettatura reloads it while the user speaks.
    r.event(6000, Event::KeyDown);
    assert_eq!(engine_status(&mut r), EngineStatus::Loading);
    assert_eq!(engine_status(&mut r), EngineStatus::Ready);
    r.speak(6900, 900);
    r.event(7000, Event::KeyUp);
    r.pump(7500);
    r.pump(7600);
    assert_eq!(r.inserted(), vec!["uno", "due"]);
    assert_eq!(r.loads.lock().unwrap().len(), 2);
}

#[test]
fn a_recording_that_ends_before_the_reload_waits_for_the_motore() {
    let mut r = rig(Options {
        unload_after: Some(Duration::from_millis(50)),
        ..Default::default()
    });
    std::thread::sleep(Duration::from_millis(200));

    r.event(0, Event::KeyDown);
    r.speak(900, 900);
    // The reload's reports are still in the inbox when the key goes up.
    r.event(1000, Event::KeyUp);
    assert!(
        r.host
            .take()
            .contains(&Call::Indicator(Some(Indicator::Transcribing)))
    );
    // Loading arrives late: the transcription already went to the Motore,
    // which loads first and then transcribes.
    assert_eq!(engine_status(&mut r), EngineStatus::Loading);
    assert_eq!(engine_status(&mut r), EngineStatus::Ready);
    r.pump(1500);
    r.pump(1600);
    assert_eq!(r.inserted(), vec!["ciao mondo"]);
}

#[test]
fn a_model_switch_waits_for_the_dettatura_in_progress() {
    let mut r = rig(Options {
        texts: vec!["vecchio", "nuovo"],
        ..Default::default()
    });
    r.event(0, Event::KeyDown);
    r.speak(500, 500);
    assert!(r.rt.handle(600, Msg::UseModel(Some("small.gguf".into()))));
    r.quiet();

    r.speak(900, 400);
    r.event(1000, Event::KeyUp);
    r.pump(1500); // transcribed by the old model
    r.pump(1600); // inserted: the Dettatura is over, the switch goes out
    assert_eq!(r.inserted(), vec!["vecchio"]);
    assert_eq!(engine_status(&mut r), EngineStatus::Loading);
    assert_eq!(engine_status(&mut r), EngineStatus::Ready);
    assert_eq!(
        *r.loads.lock().unwrap(),
        vec![PathBuf::from("model.gguf"), PathBuf::from("small.gguf")]
    );

    r.rt.tick(5000);
    r.event(6000, Event::KeyDown);
    r.speak(6900, 900);
    r.event(7000, Event::KeyUp);
    r.pump(7500);
    r.pump(7600);
    assert_eq!(r.inserted(), vec!["vecchio", "nuovo"]);
}

#[test]
fn a_model_that_fails_to_load_ends_the_dettatura_with_model_missing() {
    let mut r = rig(Options::default());
    assert!(r.rt.handle(0, Msg::UseModel(Some("missing.gguf".into()))));
    assert_eq!(engine_status(&mut r), EngineStatus::Loading);
    assert_eq!(engine_status(&mut r), EngineStatus::ModelMissing);
    r.host.take();

    r.event(1000, Event::KeyDown);
    assert!(!r.mic.borrow().recording);
    assert!(r.host.take().contains(&Call::ModelSettings));
}

#[test]
fn switching_to_no_model_reports_it_missing() {
    let mut r = rig(Options::default());
    assert!(r.rt.handle(0, Msg::UseModel(None)));
    assert_eq!(engine_status(&mut r), EngineStatus::ModelMissing);
}
