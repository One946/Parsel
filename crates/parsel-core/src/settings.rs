//! The user's settings and `settings.toml` (#15, #26).
//!
//! The file sits in the app's config folder. It is read once, at startup, and
//! rewritten whole (every key) on each change, atomically: a temporary file
//! first, then a rename. Reading is lenient:
//!
//! - unknown keys are ignored;
//! - a missing key takes its default, silently;
//! - an invalid value takes its default, with a warning;
//! - a file that cannot be read as TOML is renamed to `settings.toml.bak`,
//!   and Parsel starts from the defaults.
//!
//! The model state is not here: it comes from the models folder (#14).

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::dictation::{self, Mode};
use crate::insertion::{InsertMode, InsertSettings, PasteKeys};
use crate::runtime::Config;
use crate::transcriber::TranscribeOptions;

/// The version of the file's layout.
pub const SCHEMA: i64 = 1;
pub const FILE_NAME: &str = "settings.toml";
/// Where an unreadable file is moved, next to [`FILE_NAME`].
pub const BACKUP_NAME: &str = "settings.toml.bak";

/// The Dettatura hotkey, as a physical key code (#6). On macOS the fallback
/// `⌃⇧Space` of #6, until Caps Lock remapped to F13 with `hidutil` is verified
/// (#11) and wired in (#30): Caps Lock alone does not work as a global
/// shortcut.
#[cfg(target_os = "macos")]
pub const DEFAULT_HOTKEY: &str = "Control+Shift+Space";
#[cfg(not(target_os = "macos"))]
pub const DEFAULT_HOTKEY: &str = "Pause";
/// `dictation.language` for "let the model detect it".
pub const AUTO_LANGUAGE: &str = "auto";
/// `dictation.spoken_languages` by default: the interface's languages.
pub const DEFAULT_SPOKEN: &[&str] = &["it", "en"];
/// `dictation.microphone` for the OS's default input, following its changes.
pub const SYSTEM_MICROPHONE: &str = "system-default";
/// The catalog id of the default model (#14).
pub const DEFAULT_MODEL: &str = crate::models::DEFAULT;

