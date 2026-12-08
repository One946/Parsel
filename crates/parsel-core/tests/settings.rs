//! `settings.toml` (#15, #26), as #18 asks: defaults, invalid values, the
//! `.bak` of an unreadable file, atomic writes.

use std::path::PathBuf;

use parsel_core::dictation::Mode;
use parsel_core::insertion::{InsertMode, PasteKeys};
use parsel_core::settings::{
    self, BACKUP_NAME, DEFAULT_HOTKEY, FILE_NAME, Lang, Settings, UiLanguage, UnloadAfter,
};

fn dir() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    (dir, path)
}

// --- Defaults --------------------------------------------------------------

#[test]
fn defaults_are_those_of_15() {
    let s = Settings::default();
    assert_eq!(s.dictation.hotkey, DEFAULT_HOTKEY);
    assert_eq!(s.dictation.mode, Mode::Hybrid);
    assert_eq!(s.dictation.language, "auto");
    assert_eq!(s.dictation.vocabulary, "");
    assert_eq!(s.dictation.spoken_languages, ["it", "en"]);
    assert_eq!(s.dictation.microphone, "system-default");
    assert!(s.dictation.sound);
    assert_eq!(s.insertion.mode, InsertMode::Paste);
    #[cfg(not(target_os = "macos"))]
    assert_eq!(s.insertion.paste_shortcut, PasteKeys::CtrlV);
    #[cfg(target_os = "macos")]
    assert_eq!(s.insertion.paste_shortcut, PasteKeys::CmdV);
    assert!(!s.insertion.auto_enter);
    assert_eq!(s.model.active, "whisper-large-v3-turbo-q8_0");
    assert_eq!(s.model.unload_after, UnloadAfter::FiveMinutes);
    assert!(s.general.autostart);
    assert_eq!(s.general.ui_language, UiLanguage::System);
    assert!(!s.general.onboarding_done);
}

#[test]
fn a_missing_file_gives_the_defaults() {
    let (_dir, path) = dir();
    let loaded = settings::load(&path);
    assert_eq!(loaded.settings, Settings::default());
    assert!(!loaded.existed);
    assert!(loaded.backup.is_none());
    assert!(loaded.warnings.is_empty());
}

