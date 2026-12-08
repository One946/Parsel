//! The safety net for the "Automatica" language (#43).
//!
//! Whisper detects the language itself, out of about a hundred. Now and then
//! it picks one the user never speaks, and the decoder then loops on
//! fragments in that language (en-10 in `parsel-bench`). [`LanguageGuard`]
//! wraps the Motore: when the detected language is not one of the user's
//! [`TranscribeOptions::spoken`] languages, it transcribes again with one of
//! them, chosen by a [`LanguageIdentifier`] if there is one, else the first.
//!
//! It costs nothing when the detection is plausible, which is almost always.
//!
//! It does not catch a wrong language the user does speak: English with an
//! Italian accent detected as Italian comes out translated into Italian
//! (en-06), and neither Whisper's detection nor VoxLingua's tells the two
//! apart. That needs the engine's language probabilities.

use crate::transcriber::{TranscribeError, TranscribeOptions, Transcriber, Transcript};

/// Says which of some languages is spoken in a clip.
pub trait LanguageIdentifier {
    /// The most likely of `allowed` (ISO 639-1 codes) in `pcm`, 16 kHz mono,
    /// or `None` if it cannot tell (clip too short, model missing, error).
    fn identify(&mut self, pcm: &[f32], allowed: &[String]) -> Option<String>;
}

/// The Motore with the safety net. See the module documentation.
pub struct LanguageGuard {
    inner: Box<dyn Transcriber>,
    identifier: Option<Box<dyn LanguageIdentifier>>,
}

impl LanguageGuard {
    pub fn new(
        inner: Box<dyn Transcriber>,
        identifier: Option<Box<dyn LanguageIdentifier>>,
    ) -> Self {
        Self { inner, identifier }
    }
}

