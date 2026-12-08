//! Model management in the app (#14, #27): the models folder, downloads, and
//! what the Modello section shows.
//!
//! What is on disk comes from `parsel_core::models`; this adds what only the
//! running app knows: a download in progress, a hash being checked, a model
//! that failed to load, the Motore's backend. Every change is pushed to the
//! settings window as a [`ModelsView`] event.
//!
//! One download at a time. When it ends, the model becomes the active one:
//! the Motore switches to it once the Dettatura in progress, if any, is over.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use parsel_core::engine::Backend;
use parsel_core::models::download::{self, DownloadError, Hooks, NoHooks};
use parsel_core::models::{self, CATALOG, LANGID, Model, OnDisk};
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;
use tauri_specta::Event;

use crate::{dictation, settings, tray};

/// How often a download in progress updates the window and the tray.
const EMIT_EVERY: Duration = Duration::from_millis(250);
/// The window over which the download speed is measured.
const SPEED_WINDOW: Duration = Duration::from_secs(1);

pub struct Models {
    dir: PathBuf,
    inner: Mutex<Inner>,
    /// The language identifier (#43) is being downloaded or checked.
    langid_busy: AtomicBool,
}

#[derive(Default)]
struct Inner {
    jobs: HashMap<&'static str, Job>,
    engine: Option<EngineInfo>,
}

/// What the app is doing with a model, beyond what the folder says.
enum Job {
    Downloading {
        done: u64,
        /// Bytes per second.
        speed: f64,
        cancel: Arc<AtomicBool>,
    },
    Verifying,
    Failed(Failure),
    /// Its hash did not match, or the Motore could not load it.
    Corrupt,
}

/// What the Motore found when it started.
#[derive(Debug, Clone, Copy)]
pub struct EngineInfo {
    /// The backend the model runs on.
    pub backend: Backend,
    /// An NVIDIA GPU is there, whatever backend drives it.
    pub nvidia: bool,
}

/// A model's state, for the Modello section. Sizes in bytes: models are
/// under 4 GB.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ModelState {
    Missing,
    /// A download stopped part way: `Riprendi`.
    Partial {
        bytes: u32,
    },
    /// `speed` in bytes per second.
    Downloading {
        bytes: u32,
        speed: u32,
    },
    /// Checking the SHA-256 of a file put there by hand.
    Verifying,
    Ready,
    /// `Riscarica`.
    Corrupt,
    /// `Riprova`. `bytes` were kept for the next attempt.
    Failed {
        error: Failure,
        bytes: u32,
    },
}

/// Why a download failed.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Failure {
    /// In MB.
    NoSpace {
        needed_mb: u32,
        available_mb: u32,
    },
    Network {
        message: String,
    },
    Hash,
    Disk {
        message: String,
    },
}

impl From<DownloadError> for Failure {
    fn from(e: DownloadError) -> Self {
        match e {
            DownloadError::NoSpace { needed, available } => Failure::NoSpace {
                needed_mb: mb(needed.div_ceil(MB)),
                available_mb: mb(available / MB),
            },
            DownloadError::HashMismatch => Failure::Hash,
            DownloadError::Io(e) => Failure::Disk {
                message: e.to_string(),
            },
            e @ (DownloadError::Network(_) | DownloadError::Http(_) | DownloadError::Cancelled) => {
                Failure::Network {
                    message: e.to_string(),
                }
            }
        }
    }
}

const MB: u64 = 1_000_000;

fn mb(n: u64) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// Bytes, for the view: models are under 4 GB.
fn bytes(n: u64) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct ModelView {
    pub id: String,
    /// "turbo Q8_0".
    pub name: String,
    pub file: String,
    /// Where it downloads from, for a download by hand.
    pub url: String,
    /// In bytes.
    pub size: u32,
    pub state: ModelState,
    pub active: bool,
}

/// Everything the Modello section shows. Also an event: sent on every
/// change, and while downloading.
#[derive(Debug, Clone, serde::Serialize, specta::Type, tauri_specta::Event)]
pub struct ModelsView {
    pub models: Vec<ModelView>,
    /// The active model's id.
    pub active: String,
    /// "CUDA", "Vulkan", "Metal", "CPU", once the Motore has started.
    pub backend: Option<String>,
    /// The Motore found no GPU: small Q5_K_M is preselected.
    pub cpu_only: bool,
    /// An NVIDIA GPU without the CUDA backend: suggest installing CUDA 12.
    pub cuda_hint: bool,
    pub folder: String,
}