#[test]
fn missing_keys_take_their_defaults_silently() {
    let (s, warnings) = settings::parse("schema = 1\n[dictation]\nmode = \"toggle\"\n").unwrap();
    assert_eq!(s.dictation.mode, Mode::Toggle);
    assert_eq!(s.dictation.hotkey, DEFAULT_HOTKEY);
    assert_eq!(s.insertion, Default::default());
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn an_empty_file_is_all_defaults() {
    let (s, warnings) = settings::parse("").unwrap();
    assert_eq!(s, Settings::default());
    assert!(warnings.is_empty());
}

// --- Round trip ------------------------------------------------------------

fn custom() -> Settings {
    let mut s = Settings::default();
    s.dictation.hotkey = "Control+Shift+KeyD".into();
    s.dictation.mode = Mode::PushToTalk;
    s.dictation.language = "it".into();
    s.dictation.spoken_languages = vec!["en".into(), "de".into()];
    s.dictation.vocabulary = "Tauri, Svelte, \"cargo\"\nKubernetes".into();
    s.dictation.microphone = "Microfono (USB Audio)".into();
    s.dictation.sound = false;
    s.insertion.mode = InsertMode::ClipboardOnly;
    s.insertion.paste_shortcut = PasteKeys::ShiftInsert;
    s.insertion.auto_enter = true;
    s.model.active = "whisper-base-q5_k_m".into();
    s.model.unload_after = UnloadAfter::Never;
    s.general.autostart = false;
    s.general.ui_language = UiLanguage::En;
    s.general.onboarding_done = true;
    s
}

#[test]
fn save_then_load_round_trips() {
    let (_dir, path) = dir();
    let s = custom();
    settings::save(&path, &s).unwrap();
    let loaded = settings::load(&path);
    assert!(loaded.existed);
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    assert_eq!(loaded.settings, s);
}

#[test]
fn the_file_has_every_key_with_the_names_of_15() {
    let text = settings::to_toml(&Settings::default());
    assert!(text.starts_with("# "), "a comment on top:\n{text}");
    for line in [
        "schema = 1",
        "[dictation]",
        &format!("hotkey = \"{DEFAULT_HOTKEY}\""),
        "mode = \"hybrid\"",
        "language = \"auto\"",
        "spoken_languages = [\"it\", \"en\"]",
        "vocabulary = \"\"",
        "microphone = \"system-default\"",
        "sound = true",
        "[insertion]",
        "mode = \"paste\"",
        "auto_enter = false",
        "[model]",
        "active = \"whisper-large-v3-turbo-q8_0\"",
        "unload_after = \"5m\"",
        "[general]",
        "autostart = true",
        "ui_language = \"system\"",
        "onboarding_done = false",
    ] {
        assert!(text.lines().any(|l| l == line), "no `{line}` in:\n{text}");
    }
    #[cfg(not(target_os = "macos"))]
    assert!(text.lines().any(|l| l == "paste_shortcut = \"ctrl+v\""));
    #[cfg(target_os = "macos")]
    assert!(text.lines().any(|l| l == "paste_shortcut = \"cmd+v\""));
}

#[test]
fn enum_values_are_spelled_as_in_15() {
    let (s, warnings) = settings::parse(
        "[dictation]\nmode = \"push-to-talk\"\n\
         [insertion]\nmode = \"clipboard-only\"\npaste_shortcut = \"ctrl+shift+v\"\n\
         [model]\nunload_after = \"1h\"\n[general]\nui_language = \"it\"\n",
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(s.dictation.mode, Mode::PushToTalk);
    assert_eq!(s.insertion.mode, InsertMode::ClipboardOnly);
    assert_eq!(s.insertion.paste_shortcut, PasteKeys::CtrlShiftV);
    assert_eq!(s.model.unload_after, UnloadAfter::OneHour);
    assert_eq!(s.general.ui_language, UiLanguage::It);

    // Both spellings of the primary paste read on any OS.
    for (keys, expected) in [("ctrl+v", PasteKeys::CtrlV), ("cmd+v", PasteKeys::CmdV)] {
        let (s, w) = settings::parse(&format!("[insertion]\npaste_shortcut = \"{keys}\"")).unwrap();
        assert_eq!(s.insertion.paste_shortcut, expected);
        assert!(w.is_empty());
    }
}

// --- Invalid values --------------------------------------------------------

#[test]
fn unknown_keys_and_sections_are_ignored() {
    let (s, warnings) = settings::parse(
        "schema = 1\nfuture = 3\n[dictation]\nmode = \"toggle\"\nloudness = 11\n\
         [telemetry]\nenabled = true\n",
    )
    .unwrap();
    assert_eq!(s.dictation.mode, Mode::Toggle);
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn invalid_values_take_their_default_with_a_warning() {
    let (s, warnings) = settings::parse(
        "[dictation]\n\
         hotkey = \"\"\n\
         mode = \"sometimes\"\n\
         language = \"klingon\"\n\
         spoken_languages = [\"it\", \"klingon\"]\n\
         vocabulary = 42\n\
         microphone = \"  \"\n\
         sound = \"yes\"\n\
         [insertion]\n\
         mode = \"shout\"\n\
         paste_shortcut = \"ctrl+p\"\n\
         auto_enter = 1\n\
         [model]\n\
         active = \"\"\n\
         unload_after = \"2m\"\n\
         [general]\n\
         autostart = \"no\"\n\
         ui_language = \"fr\"\n\
         onboarding_done = []\n",
    )
    .unwrap();
    assert_eq!(s, Settings::default());
    assert_eq!(warnings.len(), 15, "one per key: {warnings:#?}");
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("dictation.mode") && w.contains("hybrid")),
        "{warnings:#?}"
    );
}

#[test]
fn an_invalid_value_does_not_touch_its_neighbours() {
    let (s, warnings) =
        settings::parse("[dictation]\nmode = \"toggle\"\nlanguage = \"xx\"\nsound = false\n")
            .unwrap();
    assert_eq!(s.dictation.mode, Mode::Toggle);
    assert_eq!(s.dictation.language, "auto");
    assert!(!s.dictation.sound);
    assert_eq!(warnings.len(), 1);
}

#[test]
fn a_model_outside_the_catalog_is_the_default() {
    let (s, warnings) = settings::parse(
        "[model]
active = \"whisper-large-v3-turbo-f16\"
",
    )
    .unwrap();
    assert_eq!(s.model.active, settings::DEFAULT_MODEL);
    assert_eq!(warnings.len(), 1, "{warnings:#?}");

    let (s, warnings) = settings::parse(
        "[model]
active = \"whisper-small-q5_k_m\"
",
    )
    .unwrap();
    assert_eq!(s.model.active, "whisper-small-q5_k_m");
    assert!(warnings.is_empty());
}

#[test]
fn esc_cannot_be_the_hotkey() {
    let (s, warnings) = settings::parse("[dictation]\nhotkey = \"Escape\"\n").unwrap();
    assert_eq!(s.dictation.hotkey, DEFAULT_HOTKEY);
    assert_eq!(warnings.len(), 1);
}

#[test]
fn a_section_that_is_not_a_table_is_all_defaults() {
    let (s, warnings) = settings::parse("dictation = \"loud\"\n").unwrap();
    assert_eq!(s.dictation, Default::default());
    assert_eq!(warnings.len(), 1, "{warnings:?}");
}

#[test]
fn any_whisper_language_is_valid() {
    for lang in ["it", "en", "de", "yue", "haw"] {
        let (s, w) = settings::parse(&format!("[dictation]\nlanguage = \"{lang}\"")).unwrap();
        assert_eq!(s.dictation.language, lang);
        assert!(w.is_empty());
    }
}

#[test]
fn another_schema_is_read_with_a_warning() {
    let (s, warnings) = settings::parse("schema = 2\n[dictation]\nsound = false\n").unwrap();
    assert!(!s.dictation.sound);
    assert_eq!(warnings.len(), 1);
}

// --- Unreadable file -------------------------------------------------------

#[test]
fn a_file_that_is_not_toml_becomes_bak() {
    let (dir, path) = dir();
    std::fs::write(&path, "[dictation\nmode = ").unwrap();

    let loaded = settings::load(&path);
    assert_eq!(loaded.settings, Settings::default());
    let backup = loaded.backup.expect("moved aside");
    assert_eq!(backup, dir.path().join(BACKUP_NAME));
    assert_eq!(
        std::fs::read_to_string(&backup).unwrap(),
        "[dictation\nmode = "
    );
    assert!(!path.exists(), "the broken file is gone");
}

#[test]
fn a_file_that_is_not_utf8_becomes_bak() {
    let (_dir, path) = dir();
    std::fs::write(&path, [0xff, 0xfe, 0x00, 0x5b]).unwrap();
    let loaded = settings::load(&path);
    assert_eq!(loaded.settings, Settings::default());
    assert!(loaded.backup.is_some());
}

#[test]
fn a_new_bak_replaces_the_old_one() {
    let (dir, path) = dir();
    std::fs::write(dir.path().join(BACKUP_NAME), "old").unwrap();
    std::fs::write(&path, "= broken").unwrap();
    let loaded = settings::load(&path);
    assert_eq!(
        std::fs::read_to_string(loaded.backup.unwrap()).unwrap(),
        "= broken"
    );
}

#[test]
fn a_file_with_invalid_values_is_not_moved_aside() {
    let (_dir, path) = dir();
    std::fs::write(&path, "[dictation]\nmode = \"sometimes\"\n").unwrap();
    let loaded = settings::load(&path);
    assert!(loaded.backup.is_none());
    assert_eq!(loaded.warnings.len(), 1);
    assert!(path.exists());
}

// --- Atomic writes ---------------------------------------------------------

#[test]
fn save_replaces_the_file_and_leaves_no_temporary() {
    let (dir, path) = dir();
    settings::save(&path, &Settings::default()).unwrap();
    settings::save(&path, &custom()).unwrap();
    assert_eq!(settings::load(&path).settings, custom());
    let names: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, vec![FILE_NAME]);
}

