//! The Inserimento (#24): how a transcript reaches the focused window.
//!
//! [`Inserimento`] holds the policy and is tested with fakes and virtual time;
//! the app implements the platform parts: [`Clipboard`], [`Keys`] and
//! [`Foreground`].
//!
//! - `paste` (default): the user's clipboard is saved, the transcript is
//!   *offered* on the clipboard (rendered on demand, so each read is seen, and
//!   kept out of the clipboard history), the paste shortcut is sent, and the
//!   user's clipboard is put back "a ricevuta": once the target has read the
//!   transcript and [`QUIET_MS`] pass without new reads, or after
//!   [`RECEIPT_TIMEOUT_MS`] with no reads at all. Reads before the shortcut
//!   are not trusted (clipboard monitors), and nothing is restored if the
//!   clipboard no longer holds the transcript (the user copied something).
//! - `type`: the text is typed; the clipboard is not touched.
//! - `clipboard-only`: the text is copied for the user to paste.
//!
//! A window that runs elevated (above Parsel's integrity level) does not take
//! simulated keys: the text is copied instead, as a Fallback appunti.

use crate::dictation::{InsertOutcome, Millis};
use crate::inserter::Inserter;

/// How long after the last read of the transcript the clipboard is restored.
pub const QUIET_MS: Millis = 200;
/// How long to wait for a first read before restoring anyway.
pub const RECEIPT_TIMEOUT_MS: Millis = 8_000;
/// How often [`Inserimento::poll`] wants to run while a restore is pending.
pub const POLL_MS: Millis = 10;
/// Two Dettature in the same window within this time are joined by a space.
pub const SPACING_MS: Millis = 30_000;

/// How the transcript is delivered (#5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "kebab-case")]
pub enum InsertMode {
    #[default]
    Paste,
    Type,
    ClipboardOnly,
}

/// The paste shortcut presets (#15): `Ctrl+V` (the default),
/// `Ctrl+Shift+V`, `Shift+Insert` on Windows and Linux; `⌘V` on macOS. A
/// file moved between OSes keeps working: `CtrlV` and `CmdV` both press the
/// OS's primary modifier with V.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum PasteKeys {
    #[serde(rename = "ctrl+v")]
    CtrlV,
    #[serde(rename = "ctrl+shift+v")]
    CtrlShiftV,
    #[serde(rename = "shift+insert")]
    ShiftInsert,
    #[serde(rename = "cmd+v")]
    CmdV,
}

impl Default for PasteKeys {
    fn default() -> Self {
        if cfg!(target_os = "macos") {
            PasteKeys::CmdV
        } else {
            PasteKeys::CtrlV
        }
    }
}

/// The Inserimento's settings. Edited in the settings window (#26).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InsertSettings {
    pub mode: InsertMode,
    pub paste_keys: PasteKeys,
    /// Press Enter after the Inserimento. Off by default.
    pub auto_send: bool,
}

/// The system clipboard.
pub trait Clipboard {
    /// A copy of the clipboard's contents, all formats.
    type Saved;
    fn save(&mut self) -> Result<Self::Saved, String>;
    /// Puts `text` on the clipboard, rendered when an app reads it (each read
    /// counted by [`Clipboard::take_reads`]) and kept out of the clipboard
    /// history.
    fn offer(&mut self, text: &str) -> Result<(), String>;
    /// Puts `text` on the clipboard for the user.
    fn copy(&mut self, text: &str) -> Result<(), String>;
    /// How many times the offered text was read since the last call.
    fn take_reads(&mut self) -> u32;
    /// Whether the clipboard still holds what [`Clipboard::offer`] put there.
    fn is_ours(&mut self) -> bool;
    fn restore(&mut self, saved: Self::Saved) -> Result<(), String>;
}

/// Simulated keyboard input.
pub trait Keys {
    fn paste(&mut self, keys: PasteKeys) -> Result<(), String>;
    fn type_text(&mut self, text: &str) -> Result<(), String>;
    fn enter(&mut self) -> Result<(), String>;
}

/// The window in the foreground.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    /// Tells windows apart (a window handle).
    pub id: u64,
    /// Runs above Parsel's integrity level, so it ignores simulated keys.
    pub elevated: bool,
}

pub trait Foreground {
    fn target(&mut self) -> Option<Target>;
}

/// A restore waiting for the target to read the transcript.
struct Pending<S> {
    saved: Option<S>,
    sent_at: Millis,
    last_read: Option<Millis>,
}

/// The last text inserted, to join consecutive Dettature with a space.
struct Last {
    window: u64,
    at: Millis,
    ends_with_space: bool,
}

pub struct Inserimento<C: Clipboard, K: Keys, F: Foreground> {
    pub settings: InsertSettings,
    clipboard: C,
    keys: K,
    foreground: F,
    pending: Option<Pending<C::Saved>>,
    last: Option<Last>,
}