/// Sets up the models folder. Call [`check_files`] once the Motore runs.
pub fn init(app: &AppHandle) -> tauri::Result<()> {
    let dir = app.path().app_local_data_dir()?.join("models");
    if let Err(e) = std::fs::create_dir_all(&dir) {
        tracing::error!(dir = %dir.display(), "models folder not created: {e}");
    }
    tracing::info!(dir = %dir.display(), "models folder");
    app.manage(Models {
        dir,
        inner: Mutex::new(Inner::default()),
        langid_busy: AtomicBool::new(false),
    });
    Ok(())
}

/// Checks, in the background, the model files put there by hand. After the
/// Motore has started: a match may switch it to the file.
pub fn check_files(app: &AppHandle) {
    verify_unverified(app);
    fetch_langid(app);
}

fn models(app: &AppHandle) -> tauri::State<'_, Models> {
    app.state::<Models>()
}

/// The file of model `id`, if it is downloaded and verified.
pub fn ready_path(app: &AppHandle, id: &str) -> Option<PathBuf> {
    let model = models::find(id)?;
    let m = models(app);
    let corrupt = matches!(
        m.inner.lock().unwrap().jobs.get(model.id),
        Some(Job::Corrupt)
    );
    (!corrupt && models::scan(&m.dir, model) == OnDisk::Ready).then(|| models::path(&m.dir, model))
}

/// The language identifier of the "Automatica" safety net (#43), if it is
/// downloaded and verified.
pub fn langid_path(app: &AppHandle) -> Option<PathBuf> {
    let dir = &models(app).dir;
    (models::scan(dir, &LANGID) == OnDisk::Ready).then(|| models::path(dir, &LANGID))
}

/// Gets the language identifier (#43) in the background, if it is missing:
/// downloads it, or checks a file put there by hand. Only once a Whisper
/// model is there, so never before the user's first `Scarica`. Quiet: it is
/// small, and the Dettatura works without it.
pub fn fetch_langid(app: &AppHandle) {
    let m = models(app);
    let state = models::scan(&m.dir, &LANGID);
    let have_whisper = CATALOG
        .iter()
        .any(|c| models::scan(&m.dir, c) == OnDisk::Ready);
    if state == OnDisk::Ready || !have_whisper || m.langid_busy.swap(true, Ordering::SeqCst) {
        return;
    }
    let dir = m.dir.clone();
    let app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("langid".into())
        .spawn(move || {
            let checked = match state {
                OnDisk::Unverified => models::verify(&dir, &LANGID).unwrap_or(false),
                _ => false,
            };
            if !checked {
                if matches!(state, OnDisk::Unverified | OnDisk::Corrupt) {
                    let _ = models::delete(&dir, &LANGID);
                }
                tracing::info!(url = %LANGID.url(), "downloading the language identifier");
                match download::download(&LANGID, &LANGID.url(), &dir, &mut NoHooks) {
                    Ok(()) => tracing::info!("language identifier downloaded"),
                    Err(e) => tracing::warn!("language identifier not downloaded: {e}"),
                }
            }
            models(&app).langid_busy.store(false, Ordering::SeqCst);
        });
    if let Err(e) = spawned {
        tracing::error!("language identifier thread not started: {e}");
        m.langid_busy.store(false, Ordering::SeqCst);
    }
}

/// A short name for a model file: the catalog's, else the file's.
pub fn name_for(path: &Path) -> String {
    let file = path
        .file_name()
        .and_then(|f| f.to_str())
        .unwrap_or_default();
    CATALOG
        .iter()
        .find(|m| m.file == file)
        .map(|m| m.name.to_owned())
        .unwrap_or_else(|| file.trim_end_matches(".gguf").to_owned())
}