/// The languages Whisper knows, as ISO 639-1 codes (plus `haw` and `yue`,
/// which have none), in the model's order.
pub const LANGUAGES: &[&str] = &[
    "en", "zh", "de", "es", "ru", "ko", "fr", "ja", "pt", "tr", "pl", "ca", "nl", "ar", "sv", "it",
    "id", "hi", "fi", "vi", "he", "uk", "el", "ms", "cs", "ro", "da", "hu", "ta", "no", "th", "ur",
    "hr", "bg", "lt", "la", "mi", "ml", "cy", "sk", "te", "fa", "lv", "bn", "sr", "az", "sl", "kn",
    "et", "mk", "br", "eu", "is", "hy", "ne", "mn", "bs", "kk", "sq", "sw", "gl", "mr", "pa", "si",
    "km", "sn", "yo", "so", "af", "oc", "ka", "be", "tg", "sd", "gu", "am", "yi", "lo", "uz", "fo",
    "ht", "ps", "tk", "nn", "mt", "sa", "lb", "my", "bo", "tl", "mg", "as", "tt", "haw", "ln",
    "ha", "ba", "jw", "su", "yue",
];

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Settings {
    pub dictation: DictationSettings,
    pub insertion: InsertionSettings,
    pub model: ModelSettings,
    pub general: GeneralSettings,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DictationSettings {
    /// A physical key code (`"Pause"`, `"F13"`), optionally with modifiers
    /// (`"Control+Shift+KeyD"`). The app checks it can be registered.
    pub hotkey: String,
    pub mode: Mode,
    /// [`AUTO_LANGUAGE`] or one of [`LANGUAGES`].
    pub language: String,
    /// The languages the user speaks, from [`LANGUAGES`]: with
    /// [`AUTO_LANGUAGE`], a detected language outside these is not trusted
    /// (#43). Never empty.
    pub spoken_languages: Vec<String>,
    /// Terms the model should expect: Whisper's `initial_prompt`.
    pub vocabulary: String,
    /// [`SYSTEM_MICROPHONE`] or a device name.
    pub microphone: String,
    pub sound: bool,
}

impl Default for DictationSettings {
    fn default() -> Self {
        Self {
            hotkey: DEFAULT_HOTKEY.into(),
            mode: Mode::default(),
            language: AUTO_LANGUAGE.into(),
            spoken_languages: DEFAULT_SPOKEN.iter().map(|&l| l.into()).collect(),
            vocabulary: String::new(),
            microphone: SYSTEM_MICROPHONE.into(),
            sound: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct InsertionSettings {
    pub mode: InsertMode,
    pub paste_shortcut: PasteKeys,
    /// Press Enter after the Inserimento.
    pub auto_enter: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ModelSettings {
    /// A model id from the catalog (#14): [`crate::models::CATALOG`].
    pub active: String,
    pub unload_after: UnloadAfter,
}

impl Default for ModelSettings {
    fn default() -> Self {
        Self {
            active: DEFAULT_MODEL.into(),
            unload_after: UnloadAfter::default(),
        }
    }
}

/// When the model leaves (V)RAM after the last Dettatura.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum UnloadAfter {
    #[serde(rename = "never")]
    Never,
    #[default]
    #[serde(rename = "5m")]
    FiveMinutes,
    #[serde(rename = "15m")]
    FifteenMinutes,
    #[serde(rename = "1h")]
    OneHour,
}

impl UnloadAfter {
    /// How long the model stays in memory without a Dettatura; `None`: for
    /// ever.
    pub fn duration(self) -> Option<std::time::Duration> {
        let minutes = match self {
            UnloadAfter::Never => return None,
            UnloadAfter::FiveMinutes => 5,
            UnloadAfter::FifteenMinutes => 15,
            UnloadAfter::OneHour => 60,
        };
        Some(std::time::Duration::from_secs(minutes * 60))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GeneralSettings {
    pub autostart: bool,
    pub ui_language: UiLanguage,
    pub onboarding_done: bool,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            autostart: true,
            ui_language: UiLanguage::default(),
            onboarding_done: false,
        }
    }
}

/// The language of the settings window, the tray and the Indicatore.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "lowercase")]
pub enum UiLanguage {
    /// The OS's language if it is Italian or English, else English.
    #[default]
    System,
    It,
    En,
}

/// A [`UiLanguage`] once the OS's has been looked up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    It,
    En,
}

impl UiLanguage {
    /// The language to show, given the OS's locale (`"it-IT"`, `"en_US"`).
    pub fn resolve(self, os_locale: Option<&str>) -> Lang {
        match self {
            UiLanguage::It => Lang::It,
            UiLanguage::En => Lang::En,
            UiLanguage::System => match os_locale {
                Some(l) if l.to_ascii_lowercase().starts_with("it") => Lang::It,
                _ => Lang::En,
            },
        }
    }
}

impl Settings {
    /// The defaults, keeping what "Ripristina impostazioni" must not touch:
    /// the active model and whether the onboarding was done.
    pub fn reset(&self) -> Settings {
        let mut s = Settings::default();
        s.model.active = self.model.active.clone();
        s.general.onboarding_done = self.general.onboarding_done;
        s
    }

    /// What the Dettatura runtime needs from the settings.
    pub fn runtime_config(&self) -> Config {
        let d = &self.dictation;
        let vocabulary = d.vocabulary.trim();
        Config {
            dictation: dictation::Settings {
                mode: d.mode,
                sound: d.sound,
            },
            transcribe: TranscribeOptions {
                language: (d.language != AUTO_LANGUAGE).then(|| d.language.clone()),
                prompt: (!vocabulary.is_empty()).then(|| vocabulary.to_owned()),
                spoken: d.spoken_languages.clone(),
            },
            insert: InsertSettings {
                mode: self.insertion.mode,
                paste_keys: self.insertion.paste_shortcut,
                auto_send: self.insertion.auto_enter,
            },
            microphone: (d.microphone != SYSTEM_MICROPHONE).then(|| d.microphone.clone()),
        }
    }
}

/// The result of [`load`].
#[derive(Debug)]
pub struct Loaded {
    pub settings: Settings,
    /// Invalid values that were replaced by their defaults.
    pub warnings: Vec<String>,
    /// Where the unreadable file was moved, if it was. The user must be told.
    pub backup: Option<PathBuf>,
    /// Whether the file was there.
    pub existed: bool,
}

/// Reads the settings at `path`. Never fails: whatever goes wrong ends in
/// defaults, reported in [`Loaded`].
pub fn load(path: &Path) -> Loaded {
    let mut loaded = Loaded {
        settings: Settings::default(),
        warnings: Vec::new(),
        backup: None,
        existed: false,
    };
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return loaded,
        Err(e) => {
            loaded.existed = true;
            tracing::error!(path = %path.display(), "settings unreadable: {e}");
            loaded.backup = back_up(path);
            return loaded;
        }
    };
    loaded.existed = true;
    match parse(&text) {
        Ok((settings, warnings)) => {
            for w in &warnings {
                tracing::warn!("settings: {w}");
            }
            loaded.settings = settings;
            loaded.warnings = warnings;
        }
        Err(e) => {
            tracing::error!(path = %path.display(), "settings are not valid TOML: {e}");
            loaded.backup = back_up(path);
        }
    }
    loaded
}

/// Moves an unreadable file aside, replacing an older backup.
fn back_up(path: &Path) -> Option<PathBuf> {
    let backup = path.with_file_name(BACKUP_NAME);
    match std::fs::rename(path, &backup) {
        Ok(()) => {
            tracing::warn!(backup = %backup.display(), "settings moved aside; using the defaults");
            Some(backup)
        }
        Err(e) => {
            tracing::error!("settings could not be moved aside: {e}");
            None
        }
    }
}

/// Parses the text of `settings.toml`. Fails only if it is not TOML; bad
/// values become their defaults and come back as warnings.
pub fn parse(text: &str) -> Result<(Settings, Vec<String>), toml::de::Error> {
    let table: toml::Table = text.parse()?;
    let mut r = Reader {
        table: &table,
        warnings: Vec::new(),
    };
    match table.get("schema").map(toml::Value::as_integer) {
        None | Some(Some(SCHEMA)) => {}
        Some(other) => r.warn(format!(
            "schema {} is not {SCHEMA}: reading what this version knows",
            other.map_or_else(|| "?".into(), |n| n.to_string())
        )),
    }

    let d = DictationSettings::default();
    let dictation = DictationSettings {
        hotkey: r.get("dictation", "hotkey", d.hotkey, |h: &String| {
            !h.trim().is_empty() && !h.eq_ignore_ascii_case("escape")
        }),
        mode: r.get("dictation", "mode", d.mode, any),
        language: r.get("dictation", "language", d.language, |l: &String| {
            l == AUTO_LANGUAGE || LANGUAGES.contains(&l.as_str())
        }),
        spoken_languages: r.get(
            "dictation",
            "spoken_languages",
            d.spoken_languages,
            |l: &Vec<String>| valid_spoken(l),
        ),
        vocabulary: r.get("dictation", "vocabulary", d.vocabulary, any),
        microphone: r.get("dictation", "microphone", d.microphone, |m: &String| {
            !m.trim().is_empty()
        }),
        sound: r.get("dictation", "sound", d.sound, any),
    };
    let i = InsertionSettings::default();
    let insertion = InsertionSettings {
        mode: r.get("insertion", "mode", i.mode, any),
        paste_shortcut: r.get("insertion", "paste_shortcut", i.paste_shortcut, any),
        auto_enter: r.get("insertion", "auto_enter", i.auto_enter, any),
    };
    let m = ModelSettings::default();
    let model = ModelSettings {
        active: r.get("model", "active", m.active, |a: &String| {
            crate::models::find(a).is_some()
        }),
        unload_after: r.get("model", "unload_after", m.unload_after, any),
    };
    let g = GeneralSettings::default();
    let general = GeneralSettings {
        autostart: r.get("general", "autostart", g.autostart, any),
        ui_language: r.get("general", "ui_language", g.ui_language, any),
        onboarding_done: r.get("general", "onboarding_done", g.onboarding_done, any),
    };
    let settings = Settings {
        dictation,
        insertion,
        model,
        general,
    };
    Ok((settings, r.warnings))
}

/// Whisper languages, at least one, each once.
fn valid_spoken(languages: &[String]) -> bool {
    !languages.is_empty()
        && languages
            .iter()
            .enumerate()
            .all(|(i, l)| LANGUAGES.contains(&l.as_str()) && !languages[..i].contains(l))
}

/// Any value of the right type is valid.
fn any<T>(_: &T) -> bool {
    true
}

/// Reads keys out of the parsed file, collecting warnings.
struct Reader<'a> {
    table: &'a toml::Table,
    warnings: Vec<String>,
}

impl Reader<'_> {
    fn warn(&mut self, warning: String) {
        self.warnings.push(warning);
    }

    /// `section.key`, or `default` if it is missing or not valid.
    fn get<T>(&mut self, section: &str, key: &str, default: T, valid: impl Fn(&T) -> bool) -> T
    where
        T: DeserializeOwned + Serialize,
    {
        let Some(value) = self.table.get(section) else {
            return default;
        };
        let Some(table) = value.as_table() else {
            // Warn once per section, on its first key.
            if !self
                .warnings
                .iter()
                .any(|w| w.starts_with(&format!("[{section}]")))
            {
                self.warn(format!("[{section}] is not a table: using its defaults"));
            }
            return default;
        };
        let Some(value) = table.get(key) else {
            return default;
        };
        match value.clone().try_into::<T>() {
            Ok(v) if valid(&v) => v,
            _ => {
                let fallback = toml::Value::try_from(&default)
                    .map(|v| v.to_string())
                    .unwrap_or_default();
                self.warn(format!(
                    "{section}.{key} = {value} is not valid: using {fallback}"
                ));
                default
            }
        }
    }
}

