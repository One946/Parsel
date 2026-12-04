//! The clipboard on macOS and Linux, until their ports (#30, #31): text only,
//! and no receipt, so the restore waits for the core's timeout. No elevation
//! check.

use parsel_core::insertion::{Clipboard, Foreground, Target};

pub struct ArboardClipboard {
    clipboard: Option<arboard::Clipboard>,
    /// What [`Clipboard::offer`] put on the clipboard.
    offered: Option<String>,
}

impl ArboardClipboard {
    pub fn new() -> Self {
        Self {
            clipboard: arboard::Clipboard::new()
                .inspect_err(|e| tracing::error!("clipboard unavailable: {e}"))
                .ok(),
            offered: None,
        }
    }

    fn get(&mut self) -> Result<&mut arboard::Clipboard, String> {
        self.clipboard.as_mut().ok_or_else(|| "no clipboard".into())
    }
}

impl Default for ArboardClipboard {
    fn default() -> Self {
        Self::new()
    }
}

impl Clipboard for ArboardClipboard {
    type Saved = Option<String>;

    fn save(&mut self) -> Result<Option<String>, String> {
        Ok(self.get()?.get_text().ok())
    }

    fn offer(&mut self, text: &str) -> Result<(), String> {
        self.get()?.set_text(text).map_err(|e| e.to_string())?;
        self.offered = Some(text.to_owned());
        Ok(())
    }

    fn copy(&mut self, text: &str) -> Result<(), String> {
        self.offered = None;
        self.get()?.set_text(text).map_err(|e| e.to_string())
    }

    fn take_reads(&mut self) -> u32 {
        0
    }

    fn is_ours(&mut self) -> bool {
        let Some(offered) = self.offered.clone() else {
            return false;
        };
        self.get()
            .ok()
            .and_then(|c| c.get_text().ok())
            .is_some_and(|t| t == offered)
    }

    fn restore(&mut self, saved: Option<String>) -> Result<(), String> {
        self.offered = None;
        let clipboard = self.get()?;
        match saved {
            Some(text) => clipboard.set_text(text),
            None => clipboard.clear(),
        }
        .map_err(|e| e.to_string())
    }
}

pub struct NoForeground;

impl Foreground for NoForeground {
    fn target(&mut self) -> Option<Target> {
        None
    }
}
