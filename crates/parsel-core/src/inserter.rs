//! The seam between the Dettatura and the Inserimento.
//!
//! The real implementation is [`crate::insertion::Inserimento`], with the
//! platform parts in the app.

use crate::dictation::{InsertOutcome, Millis};

/// Puts text into the focused window. Times are on the worker's monotonic
/// clock.
pub trait Inserter {
    fn insert(&mut self, now: Millis, text: &str) -> InsertOutcome;
    /// Lets time pass for work left after an insert (restoring the
    /// clipboard). Returns when to call again, if anything is pending.
    fn poll(&mut self, _now: Millis) -> Option<Millis> {
        None
    }
    /// Finishes pending work before exit.
    fn flush(&mut self) {}
}
