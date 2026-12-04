//! The Inserimento's policy (#24), on fakes and virtual time: restore "a
//! ricevuta", modes, Fallback appunti, Invio automatico, spacing.

use std::cell::RefCell;
use std::rc::Rc;

use parsel_core::dictation::{InsertOutcome, Millis};
use parsel_core::insertion::{
    Clipboard, Foreground, Inserimento, InsertMode, InsertSettings, Keys, PasteKeys, QUIET_MS,
    RECEIPT_TIMEOUT_MS, SPACING_MS, Target,
};

/// Everything the fakes saw, in order.
#[derive(Default)]
struct World {
    /// The clipboard's contents, as the user would see them.
    clipboard: String,
    /// Whether `clipboard` is the offered transcript.
    offered: bool,
    /// Reads of the offer not yet taken.
    reads: u32,
    /// Fails `save`, `offer` or the paste shortcut.
    fail_save: bool,
    fail_offer: bool,
    fail_keys: bool,
    log: Vec<String>,
    target: Option<Target>,
}

type Shared = Rc<RefCell<World>>;

struct FakeClipboard(Shared);

impl Clipboard for FakeClipboard {
    type Saved = String;

    fn save(&mut self) -> Result<String, String> {
        let w = self.0.borrow();
        if w.fail_save {
            return Err("locked".into());
        }
        Ok(w.clipboard.clone())
    }

    fn offer(&mut self, text: &str) -> Result<(), String> {
        let mut w = self.0.borrow_mut();
        if w.fail_offer {
            return Err("locked".into());
        }
        w.clipboard = text.to_owned();
        w.offered = true;
        w.log.push(format!("offer {text}"));
        Ok(())
    }

    fn copy(&mut self, text: &str) -> Result<(), String> {
        let mut w = self.0.borrow_mut();
        w.clipboard = text.to_owned();
        w.offered = false;
        w.log.push(format!("copy {text}"));
        Ok(())
    }

    fn take_reads(&mut self) -> u32 {
        std::mem::take(&mut self.0.borrow_mut().reads)
    }

    fn is_ours(&mut self) -> bool {
        self.0.borrow().offered
    }

    fn restore(&mut self, saved: String) -> Result<(), String> {
        let mut w = self.0.borrow_mut();
        w.log.push(format!("restore {saved}"));
        w.clipboard = saved;
        w.offered = false;
        Ok(())
    }
}

struct FakeKeys(Shared);

impl Keys for FakeKeys {
    fn paste(&mut self, keys: PasteKeys) -> Result<(), String> {
        let mut w = self.0.borrow_mut();
        if w.fail_keys {
            return Err("blocked".into());
        }
        w.log.push(format!("paste {keys:?}"));
        Ok(())
    }

    fn type_text(&mut self, text: &str) -> Result<(), String> {
        self.0.borrow_mut().log.push(format!("type {text}"));
        Ok(())
    }

    fn enter(&mut self) -> Result<(), String> {
        self.0.borrow_mut().log.push("enter".into());
        Ok(())
    }
}

struct FakeForeground(Shared);

impl Foreground for FakeForeground {
    fn target(&mut self) -> Option<Target> {
        self.0.borrow().target
    }
}

const NOTEPAD: Target = Target {
    id: 1,
    elevated: false,
};
const TERMINAL: Target = Target {
    id: 2,
    elevated: false,
};
const ADMIN: Target = Target {
    id: 3,
    elevated: true,
};

/// The log line of a paste with the OS's default shortcut (`CmdV` on macOS).
fn default_paste() -> String {
    format!("paste {:?}", PasteKeys::default())
}

type Ins = Inserimento<FakeClipboard, FakeKeys, FakeForeground>;

fn setup(settings: InsertSettings) -> (Ins, Shared) {
    let w = Rc::new(RefCell::new(World {
        clipboard: "user copy".into(),
        target: Some(NOTEPAD),
        ..Default::default()
    }));
    let ins = Inserimento::new(
        settings,
        FakeClipboard(w.clone()),
        FakeKeys(w.clone()),
        FakeForeground(w.clone()),
    );
    (ins, w)
}

/// Polls every `step` ms from `from` to `to`, as the worker would.
fn run_until(ins: &mut Ins, from: Millis, to: Millis) -> Option<Millis> {
    let mut t = from;
    let mut due = ins.poll(t);
    while let Some(at) = due {
        if at > to {
            break;
        }
        t = at;
        due = ins.poll(t);
    }
    due
}

fn read(w: &Shared) {
    w.borrow_mut().reads += 1;
}

fn log(w: &Shared) -> Vec<String> {
    std::mem::take(&mut w.borrow_mut().log)
}

// --- Restore "a ricevuta" ----------------------------------------------------

