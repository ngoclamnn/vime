//! English auto-restore heuristics.
//!
//! Telex uses ordinary letters as modifiers (`s f r x j`, `w`, double vowels,
//! `dd`). When those letters are typed as part of an English word the engine
//! may produce a Vietnamese-looking string. This module decides, at a word
//! boundary, whether the raw keystrokes should replace the transformed word.

use crate::dictionary::{is_english, is_vietnamese, should_keep};

/// Initials that keep Vietnamese for a word ending in a single `k` (ethnic
/// minority names: Đắk, Lắk, Búk).
const ETHNIC_K_PREFIX: &[&str] = &["dd", "l", "b"];

/// Consonant initials that keep `ê` when the user types a double `e` with no
/// final consonant. These are common Vietnamese words: bê, mê, lê, kê, dê, hê,
/// phê, chê, ghê, quê.
const KEEP_EE_INITIALS: &[&str] = &["b", "m", "l", "k", "d", "h", "ph", "ch", "gh", "qu"];

#[derive(Clone, Copy, Debug)]
pub struct RestoreInput<'a> {
    /// Exact keys typed for the current word (original case).
    pub raw: &'a str,
    /// Current rendered word.
    pub rendered: &'a str,
    /// At least one Telex transformation was applied during this word.
    pub had_transform: bool,
    /// The word only carries a tone mark (no circumflex/horn/breve/stroke).
    pub tone_only: bool,
    /// Validation failed on the consonant frame (initial/final/spelling).
    pub structural_error: bool,
}

/// Decide whether the raw keystrokes should be restored.
pub fn should_restore(input: RestoreInput<'_>) -> bool {
    if !input.had_transform || input.raw.is_empty() || input.rendered.is_empty() {
        return false;
    }

    let raw = input.raw.to_ascii_lowercase();
    let rendered = input.rendered.to_lowercase();

    // Double `f` must never be collapsed (off, offline, coffee...).
    if raw.contains("ff") {
        return true;
    }

    // Explicit spec rules: single-vowel words that are common English keys.
    if raw == "of" || raw == "if" {
        return true;
    }

    // Short Vietnamese words that are also English words should stay Vietnamese
    // (as, is, us, ...), see the upstream keep list.
    if should_keep(&raw) {
        return false;
    }

    // `f` and `j` are not Vietnamese initials, `z` is not either. If the raw
    // word starts with one of them, the user is typing English/foreign text.
    if raw.starts_with('f') {
        return true;
    }

    // `w` at the end of a word is not Vietnamese (raw, law, saw, moscow).
    if raw.ends_with('w') {
        return true;
    }

    // Invalid consonant frame: restore.
    if input.structural_error {
        return true;
    }

    let core = strip_trailing_modifiers(&raw);

    // `-ing` + tone is not Vietnamese (things, kings, sings); Vietnamese uses
    // -inh (tính).
    if input.tone_only && core.ends_with("ing") && is_english(&raw) {
        return true;
    }

    // `p` + `ai` + tone is overwhelmingly English (pair, pairs).
    if input.tone_only && raw.starts_with('p') && raw.contains("ai") && is_english(&raw) {
        return true;
    }

    // `ei` is not a native Vietnamese diphthong (their, weird).
    if input.tone_only && raw.contains("ei") && is_english(&raw) {
        return true;
    }

    // Modifier + `k` ending (risk, disk, task, desk) is English, unless the word
    // is an intentional ethnic-minority name (Đắk, Lắk, Búk).
    if input.tone_only
        && core.ends_with('k')
        && is_english(&raw)
        && !ETHNIC_K_PREFIX.iter().any(|p| raw.starts_with(p))
    {
        return true;
    }

    // Double `e` with no final consonant: restore English unless this is a
    // common Vietnamese `ê` word (bê, mê, lê...).
    if core.ends_with("ee") {
        let initial = consonant_prefix(&core);
        if !KEEP_EE_INITIALS.contains(&initial) && is_english(&raw) {
            return true;
        }
    }

    // Double `o` words are usually English (book, look, soon, cool).
    if raw.contains("oo") && is_english(&raw) && !is_vietnamese(&rendered) {
        return true;
    }

    // General rule: a known English word that produced something which is not a
    // known Vietnamese word should be restored.
    if is_english(&raw) && !is_vietnamese(&rendered) && rendered != raw {
        return true;
    }

    false
}

/// Remove trailing Telex tone/remove keys (`s f r x j z`) from a raw word.
fn strip_trailing_modifiers(raw: &str) -> &str {
    raw.trim_end_matches(['s', 'f', 'r', 'x', 'j', 'z'])
}

fn consonant_prefix(word: &str) -> &str {
    let idx = word
        .char_indices()
        .find(|(_, c)| matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y'))
        .map(|(i, _)| i)
        .unwrap_or(word.len());
    &word[..idx]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn restore(raw: &str, rendered: &str, tone_only: bool, structural: bool) -> bool {
        should_restore(RestoreInput {
            raw,
            rendered,
            had_transform: true,
            tone_only,
            structural_error: structural,
        })
    }

    #[test]
    fn english_patterns() {
        assert!(restore("text", "tẽt", true, false));
        assert!(restore("expect", "ẽpect", true, true));
        assert!(restore("their", "thẻi", true, false));
        assert!(restore("pair", "pải", true, false));
        assert!(restore("raw", "ră", false, false));
        assert!(restore("risk", "rík", true, false));
        assert!(restore("looks", "lốk", false, false));
        assert!(restore("things", "thíng", true, false));
        assert!(restore("see", "sê", false, false));
        assert!(restore("keep", "kêp", false, false));
        assert!(restore("tree", "trê", false, false));
        assert!(restore("water", "ưater", true, true));
        assert!(restore("user", "uẻ", true, false));
        assert!(restore("off", "off", false, true));
        assert!(restore("offline", "offline", false, false));
    }

    #[test]
    fn vietnamese_words_are_kept() {
        assert!(!restore("bans", "bán", true, false));
        assert!(!restore("as", "á", true, false));
        assert!(!restore("this", "thí", true, false));
        assert!(!restore("bee", "bê", false, false));
        assert!(!restore("ddawks", "đắk", true, false));
        assert!(!restore("lawks", "lắk", true, false));
        assert!(!restore("buks", "búk", true, false));
    }
}
