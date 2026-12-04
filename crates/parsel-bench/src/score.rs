//! Quality of a transcript against its reference (#18): word error rate and
//! hit-rate of the technical terms, both after the same normalization.

/// The words of `text`, normalized: lower case, every character that is not a
/// letter or a digit turned into a space (punctuation, apostrophes, `_`, `.`),
/// spaces collapsed. "Dell'API" and "dell API" give the same words, and so do
/// `DATABASE_URL` and "database URL".
pub fn words(text: &str) -> Vec<String> {
    text.chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .to_lowercase()
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

/// Word-level edits between a reference and a hypothesis.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Errors {
    /// Substitutions + deletions + insertions.
    pub edits: usize,
    /// Words of the reference.
    pub words: usize,
}

impl Errors {
    /// The word error rate, in percent. A set of clips adds its edits and its
    /// words before dividing, so long clips weigh more.
    pub fn wer(self) -> Option<f64> {
        (self.words > 0).then(|| 100.0 * self.edits as f64 / self.words as f64)
    }
}

impl std::ops::Add for Errors {
    type Output = Errors;
    fn add(self, o: Errors) -> Errors {
        Errors {
            edits: self.edits + o.edits,
            words: self.words + o.words,
        }
    }
}

/// The edit distance between the normalized words of `reference` and
/// `hypothesis`.
pub fn errors(reference: &str, hypothesis: &str) -> Errors {
    let r = words(reference);
    let h = words(hypothesis);
    // Levenshtein over words, one row at a time.
    let mut prev: Vec<usize> = (0..=h.len()).collect();
    for (i, rw) in r.iter().enumerate() {
        let mut row = Vec::with_capacity(h.len() + 1);
        row.push(i + 1);
        for (j, hw) in h.iter().enumerate() {
            let substitute = prev[j] + usize::from(rw != hw);
            let delete = prev[j + 1] + 1;
            let insert = row[j] + 1;
            row.push(substitute.min(delete).min(insert));
        }
        prev = row;
    }
    Errors {
        edits: prev[h.len()],
        words: r.len(),
    }
}

/// How many of `terms` the hypothesis contains exactly: a term's normalized
/// words must appear in a row. "useEffect" written as "use effect" is a miss;
/// "Pull Request" for "pull request" is a hit.
pub fn hits(terms: &[String], hypothesis: &str) -> usize {
    let h = words(hypothesis);
    terms
        .iter()
        .filter(|term| {
            let t = words(term);
            !t.is_empty() && h.windows(t.len()).any(|w| w == t.as_slice())
        })
        .count()
}

/// The `p`-th percentile of `values` (nearest rank), e.g. `p = 95.0`.
pub fn percentile(values: &[f64], p: f64) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = (p / 100.0 * sorted.len() as f64).ceil() as usize;
    Some(sorted[rank.clamp(1, sorted.len()) - 1])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terms(t: &[&str]) -> Vec<String> {
        t.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn normalizes_case_punctuation_and_spaces() {
        assert_eq!(
            words("  Ciao, Marco!  Dell'API   è pronta. "),
            ["ciao", "marco", "dell", "api", "è", "pronta"]
        );
        assert_eq!(words("DATABASE_URL"), words("database URL"));
        assert_eq!(words("Cargo.lock"), ["cargo", "lock"]);
        assert!(words(" ... ").is_empty());
    }

    #[test]
    fn identical_after_normalization_is_no_error() {
        let e = errors("Apri la pull request.", "apri la Pull Request");
        assert_eq!(e, Errors { edits: 0, words: 4 });
        assert_eq!(e.wer(), Some(0.0));
    }

    #[test]
    fn counts_substitutions_deletions_insertions() {
        // one substitution
        assert_eq!(errors("a b c d", "a x c d").edits, 1);
        // one deletion
        assert_eq!(errors("a b c d", "a c d").edits, 1);
        // one insertion
        assert_eq!(errors("a b c d", "a b c d e").edits, 1);
        // nothing transcribed: every word deleted
        assert_eq!(errors("a b c d", ""), Errors { edits: 4, words: 4 });
        assert_eq!(errors("a b c d", "").wer(), Some(100.0));
    }

    #[test]
    fn wer_of_a_set_weighs_by_words() {
        let total = errors("a b c d", "a b c d") + errors("a b", "x y");
        assert_eq!(total, Errors { edits: 2, words: 6 });
        assert_eq!(Errors::default().wer(), None);
    }

    #[test]
    fn terms_must_appear_whole_and_in_order() {
        let t = terms(&["useEffect", "pull request", "Cargo.lock", "CI"]);
        assert_eq!(
            hits(&t, "Aggiungi uno useEffect e apri la Pull Request."),
            2
        );
        assert_eq!(hits(&t, "use effect, request pull"), 0);
        assert_eq!(hits(&t, "i conflitti nel cargo lock"), 1);
        // a word inside another word is not a hit
        assert_eq!(hits(&t, "una città"), 0);
    }

    #[test]
    fn percentile_by_nearest_rank() {
        let v: Vec<f64> = (1..=20).map(f64::from).collect();
        assert_eq!(percentile(&v, 50.0), Some(10.0));
        assert_eq!(percentile(&v, 95.0), Some(19.0));
        assert_eq!(percentile(&[3.0, 1.0, 2.0], 95.0), Some(3.0));
        assert_eq!(percentile(&[], 50.0), None);
    }
}
