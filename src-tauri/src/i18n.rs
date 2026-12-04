//! The few texts the Rust side shows (tray, window title), in Italian and
//! English. The settings window has its own, in the UI.

use parsel_core::settings::{Lang, UiLanguage};

/// The OS's language, e.g. `"it-IT"`.
pub fn os_locale() -> Option<String> {
    sys_locale::get_locale()
}

/// The language to show for `setting`.
pub fn resolve(setting: UiLanguage) -> Lang {
    setting.resolve(os_locale().as_deref())
}

pub struct Texts {
    pub settings: &'static str,
    pub quit: &'static str,
    pub window_title: &'static str,
    pub loading: &'static str,
    pub ready: &'static str,
    pub no_model: &'static str,
    pub engine_failed: &'static str,
    pub downloading: &'static str,
}

const IT: Texts = Texts {
    settings: "Impostazioni…",
    quit: "Esci",
    window_title: "Parsel — Impostazioni",
    loading: "Caricamento del modello…",
    ready: "Pronto",
    no_model: "Nessun modello",
    engine_failed: "Motore non disponibile",
    downloading: "download di",
};

const EN: Texts = Texts {
    settings: "Settings…",
    quit: "Quit",
    window_title: "Parsel — Settings",
    loading: "Loading the model…",
    ready: "Ready",
    no_model: "No model",
    engine_failed: "Engine unavailable",
    downloading: "downloading",
};

pub fn texts(lang: Lang) -> &'static Texts {
    match lang {
        Lang::It => &IT,
        Lang::En => &EN,
    }
}