#[test]
fn a_stale_temporary_does_not_get_in_the_way() {
    let (_dir, path) = dir();
    std::fs::write(settings::temp_path(&path), "half a fi").unwrap();
    settings::save(&path, &custom()).unwrap();
    assert_eq!(settings::load(&path).settings, custom());
    assert!(!settings::temp_path(&path).exists());
}

#[test]
fn a_failed_save_keeps_the_old_file() {
    let (dir, path) = dir();
    settings::save(&path, &Settings::default()).unwrap();
    // The temporary's name is taken by a folder: writing it fails.
    std::fs::create_dir(settings::temp_path(&path)).unwrap();
    assert!(settings::save(&path, &custom()).is_err());
    assert_eq!(settings::load(&path).settings, Settings::default());
    assert!(dir.path().join(FILE_NAME).is_file());
}

#[test]
fn save_creates_the_config_folder() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dev.parsel.app").join(FILE_NAME);
    settings::save(&path, &Settings::default()).unwrap();
    assert!(path.is_file());
}

// --- Reset and runtime -----------------------------------------------------

#[test]
fn reset_keeps_the_model_and_the_onboarding() {
    let s = custom();
    let reset = s.reset();
    assert_eq!(reset.model.active, "whisper-base-q5_k_m");
    assert!(reset.general.onboarding_done);
    let mut expected = Settings::default();
    expected.model.active = s.model.active.clone();
    expected.general.onboarding_done = true;
    assert_eq!(reset, expected);
}