/// The comment at the top of the file.
const HEADER: &str = "\
# Parsel settings. Parsel reads this file when it starts, and rewrites it
# whole when a setting changes in its window: edits made here while Parsel
# is running may be overwritten.
";

/// The file's text: the header, the schema, every key.
pub fn to_toml(settings: &Settings) -> String {
    #[derive(Serialize)]
    struct File<'a> {
        schema: i64,
        dictation: &'a DictationSettings,
        insertion: &'a InsertionSettings,
        model: &'a ModelSettings,
        general: &'a GeneralSettings,
    }
    let body = toml::to_string(&File {
        schema: SCHEMA,
        dictation: &settings.dictation,
        insertion: &settings.insertion,
        model: &settings.model,
        general: &settings.general,
    })
    .expect("settings always serialize");
    format!("{HEADER}\n{body}")
}

/// Writes `settings` to `path` atomically: a temporary file next to it, then
/// a rename over it. A crash leaves the old file or the new one, never half.
pub fn save(path: &Path, settings: &Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = temp_path(path);
    let written = (|| {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(to_toml(settings).as_bytes())?;
        file.sync_all()
    })();
    let result = written.and_then(|()| std::fs::rename(&tmp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// The temporary file [`save`] writes before the rename.
pub fn temp_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".tmp");
    path.with_file_name(name)
}