/// The Motore has registered its backends. Without a GPU, the first run
/// preselects small Q5_K_M: turbo would be too slow on the CPU.
pub fn engine_started(app: &AppHandle, info: EngineInfo) {
    models(app).inner.lock().unwrap().engine = Some(info);
    let s = settings::current(app);
    let default_missing = models::find(models::DEFAULT)
        .is_some_and(|m| models::scan(&models(app).dir, m) == OnDisk::Missing);
    if info.backend == Backend::Cpu
        && !s.general.onboarding_done
        && s.model.active == models::DEFAULT
        && default_missing
    {
        tracing::info!("no GPU: preselecting {}", models::CPU_DEFAULT);
        settings::set_active_model(app, models::CPU_DEFAULT);
    }
    emit(app);
}

/// The Motore runs on `backend`, which may differ from the one it preferred.
pub fn engine_backend(app: &AppHandle, backend: Backend) {
    if let Some(info) = models(app).inner.lock().unwrap().engine.as_mut() {
        info.backend = backend;
    }
    emit(app);
}

/// The Motore could not load `path`: the model needs `Riscarica`.
pub fn mark_corrupt(app: &AppHandle, path: &Path) {
    let file = path
        .file_name()
        .and_then(|f| f.to_str())
        .unwrap_or_default();
    if let Some(model) = CATALOG.iter().find(|m| m.file == file) {
        tracing::warn!(model = model.id, "model marked corrupt");
        models(app)
            .inner
            .lock()
            .unwrap()
            .jobs
            .insert(model.id, Job::Corrupt);
        emit(app);
    }
}

/// Sends the current view to the settings window.
pub fn emit(app: &AppHandle) {
    if let Err(e) = view(app).emit(app) {
        tracing::debug!("models view not sent: {e}");
    }
}

fn view(app: &AppHandle) -> ModelsView {
    let m = models(app);
    let active = settings::current(app).model.active;
    let inner = m.inner.lock().unwrap();
    let engine = inner.engine;
    ModelsView {
        models: CATALOG
            .iter()
            .map(|model| ModelView {
                id: model.id.into(),
                name: model.name.into(),
                file: model.file.into(),
                url: model.url(),
                size: bytes(model.size),
                state: state(&m.dir, model, inner.jobs.get(model.id)),
                active: model.id == active,
            })
            .collect(),
        active,
        backend: engine.map(|e| crate::dictation::backend_label(e.backend).to_owned()),
        cpu_only: engine.is_some_and(|e| e.backend == Backend::Cpu),
        cuda_hint: engine.is_some_and(|e| e.nvidia && e.backend != Backend::Cuda),
        folder: m.dir.display().to_string(),
    }
}

fn state(dir: &Path, model: &Model, job: Option<&Job>) -> ModelState {
    let partial = || match models::scan(dir, model) {
        OnDisk::Partial(n) => bytes(n),
        _ => 0,
    };
    match job {
        Some(Job::Downloading { done, speed, .. }) => ModelState::Downloading {
            bytes: bytes(*done),
            speed: *speed as u32,
        },
        Some(Job::Verifying) => ModelState::Verifying,
        Some(Job::Corrupt) => ModelState::Corrupt,
        Some(Job::Failed(error)) => ModelState::Failed {
            error: error.clone(),
            bytes: partial(),
        },
        None => match models::scan(dir, model) {
            OnDisk::Missing => ModelState::Missing,
            OnDisk::Partial(n) => ModelState::Partial { bytes: bytes(n) },
            // Being checked, or about to be.
            OnDisk::Unverified => ModelState::Verifying,
            OnDisk::Ready => ModelState::Ready,
            OnDisk::Corrupt => ModelState::Corrupt,
        },
    }
}