impl Transcriber for LanguageGuard {
    fn transcribe(
        &mut self,
        pcm: &[f32],
        options: &TranscribeOptions,
    ) -> Result<Transcript, TranscribeError> {
        let first = self.inner.transcribe(pcm, options)?;
        if options.language.is_some() || options.spoken.is_empty() {
            return Ok(first);
        }
        let Some(detected) = first.language.as_deref() else {
            return Ok(first);
        };
        if options.spoken.iter().any(|l| l == detected) {
            return Ok(first);
        }
        let identified = self
            .identifier
            .as_mut()
            .and_then(|id| id.identify(pcm, &options.spoken))
            .filter(|l| options.spoken.contains(l));
        let language = identified
            .clone()
            .unwrap_or_else(|| options.spoken[0].clone());
        tracing::info!(
            detected,
            %language,
            identified = identified.is_some(),
            "detected language not spoken: transcribing again"
        );
        let retry = TranscribeOptions {
            language: Some(language.clone()),
            ..options.clone()
        };
        let mut second = self.inner.transcribe(pcm, &retry)?;
        second.language = Some(language);
        Ok(second)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    /// Detects `detected` when asked to detect; transcribes as the language
    /// it is given otherwise. Records the language of every call.
    struct FakeWhisper {
        detected: Option<&'static str>,
        calls: Rc<RefCell<Vec<Option<String>>>>,
    }

    impl Transcriber for FakeWhisper {
        fn transcribe(
            &mut self,
            _pcm: &[f32],
            options: &TranscribeOptions,
        ) -> Result<Transcript, TranscribeError> {
            self.calls.borrow_mut().push(options.language.clone());
            let lang = options
                .language
                .clone()
                .or(self.detected.map(str::to_owned));
            Ok(Transcript {
                text: format!("text in {}", lang.as_deref().unwrap_or("?")),
                // Like the engine: only a detected language is reported.
                language: options
                    .language
                    .is_none()
                    .then(|| self.detected.map(str::to_owned))
                    .flatten(),
            })
        }
    }

    struct FakeLangId {
        answer: Option<&'static str>,
        asked: Rc<RefCell<Vec<Vec<String>>>>,
    }

    impl LanguageIdentifier for FakeLangId {
        fn identify(&mut self, _pcm: &[f32], allowed: &[String]) -> Option<String> {
            self.asked.borrow_mut().push(allowed.to_vec());
            self.answer.map(str::to_owned)
        }
    }

    struct Setup {
        guard: LanguageGuard,
        calls: Rc<RefCell<Vec<Option<String>>>>,
        asked: Rc<RefCell<Vec<Vec<String>>>>,
    }

    fn setup(detected: Option<&'static str>, langid: Option<Option<&'static str>>) -> Setup {
        let calls = Rc::default();
        let asked = Rc::default();
        let whisper = FakeWhisper {
            detected,
            calls: Rc::clone(&calls),
        };
        let identifier = langid.map(|answer| {
            Box::new(FakeLangId {
                answer,
                asked: Rc::clone(&asked),
            }) as Box<dyn LanguageIdentifier>
        });
        Setup {
            guard: LanguageGuard::new(Box::new(whisper), identifier),
            calls,
            asked,
        }
    }

    fn auto(spoken: &[&str]) -> TranscribeOptions {
        TranscribeOptions {
            spoken: spoken.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }

    fn run(s: &mut Setup, options: &TranscribeOptions) -> Transcript {
        s.guard.transcribe(&[0.0; 16], options).unwrap()
    }

    #[test]
    fn a_spoken_language_is_kept() {
        let mut s = setup(Some("en"), Some(Some("it")));
        let t = run(&mut s, &auto(&["it", "en"]));
        assert_eq!(t.text, "text in en");
        assert_eq!(t.language.as_deref(), Some("en"));
        assert_eq!(*s.calls.borrow(), vec![None]);
        assert!(s.asked.borrow().is_empty(), "LangId only when needed");
    }

    #[test]
    fn an_unspoken_language_is_retried_with_the_identified_one() {
        let mut s = setup(Some("ar"), Some(Some("en")));
        let t = run(&mut s, &auto(&["it", "en"]));
        assert_eq!(t.text, "text in en");
        assert_eq!(t.language.as_deref(), Some("en"));
        assert_eq!(*s.calls.borrow(), vec![None, Some("en".into())]);
        assert_eq!(*s.asked.borrow(), vec![vec!["it", "en"]]);
    }

    #[test]
    fn without_an_identifier_the_first_spoken_language_is_used() {
        let mut s = setup(Some("la"), None);
        let t = run(&mut s, &auto(&["it", "en"]));
        assert_eq!(t.text, "text in it");
        assert_eq!(t.language.as_deref(), Some("it"));
    }

    #[test]
    fn when_the_identifier_cannot_tell_the_first_spoken_language_is_used() {
        let mut s = setup(Some("la"), Some(None));
        let t = run(&mut s, &auto(&["en", "it"]));
        assert_eq!(t.text, "text in en");
    }

    #[test]
    fn an_answer_outside_the_spoken_languages_is_ignored() {
        let mut s = setup(Some("la"), Some(Some("fr")));
        let t = run(&mut s, &auto(&["it", "en"]));
        assert_eq!(t.text, "text in it");
    }

    #[test]
    fn a_fixed_language_is_never_second_guessed() {
        let mut s = setup(Some("ar"), Some(Some("en")));
        let options = TranscribeOptions {
            language: Some("de".into()),
            ..auto(&["it", "en"])
        };
        let t = run(&mut s, &options);
        assert_eq!(t.text, "text in de");
        assert_eq!(*s.calls.borrow(), vec![Some("de".into())]);
    }

    #[test]
    fn no_spoken_languages_means_no_safety_net() {
        let mut s = setup(Some("ar"), Some(Some("en")));
        let t = run(&mut s, &auto(&[]));
        assert_eq!(t.text, "text in ar");
        assert_eq!(*s.calls.borrow(), vec![None]);
    }

    #[test]
    fn no_detected_language_is_left_alone() {
        let mut s = setup(None, Some(Some("en")));
        run(&mut s, &auto(&["it", "en"]));
        assert_eq!(*s.calls.borrow(), vec![None]);
    }

    #[test]
    fn the_vocabulary_is_kept_on_the_retry() {
        struct Spy(Rc<RefCell<Vec<Option<String>>>>);
        impl Transcriber for Spy {
            fn transcribe(
                &mut self,
                _pcm: &[f32],
                o: &TranscribeOptions,
            ) -> Result<Transcript, TranscribeError> {
                self.0.borrow_mut().push(o.prompt.clone());
                Ok(Transcript {
                    text: String::new(),
                    language: o.language.is_none().then(|| "ar".into()),
                })
            }
        }
        let prompts = Rc::default();
        let mut guard = LanguageGuard::new(Box::new(Spy(Rc::clone(&prompts))), None);
        let options = TranscribeOptions {
            prompt: Some("Tauri, Svelte".into()),
            ..auto(&["it", "en"])
        };
        guard.transcribe(&[0.0; 16], &options).unwrap();
        assert_eq!(*prompts.borrow(), vec![Some("Tauri, Svelte".into()); 2]);
    }
}
