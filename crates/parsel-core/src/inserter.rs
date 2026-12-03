//! The seam between the Dettatura and the Inserimento.
//!
//! The real implementation (clipboard + `Ctrl+V` with enigo) lives in the app.

use crate::dictation::InsertOutcome;

/// Puts text into the focused window.
pub trait Inserter {
    fn insert(&mut self, text: &str) -> InsertOutcome;
}