/// Hashes, in the background, the model files that were put there by hand.
/// A match makes the model usable (and loads it, if it is the active one).
fn verify_unverified(app: &AppHandle) {
    let m = models(app);
    let mut inner = m.inner.lock().unwrap();
    for model in CATALOG {
        let busy = matches!(
            inner.jobs.get(model.id),
            Some(Job::Downloading { .. } | Job::Verifying | Job::Corrupt)
        );
        if busy || models::scan(&m.dir, model) != OnDisk::Unverified {
            continue;
        }
        inner.jobs.insert(model.id, Job::Verifying);
        let app = app.clone();
        let dir = m.dir.clone();
        std::thread::spawn(move || {
            tracing::info!(model = model.id, "checking a model file put by hand");
            let ok = models::verify(&dir, model)
                .inspect_err(|e| tracing::error!(model = model.id, "hash check failed: {e}"))
                .unwrap_or(false);
            {
                let m = models(&app);
                let mut inner = m.inner.lock().unwrap();
                if ok {
                    inner.jobs.remove(model.id);
                } else {
                    inner.jobs.insert(model.id, Job::Corrupt);
                }
            }
            tracing::info!(model = model.id, ok, "model file checked");
            if ok && settings::current(&app).model.active == model.id {
                dictation::use_model(&app, Some(models::path(&dir, model)));
            }
            emit(&app);
        });
    }
}

/// Reports a download's progress to the window and the tray.
struct Progress {
    app: AppHandle,
    model: &'static Model,
    cancel: Arc<AtomicBool>,
    last_emit: Option<Instant>,
    /// Where the speed is measured from: (when, bytes).
    sample: Option<(Instant, u64)>,
    speed: f64,
}

impl Hooks for Progress {
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn progress(&mut self, done: u64) {
        let now = Instant::now();
        match self.sample {
            Some((at, bytes)) if now - at >= SPEED_WINDOW => {
                self.speed = done.saturating_sub(bytes) as f64 / (now - at).as_secs_f64();
                self.sample = Some((now, done));
            }
            Some(_) => {}
            None => self.sample = Some((now, done)),
        }
        if self.last_emit.is_some_and(|t| now - t < EMIT_EVERY) && done < self.model.size {
            return;
        }
        self.last_emit = Some(now);
        if let Some(Job::Downloading { done: d, speed, .. }) = models(&self.app)
            .inner
            .lock()
            .unwrap()
            .jobs
            .get_mut(self.model.id)
        {
            *d = done;
            *speed = self.speed;
        }
        let percent = (done as f64 * 100.0 / self.model.size as f64).floor() as u32;
        tray::set_download(&self.app, Some((self.model.name, percent, self.speed)));
        emit(&self.app);
    }
}

/// Starts downloading `id` (or resumes it). `Riscarica` and `Riprova` too.
#[tauri::command]
#[specta::specta]
pub fn download_model(app: AppHandle, id: String) -> Result<ModelsView, String> {
    let model = models::find(&id).ok_or_else(|| format!("unknown model {id}"))?;
    let m = models(&app);
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut inner = m.inner.lock().unwrap();
        if inner
            .jobs
            .values()
            .any(|j| matches!(j, Job::Downloading { .. }))
        {
            return Err("another download is in progress".into());
        }
        if matches!(inner.jobs.get(model.id), Some(Job::Verifying)) {
            return Err("the model is being checked".into());
        }
        let corrupt = matches!(inner.jobs.get(model.id), Some(Job::Corrupt))
            || matches!(
                models::scan(&m.dir, model),
                OnDisk::Corrupt | OnDisk::Unverified
            );
        if corrupt {
            tracing::info!(
                model = model.id,
                "deleting a corrupt model to download it again"
            );
            models::delete(&m.dir, model).map_err(|e| e.to_string())?;
        } else if models::scan(&m.dir, model) == OnDisk::Ready {
            return Err("the model is already downloaded".into());
        }
        let done = match models::scan(&m.dir, model) {
            OnDisk::Partial(bytes) => bytes,
            _ => 0,
        };
        inner.jobs.insert(
            model.id,
            Job::Downloading {
                done,
                speed: 0.0,
                cancel: cancel.clone(),
            },
        );
    }
    tracing::info!(model = model.id, url = %model.url(), "download started");

    let dir = m.dir.clone();
    let worker = app.clone();
    std::thread::Builder::new()
        .name("download".into())
        .spawn(move || {
            let app = worker;
            let mut progress = Progress {
                app: app.clone(),
                model,
                cancel,
                last_emit: None,
                sample: None,
                speed: 0.0,
            };
            let result = download::download(model, &model.url(), &dir, &mut progress);
            tray::set_download(&app, None);
            {
                let m = models(&app);
                let mut inner = m.inner.lock().unwrap();
                match result {
                    Ok(()) => {
                        inner.jobs.remove(model.id);
                    }
                    Err(DownloadError::Cancelled) => {
                        tracing::info!(model = model.id, "download cancelled");
                        inner.jobs.remove(model.id);
                    }
                    Err(e) => {
                        tracing::error!(model = model.id, "download failed: {e}");
                        inner.jobs.insert(model.id, Job::Failed(e.into()));
                    }
                }
            }
            if models::scan(&dir, model) == OnDisk::Ready {
                activate(&app, model);
                fetch_langid(&app);
            }
            emit(&app);
        })
        .map_err(|e| e.to_string())?;
    Ok(view(&app))
}

