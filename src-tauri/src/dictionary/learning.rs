//! Conservative adaptive-vocabulary learning.
//!
//! The learner intentionally accepts only one small Latin-script replacement per
//! transcript. Whole-sentence rewrites, punctuation changes and broad LLM edits
//! are ignored so polishing cannot pollute the personal dictionary.

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CorrectionCandidate {
    pub preferred: String,
    pub alias: String,
    pub confidence: f32,
}

fn term_tokens(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();

    for ch in text.chars() {
        if ch.is_alphanumeric() || matches!(ch, '_' | '-' | '.') {
            current.push(ch);
        } else if !current.is_empty() {
            tokens.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

fn compact(value: &str) -> String {
    value
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .flat_map(|ch| ch.to_lowercase())
        .collect()
}

fn levenshtein(a: &[char], b: &[char]) -> usize {
    if a.is_empty() {
        return b.len();
    }
    if b.is_empty() {
        return a.len();
    }

    let mut previous: Vec<usize> = (0..=b.len()).collect();
    let mut current = vec![0; b.len() + 1];

    for (i, ca) in a.iter().enumerate() {
        current[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let substitution = previous[j] + usize::from(ca != cb);
            current[j + 1] = (previous[j + 1] + 1)
                .min(current[j] + 1)
                .min(substitution);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[b.len()]
}

fn similarity(a: &str, b: &str) -> f32 {
    let aa: Vec<char> = compact(a).chars().collect();
    let bb: Vec<char> = compact(b).chars().collect();
    let max_len = aa.len().max(bb.len());
    if max_len == 0 {
        return 0.0;
    }
    let distance = levenshtein(&aa, &bb);
    1.0 - distance as f32 / max_len as f32
}

fn has_technical_identity(value: &str) -> bool {
    if value.chars().any(|ch| ch.is_ascii_digit() || matches!(ch, '-' | '_' | '.')) {
        return true;
    }

    let letters: Vec<char> = value.chars().filter(|ch| ch.is_ascii_alphabetic()).collect();
    if letters.len() >= 2 && letters.iter().all(|ch| ch.is_ascii_uppercase()) {
        return true;
    }

    // CamelCase / mixed-case identity such as ChatGPT, GeoAI, DINOv3.
    letters.iter().skip(1).any(|ch| ch.is_ascii_uppercase())
}

/// Detect one localized spelling/casing/spacing correction.
///
/// This is deliberately conservative: it learns Latin-script terms only and
/// accepts at most three changed tokens on either side.
pub fn detect_correction(raw: &str, final_text: &str) -> Option<CorrectionCandidate> {
    let raw_tokens = term_tokens(raw);
    let final_tokens = term_tokens(final_text);
    if raw_tokens.is_empty() || final_tokens.is_empty() {
        return None;
    }

    let mut prefix = 0usize;
    while prefix < raw_tokens.len().min(final_tokens.len())
        && raw_tokens[prefix] == final_tokens[prefix]
    {
        prefix += 1;
    }

    let mut suffix = 0usize;
    while suffix < raw_tokens.len().saturating_sub(prefix)
        && suffix < final_tokens.len().saturating_sub(prefix)
        && raw_tokens[raw_tokens.len() - 1 - suffix]
            == final_tokens[final_tokens.len() - 1 - suffix]
    {
        suffix += 1;
    }

    let raw_end = raw_tokens.len().saturating_sub(suffix);
    let final_end = final_tokens.len().saturating_sub(suffix);
    let raw_changed = &raw_tokens[prefix..raw_end];
    let final_changed = &final_tokens[prefix..final_end];

    if raw_changed.is_empty()
        || final_changed.is_empty()
        || raw_changed.len() > 3
        || final_changed.len() > 3
    {
        return None;
    }

    let alias = raw_changed.join(" ");
    let preferred = final_changed.join(" ");
    if alias == preferred || preferred.len() > 48 || alias.len() > 48 {
        return None;
    }
    if !preferred.chars().any(|ch| ch.is_ascii_alphabetic())
        || !alias.chars().any(|ch| ch.is_ascii_alphabetic())
    {
        return None;
    }

    let token_shape_changed = raw_changed.len() != final_changed.len();
    let technical_identity = has_technical_identity(&preferred) || has_technical_identity(&alias);

    // Personal vocabulary should look like a name/brand/technical token rather
    // than an ordinary grammatical rewrite such as model -> models. Title-case
    // spelling fixes (Hoffer -> Hofer) remain candidates, but simple sentence
    // capitalization (Hello -> hello) is rejected below.
    let looks_personal = technical_identity
        || token_shape_changed
        || preferred.chars().next().is_some_and(|ch| ch.is_ascii_uppercase())
        || alias.chars().next().is_some_and(|ch| ch.is_ascii_uppercase());
    if !looks_personal {
        return None;
    }

    let compact_alias = compact(&alias);
    let compact_preferred = compact(&preferred);
    if compact_alias.len() < 3 || compact_preferred.len() < 3 {
        return None;
    }

    let sim = similarity(&alias, &preferred);
    if sim < 0.72 {
        return None;
    }

    // Case/spacing normalization is trustworthy only when the token itself
    // carries technical identity or when token boundaries changed. Otherwise
    // sentence capitalization would pollute the dictionary.
    let structural_only = compact_alias == compact_preferred;
    if structural_only && !technical_identity && !token_shape_changed {
        return None;
    }

    let confidence = if structural_only {
        0.98
    } else {
        (0.72 + (sim - 0.72) * 0.8).clamp(0.72, 0.96)
    };

    Some(CorrectionCandidate {
        preferred,
        alias,
        confidence,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learns_single_spelling_fix() {
        let c = detect_correction(
            "I bought this at Hoffer yesterday",
            "I bought this at Hofer yesterday",
        )
        .unwrap();
        assert_eq!(c.alias, "Hoffer");
        assert_eq!(c.preferred, "Hofer");
        assert!(c.confidence > 0.8);
    }

    #[test]
    fn learns_spacing_and_case_fix() {
        let c = detect_correction(
            "We tested Dino V3 on Vienna",
            "We tested DINOv3 on Vienna",
        )
        .unwrap();
        assert_eq!(c.alias, "Dino V3");
        assert_eq!(c.preferred, "DINOv3");
        assert!(c.confidence > 0.9);
    }

    #[test]
    fn ignores_broad_rewrite() {
        assert!(detect_correction(
            "This is good for our model",
            "This approach performs substantially better in our evaluation",
        )
        .is_none());
    }

    #[test]
    fn ignores_punctuation_only_change() {
        assert!(detect_correction("Hello world", "Hello, world").is_none());
    }

    #[test]
    fn ignores_common_word_inflection() {
        assert!(detect_correction(
            "The model works well",
            "The models works well",
        )
        .is_none());
    }

    #[test]
    fn ignores_sentence_capitalization_only() {
        assert!(detect_correction(
            "Hello world from Vienna",
            "hello world from Vienna",
        )
        .is_none());
    }

    #[test]
    fn keeps_technical_case_normalization() {
        let c = detect_correction(
            "We use chatGPT every day",
            "We use ChatGPT every day",
        )
        .unwrap();
        assert_eq!(c.preferred, "ChatGPT");
        assert!(c.confidence >= 0.97);
    }
}