#[test]
fn restores_after_the_read_and_a_quiet_spell() {
    let (mut ins, w) = setup(InsertSettings::default());
    assert_eq!(ins.insert(0, "ciao"), InsertOutcome::Inserted);
    assert_eq!(log(&w), ["offer ciao", default_paste().as_str()]);

    // The target reads at 50 ms.
    run_until(&mut ins, 0, 50);
    read(&w);
    let due = run_until(&mut ins, 50, 50 + QUIET_MS - 20);
    assert!(due.is_some(), "still waiting before the quiet spell ends");
    assert_eq!(w.borrow().clipboard, "ciao");

    assert_eq!(run_until(&mut ins, 230, 400), None);
    assert_eq!(log(&w), ["restore user copy"]);
    assert_eq!(w.borrow().clipboard, "user copy");
}

#[test]
fn a_late_reader_gets_the_transcript() {
    let (mut ins, w) = setup(InsertSettings::default());
    ins.insert(0, "ciao");
    // Nothing reads for 3 s: the clipboard must still hold the transcript.
    assert!(run_until(&mut ins, 0, 3_000).is_some());
    assert_eq!(w.borrow().clipboard, "ciao");
    read(&w);
    assert_eq!(run_until(&mut ins, 3_000, 3_500), None);
    assert_eq!(log(&w)[2..], ["restore user copy"]);
}

#[test]
fn every_new_read_restarts_the_quiet_spell() {
    let (mut ins, w) = setup(InsertSettings::default());
    ins.insert(0, "ciao");
    let mut from = 0;
    for t in [20, 150, 280] {
        run_until(&mut ins, from, t);
        read(&w);
        from = t;
    }
    assert!(run_until(&mut ins, 280, 280 + QUIET_MS - 10).is_some());
    assert_eq!(run_until(&mut ins, 470, 600), None);
    assert_eq!(w.borrow().clipboard, "user copy");
}

#[test]
fn reads_before_the_shortcut_are_not_trusted() {
    let (mut ins, w) = setup(InsertSettings::default());
    // A clipboard monitor reads the offer before the shortcut is sent.
    w.borrow_mut().reads = 1;
    ins.insert(0, "ciao");
    // `insert` took the early read: no restore 200 ms later.
    assert!(run_until(&mut ins, 0, 1_000).is_some());
    assert_eq!(w.borrow().clipboard, "ciao");
}

#[test]
fn restores_after_the_timeout_when_never_read() {
    let (mut ins, w) = setup(InsertSettings::default());
    ins.insert(0, "ciao");
    assert!(run_until(&mut ins, 0, RECEIPT_TIMEOUT_MS - 10).is_some());
    assert_eq!(run_until(&mut ins, RECEIPT_TIMEOUT_MS - 10, 9_000), None);
    assert_eq!(w.borrow().clipboard, "user copy");
}

#[test]
fn does_not_restore_over_a_new_copy() {
    let (mut ins, w) = setup(InsertSettings::default());
    ins.insert(0, "ciao");
    read(&w);
    // The user copies something before the restore.
    {
        let mut w = w.borrow_mut();
        w.clipboard = "new copy".into();
        w.offered = false;
    }
    assert_eq!(run_until(&mut ins, 0, 1_000), None);
    assert_eq!(w.borrow().clipboard, "new copy");
    assert!(!log(&w).iter().any(|l| l.starts_with("restore")));
}

#[test]
fn a_second_dettatura_while_waiting_keeps_the_users_copy() {
    let (mut ins, w) = setup(InsertSettings::default());
    ins.insert(0, "uno");
    ins.insert(100, "due");
    w.borrow_mut().target = Some(TERMINAL);
    read(&w);
    assert_eq!(run_until(&mut ins, 100, 1_000), None);
    assert_eq!(w.borrow().clipboard, "user copy");
}

#[test]
fn flush_restores_at_once() {
    let (mut ins, w) = setup(InsertSettings::default());
    ins.insert(0, "ciao");
    ins.flush();
    assert_eq!(w.borrow().clipboard, "user copy");
    assert_eq!(ins.poll(10), None);
}

#[test]
fn a_failed_shortcut_restores_and_fails() {
    let (mut ins, w) = setup(InsertSettings::default());
    w.borrow_mut().fail_keys = true;
    assert_eq!(ins.insert(0, "ciao"), InsertOutcome::Failed);
    assert_eq!(w.borrow().clipboard, "user copy");
    assert_eq!(ins.poll(10), None);
}

#[test]
fn a_failed_offer_fails_and_leaves_the_clipboard() {
    let (mut ins, w) = setup(InsertSettings::default());
    w.borrow_mut().fail_offer = true;
    assert_eq!(ins.insert(0, "ciao"), InsertOutcome::Failed);
    assert_eq!(w.borrow().clipboard, "user copy");
    assert_eq!(ins.poll(10), None);
}