/// A model just downloaded becomes the active one.
fn activate(app: &AppHandle, model: &Model) {
    if settings::current(app).model.active == model.id {
        // Already the choice (the first run): the Motore had no model.
        dictation::use_model(app, ready_path(app, model.id));
    } else {
        settings::set_active_model(app, model.id);
    }
}

/// Stops a download, or throws away a stopped one: the `.part` is deleted.
#[tauri::command]
#[specta::specta]
pub fn cancel_download(app: AppHandle, id: String) -> Result<ModelsView, String> {
    let model = models::find(&id).ok_or_else(|| format!("unknown model {id}"))?;
    let m = models(&app);
    {
        let mut inner = m.inner.lock().unwrap();
        match inner.jobs.get(model.id) {
            Some(Job::Downloading { cancel, .. }) => {
                // The download thread deletes the part and reports.
                cancel.store(true, Ordering::Relaxed);
            }
            _ => {
                inner.jobs.remove(model.id);
                match std::fs::remove_file(models::part_path(&m.dir, model)) {
                    Ok(()) => tracing::info!(model = model.id, "partial download deleted"),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e.to_string()),
                }
            }
        }
    }
    let v = view(&app);
    let _ = v.clone().emit(&app);
    Ok(v)
}

/// Deletes a downloaded model. Not the active one: switch first.
#[tauri::command]
#[specta::specta]
pub fn delete_model(app: AppHandle, id: String) -> Result<ModelsView, String> {
    let model = models::find(&id).ok_or_else(|| format!("unknown model {id}"))?;
    if settings::current(&app).model.active == model.id {
        return Err("the active model cannot be deleted".into());
    }
    let m = models(&app);
    {
        let mut inner = m.inner.lock().unwrap();
        if matches!(
            inner.jobs.get(model.id),
            Some(Job::Downloading { .. } | Job::Verifying)
        ) {
            return Err("the model is busy".into());
        }
        models::delete(&m.dir, model).map_err(|e| e.to_string())?;
        inner.jobs.remove(model.id);
    }
    tracing::info!(model = model.id, "model deleted");
    let v = view(&app);
    let _ = v.clone().emit(&app);
    Ok(v)
}

/// Makes a downloaded model the active one.
#[tauri::command]
#[specta::specta]
pub fn use_model(app: AppHandle, id: String) -> Result<ModelsView, String> {
    let model = models::find(&id).ok_or_else(|| format!("unknown model {id}"))?;
    if ready_path(&app, model.id).is_none() {
        return Err("the model is not downloaded".into());
    }
    settings::set_active_model(&app, model.id);
    Ok(view(&app))
}

/// The Modello section's state. Also checks files put there by hand since
/// the last look.
#[tauri::command]
#[specta::specta]
pub fn get_models(app: AppHandle) -> ModelsView {
    {
        // A failed download whose file has since been put there by hand.
        let m = models(&app);
        let mut inner = m.inner.lock().unwrap();
        inner.jobs.retain(|id, job| {
            !(matches!(job, Job::Failed(_))
                && models::find(id)
                    .is_some_and(|model| models::scan(&m.dir, model) == OnDisk::Unverified))
        });
    }
    verify_unverified(&app);
    view(&app)
}

/// Opens the models folder in the file manager.
#[tauri::command]
#[specta::specta]
pub fn open_models_folder(app: AppHandle) -> Result<(), String> {
    let dir = models(&app).dir.clone();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    app.opener()
        .open_path(dir.display().to_string(), None::<&str>)
        .map_err(|e| e.to_string())
}