#[test]
fn runtime_config_maps_the_settings() {
    let c = Settings::default().runtime_config();
    assert_eq!(c.transcribe.language, None);
    assert_eq!(c.transcribe.spoken, ["it", "en"]);
    assert_eq!(c.transcribe.prompt, None);
    assert_eq!(c.microphone, None);

    let mut s = custom();
    s.dictation.vocabulary = "  Tauri, Svelte \n".into();
    let c = s.runtime_config();
    assert_eq!(c.dictation.mode, Mode::PushToTalk);
    assert!(!c.dictation.sound);
    assert_eq!(c.transcribe.language.as_deref(), Some("it"));
    assert_eq!(c.transcribe.spoken, ["en", "de"]);
    assert_eq!(c.transcribe.prompt.as_deref(), Some("Tauri, Svelte"));
    assert_eq!(c.insert.mode, InsertMode::ClipboardOnly);
    assert_eq!(c.insert.paste_keys, PasteKeys::ShiftInsert);
    assert!(c.insert.auto_send);
    assert_eq!(c.microphone.as_deref(), Some("Microfono (USB Audio)"));

    s.dictation.vocabulary = "   ".into();
    assert_eq!(s.runtime_config().transcribe.prompt, None);
}

#[test]
fn ui_language_follows_the_os_if_italian_or_english() {
    assert_eq!(UiLanguage::System.resolve(Some("it-IT")), Lang::It);
    assert_eq!(UiLanguage::System.resolve(Some("it_CH")), Lang::It);
    assert_eq!(UiLanguage::System.resolve(Some("en-GB")), Lang::En);
    assert_eq!(UiLanguage::System.resolve(Some("de-DE")), Lang::En);
    assert_eq!(UiLanguage::System.resolve(None), Lang::En);
    assert_eq!(UiLanguage::It.resolve(Some("en-US")), Lang::It);
    assert_eq!(UiLanguage::En.resolve(Some("it-IT")), Lang::En);
}

#[test]
fn spoken_languages_are_whisper_languages_without_repeats() {
    let (s, w) = settings::parse("[dictation]\nspoken_languages = [\"de\", \"yue\"]").unwrap();
    assert_eq!(s.dictation.spoken_languages, ["de", "yue"]);
    assert!(w.is_empty());

    for bad in ["[]", "[\"it\", \"it\"]", "\"it\"", "[\"it\", 3]"] {
        let (s, w) = settings::parse(&format!("[dictation]\nspoken_languages = {bad}")).unwrap();
        assert_eq!(s.dictation.spoken_languages, ["it", "en"], "{bad}");
        assert_eq!(w.len(), 1, "{bad}: {w:?}");
    }
}
