//! The Inserimento `paste`: text on the clipboard, then the paste shortcut
//! (#3, #5, #23).
//!
//! Not yet: restoring the clipboard "a ricevuta", the `type` and
//! `clipboard-only` modes, the Fallback appunti (#24).

use std::time::Duration;

use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use parsel_core::dictation::InsertOutcome;
use parsel_core::inserter::Inserter;

/// Time for the clipboard owner change to reach other apps before the paste.
const SETTLE: Duration = Duration::from_millis(30);

pub struct PasteInserter {
    clipboard: Option<arboard::Clipboard>,
    enigo: Option<Enigo>,
}

impl PasteInserter {
    pub fn new() -> Self {
        let clipboard = arboard::Clipboard::new()
            .inspect_err(|e| tracing::error!("clipboard unavailable: {e}"))
            .ok();
        let enigo = Enigo::new(&Settings::default())
            .inspect_err(|e| tracing::error!("keyboard simulation unavailable: {e}"))
            .ok();
        Self { clipboard, enigo }
    }

    fn paste(&mut self, text: &str) -> Result<(), String> {
        let clipboard = self.clipboard.as_mut().ok_or("no clipboard")?;
        let enigo = self.enigo.as_mut().ok_or("no keyboard simulation")?;
        clipboard.set_text(text).map_err(|e| e.to_string())?;
        std::thread::sleep(SETTLE);

        // Windows Terminal and other terminals wrap a paste in bracketed-paste
        // markers, so a multi-line Dettatura does not submit a prompt.
        let (modifier, v) = paste_keys();
        enigo
            .key(modifier, Direction::Press)
            .map_err(|e| e.to_string())?;
        let result = enigo.key(v, Direction::Click);
        // Always release the modifier, even if the click failed.
        let release = enigo.key(modifier, Direction::Release);
        result.and(release).map_err(|e| e.to_string())
    }
}

impl Inserter for PasteInserter {
    fn insert(&mut self, text: &str) -> InsertOutcome {
        match self.paste(text) {
            Ok(()) => InsertOutcome::Inserted,
            Err(e) => {
                tracing::error!("paste failed: {e}");
                InsertOutcome::Failed
            }
        }
    }
}

/// The paste shortcut. On Windows `V` by virtual key, so it works whatever the
/// keyboard layout. The per-OS presets of the settings come with #26.
fn paste_keys() -> (Key, Key) {
    #[cfg(target_os = "windows")]
    return (Key::Control, Key::V);
    #[cfg(target_os = "macos")]
    return (Key::Meta, Key::Unicode('v'));
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    return (Key::Control, Key::Unicode('v'));
}