impl<C: Clipboard, K: Keys, F: Foreground> Inserimento<C, K, F> {
    pub fn new(settings: InsertSettings, clipboard: C, keys: K, foreground: F) -> Self {
        Self {
            settings,
            clipboard,
            keys,
            foreground,
            pending: None,
            last: None,
        }
    }

    /// Delivers `text` at `now`.
    pub fn insert(&mut self, now: Millis, text: &str) -> InsertOutcome {
        let target = self.foreground.target();
        let last = self.last.take();
        if self.settings.mode == InsertMode::ClipboardOnly || target.is_some_and(|t| t.elevated) {
            return self.copy(text);
        }

        let spaced;
        let text = if needs_space(last.as_ref(), target, now, text) {
            spaced = format!(" {text}");
            spaced.as_str()
        } else {
            text
        };
        let delivered = match self.settings.mode {
            InsertMode::Type => self.keys.type_text(text),
            _ => self.paste(now, text),
        };
        let delivered = delivered.and_then(|()| {
            if self.settings.auto_send {
                self.keys.enter()
            } else {
                Ok(())
            }
        });
        match delivered {
            Ok(()) => {
                if let (Some(t), false) = (target, self.settings.auto_send) {
                    self.last = Some(Last {
                        window: t.id,
                        at: now,
                        ends_with_space: text.ends_with(char::is_whitespace),
                    });
                }
                InsertOutcome::Inserted
            }
            Err(e) => {
                tracing::error!("Inserimento failed: {e}");
                InsertOutcome::Failed
            }
        }
    }

    /// Lets time pass: restores the clipboard when it is due. Returns when to
    /// call again, if a restore is pending.
    pub fn poll(&mut self, now: Millis) -> Option<Millis> {
        let pending = self.pending.as_mut()?;
        if self.clipboard.take_reads() > 0 {
            pending.last_read = Some(now);
        }
        let due = match pending.last_read {
            Some(read) => now >= read + QUIET_MS,
            None => now >= pending.sent_at + RECEIPT_TIMEOUT_MS,
        };
        if due {
            if pending.last_read.is_none() {
                tracing::warn!("the transcript was never read: restoring the clipboard");
            }
            self.restore();
            None
        } else {
            Some(now + POLL_MS)
        }
    }

    /// Restores the clipboard now, if a restore is pending. Before exit.
    pub fn flush(&mut self) {
        self.restore();
    }

    fn paste(&mut self, now: Millis, text: &str) -> Result<(), String> {
        // A Dettatura pasted while the previous one waits for its receipt:
        // the clipboard holds our transcript, the user's copy is still saved.
        let saved = match self.pending.take() {
            Some(p) => p.saved,
            None => self
                .clipboard
                .save()
                .inspect_err(|e| {
                    tracing::warn!("clipboard not saved, it will not be restored: {e}")
                })
                .ok(),
        };
        let pending = Pending {
            saved,
            sent_at: now,
            last_read: None,
        };
        if let Err(e) = self.clipboard.offer(text) {
            self.pending = Some(pending);
            self.restore();
            return Err(e);
        }
        // Reads before the shortcut are not the target's.
        self.clipboard.take_reads();
        self.pending = Some(pending);
        let sent = self.keys.paste(self.settings.paste_keys);
        if sent.is_err() {
            self.restore();
        }
        sent
    }

    fn copy(&mut self, text: &str) -> InsertOutcome {
        // The user's copy is lost either way: the clipboard is the delivery.
        self.pending = None;
        match self.clipboard.copy(text) {
            Ok(()) => InsertOutcome::Copied,
            Err(e) => {
                tracing::error!("copy failed: {e}");
                InsertOutcome::Failed
            }
        }
    }

    fn restore(&mut self) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        let Some(saved) = pending.saved else { return };
        if !self.clipboard.is_ours() {
            tracing::info!("the clipboard changed since the paste: not restored");
            return;
        }
        if let Err(e) = self.clipboard.restore(saved) {
            tracing::error!("clipboard not restored: {e}");
        }
    }
}

fn needs_space(last: Option<&Last>, target: Option<Target>, now: Millis, text: &str) -> bool {
    let (Some(last), Some(target)) = (last, target) else {
        return false;
    };
    last.window == target.id
        && now < last.at + SPACING_MS
        && !last.ends_with_space
        && !text.starts_with(char::is_whitespace)
}

impl<C: Clipboard, K: Keys, F: Foreground> Inserter for Inserimento<C, K, F> {
    fn insert(&mut self, now: Millis, text: &str, settings: InsertSettings) -> InsertOutcome {
        self.settings = settings;
        Inserimento::insert(self, now, text)
    }

    fn poll(&mut self, now: Millis) -> Option<Millis> {
        Inserimento::poll(self, now)
    }

    fn flush(&mut self) {
        Inserimento::flush(self);
    }
}