#[test]
fn an_unsaved_clipboard_still_pastes() {
    let (mut ins, w) = setup(InsertSettings::default());
    w.borrow_mut().fail_save = true;
    assert_eq!(ins.insert(0, "ciao"), InsertOutcome::Inserted);
    read(&w);
    assert_eq!(run_until(&mut ins, 0, 1_000), None);
    assert_eq!(w.borrow().clipboard, "ciao");
}

// --- Modes and Fallback appunti ---------------------------------------------

#[test]
fn type_mode_leaves_the_clipboard_alone() {
    let (mut ins, w) = setup(InsertSettings {
        mode: InsertMode::Type,
        ..Default::default()
    });
    assert_eq!(ins.insert(0, "perché è già così"), InsertOutcome::Inserted);
    assert_eq!(log(&w), ["type perché è già così"]);
    assert_eq!(ins.poll(10), None);
    assert_eq!(w.borrow().clipboard, "user copy");
}

#[test]
fn clipboard_only_copies() {
    let (mut ins, w) = setup(InsertSettings {
        mode: InsertMode::ClipboardOnly,
        auto_send: true,
        ..Default::default()
    });
    assert_eq!(ins.insert(0, "ciao"), InsertOutcome::Copied);
    assert_eq!(log(&w), ["copy ciao"]);
    assert_eq!(ins.poll(10), None);
}

#[test]
fn an_elevated_window_gets_the_fallback_appunti() {
    let (mut ins, w) = setup(InsertSettings::default());
    w.borrow_mut().target = Some(ADMIN);
    assert_eq!(ins.insert(0, "ciao"), InsertOutcome::Copied);
    assert_eq!(log(&w), ["copy ciao"]);
    assert_eq!(w.borrow().clipboard, "ciao");
}

#[test]
fn the_fallback_drops_a_pending_restore() {
    let (mut ins, w) = setup(InsertSettings::default());
    ins.insert(0, "uno");
    w.borrow_mut().target = Some(ADMIN);
    ins.insert(50, "due");
    assert_eq!(ins.poll(60), None);
    assert_eq!(w.borrow().clipboard, "due");
}

#[test]
fn the_paste_shortcut_follows_the_settings() {
    let (mut ins, w) = setup(InsertSettings {
        paste_keys: PasteKeys::CtrlShiftV,
        ..Default::default()
    });
    ins.insert(0, "ciao");
    assert_eq!(log(&w), ["offer ciao", "paste CtrlShiftV"]);
}

#[test]
fn auto_send_presses_enter_after_the_text() {
    let (mut ins, w) = setup(InsertSettings {
        auto_send: true,
        ..Default::default()
    });
    ins.insert(0, "ciao");
    assert_eq!(log(&w), ["offer ciao", default_paste().as_str(), "enter"]);
}

// --- Spacing -------------------------------------------------------------------

#[test]
fn consecutive_dettature_in_one_window_get_a_space() {
    let (mut ins, w) = setup(InsertSettings::default());
    ins.insert(0, "andrò là");
    ins.insert(5_000, "controlla");
    assert_eq!(log(&w)[2..], ["offer  controlla", default_paste().as_str()]);
}

#[test]
fn no_space_after_a_window_change_a_long_pause_or_whitespace() {
    let (mut ins, w) = setup(InsertSettings {
        mode: InsertMode::Type,
        ..Default::default()
    });
    ins.insert(0, "uno");
    w.borrow_mut().target = Some(TERMINAL);
    ins.insert(1_000, "due");
    ins.insert(1_000 + SPACING_MS, "tre");
    ins.insert(SPACING_MS + 2_000, "quattro\n");
    ins.insert(SPACING_MS + 3_000, "cinque");
    ins.insert(SPACING_MS + 4_000, " sei");
    assert_eq!(
        log(&w),
        [
            "type uno",
            "type due",
            "type tre",
            "type  quattro\n",
            "type cinque",
            "type  sei"
        ]
    );
}

#[test]
fn no_space_after_auto_send_or_the_fallback() {
    let (mut ins, w) = setup(InsertSettings {
        mode: InsertMode::Type,
        auto_send: true,
        ..Default::default()
    });
    ins.insert(0, "uno");
    ins.insert(1_000, "due");
    ins.settings.auto_send = false;
    w.borrow_mut().target = Some(ADMIN);
    ins.insert(2_000, "tre");
    w.borrow_mut().target = Some(NOTEPAD);
    ins.insert(3_000, "quattro");
    assert_eq!(
        log(&w),
        [
            "type uno",
            "enter",
            "type due",
            "enter",
            "copy tre",
            "type quattro"
        ]
    );
}
