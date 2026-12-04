//! The Inserimento's platform parts (#24): keys with enigo, the clipboard and
//! the foreground window per OS. The policy is `parsel_core::insertion`.

use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use parsel_core::insertion::{Inserimento, InsertSettings, Keys, PasteKeys};

#[cfg(target_os = "windows")]
use parsel_win32::{Win32Clipboard as PlatformClipboard, Win32Foreground as PlatformForeground};

#[cfg(not(target_os = "windows"))]
mod other;
#[cfg(not(target_os = "windows"))]
use other::{ArboardClipboard as PlatformClipboard, NoForeground as PlatformForeground};

pub type AppInserimento = Inserimento<PlatformClipboard, EnigoKeys, PlatformForeground>;

/// Builds the Inserimento. Call it on the thread that will use it: on
/// Windows the clipboard window belongs to that thread.
pub fn inserimento(settings: InsertSettings) -> AppInserimento {
    Inserimento::new(
        settings,
        PlatformClipboard::new(),
        EnigoKeys::new(),
        PlatformForeground,
    )
}

/// Simulated keys. `None` if enigo could not start: every call fails.
pub struct EnigoKeys(Option<Enigo>);

impl EnigoKeys {
    fn new() -> Self {
        Self(
            Enigo::new(&Settings::default())
                .inspect_err(|e| tracing::error!("keyboard simulation unavailable: {e}"))
                .ok(),
        )
    }

    fn enigo(&mut self) -> Result<&mut Enigo, String> {
        self.0
            .as_mut()
            .ok_or_else(|| "no keyboard simulation".into())
    }
}

impl Keys for EnigoKeys {
    fn paste(&mut self, keys: PasteKeys) -> Result<(), String> {
        let (modifiers, key) = combo(keys);
        let enigo = self.enigo()?;
        let mut result = Ok(());
        let mut pressed = 0;
        for m in modifiers {
            result = enigo.key(*m, Direction::Press);
            if result.is_err() {
                break;
            }
            pressed += 1;
        }
        if result.is_ok() {
            // Terminals wrap a paste in bracketed-paste markers, so a
            // multi-line Dettatura does not submit a prompt.
            result = enigo.key(key, Direction::Click);
        }
        // Always release what was pressed, even if a step failed.
        for m in modifiers[..pressed].iter().rev() {
            let release = enigo.key(*m, Direction::Release);
            result = result.and(release);
        }
        result.map_err(|e| e.to_string())
    }

    fn type_text(&mut self, text: &str) -> Result<(), String> {
        self.enigo()?.text(text).map_err(|e| e.to_string())
    }

    fn enter(&mut self) -> Result<(), String> {
        self.enigo()?
            .key(Key::Return, Direction::Click)
            .map_err(|e| e.to_string())
    }
}

/// The modifiers and the key of a paste preset. On Windows `V` by virtual
/// key, so it works whatever the keyboard layout.
fn combo(keys: PasteKeys) -> (&'static [Key], Key) {
    #[cfg(target_os = "windows")]
    let v = Key::V;
    #[cfg(not(target_os = "windows"))]
    let v = Key::Unicode('v');
    #[cfg(target_os = "macos")]
    const PRIMARY: Key = Key::Meta;
    #[cfg(not(target_os = "macos"))]
    const PRIMARY: Key = Key::Control;
    match keys {
        PasteKeys::CtrlV | PasteKeys::CmdV => (&[PRIMARY], v),
        PasteKeys::CtrlShiftV => (&[PRIMARY, Key::Shift], v),
        #[cfg(not(target_os = "macos"))]
        PasteKeys::ShiftInsert => (&[Key::Shift], Key::Insert),
        // No Insert key on a Mac.
        #[cfg(target_os = "macos")]
        PasteKeys::ShiftInsert => (&[PRIMARY], v),
    }
}
