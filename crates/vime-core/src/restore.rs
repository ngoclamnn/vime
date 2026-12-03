//! English auto-restore heuristics.
//!
//! Telex uses ordinary letters as modifiers (`s f r x j`, `w`, double vowels,
//! `dd`). When those letters are typed as part of an English word the engine
//! may produce a Vietnamese-looking string. This module decides, at a word
//! boundary, whether the raw keystrokes should replace the transformed word.
//!
//! The main lever is validation, not the dictionaries. Every transformation is
//! gated on the buffer being a valid syllable, so a rendering that is *not* a
//! valid syllable can only come from English letters being read as modifiers
//! (`extras` -> `ẽtras`) or from a deliberate `đ` abbreviation (`ddc` -> `đc`).
//! A valid rendering is trusted unless a dictionary heuristic recognises the
//! raw keys as English.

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
    /// A vowel was typed after the tone key was applied (`there` -> thể).
    pub tone_mid_word: bool,
    /// The user explicitly undid a transformation by double-tapping a key or
    /// pressing `z`, so the rendered word is intentional.
    pub explicit_revert: bool,
    /// When true, an explicit revert still wins over the rules below. When
    /// false, the raw keys are restored whenever they form an English word
    /// (`hiss` stays `hiss` instead of the corrected `his`).
    pub restore_priority: bool,
    /// The rendered word is a complete, valid Vietnamese syllable, as decided by
    /// the same [`crate::validation::validate`] gate that allows transformations.
    pub valid_word: bool,
    /// The rendering carries the `đ` stroke and no vowel at all: a deliberate
    /// Vietnamese abbreviation such as `đc`, `đt` or `đg`.
    pub stroke_abbrev: bool,
}

/// Decide whether the raw keystrokes should be restored.
pub fn should_restore(input: RestoreInput<'_>) -> bool {
    if !input.had_transform || input.raw.is_empty() || input.rendered.is_empty() {
        return false;
    }

    let raw = input.raw.to_ascii_lowercase();
    let rendered = input.rendered.to_lowercase();

    // The user explicitly undid a transformation (double-tapping a key or
    // pressing `z`). With the default undo priority the correction wins when
    // it produces another English word (`hiss` -> his, `ass` -> as). With
    // restore priority the raw keys win whenever they form an English word
    // (`hiss` stays `hiss`), while corrections on Vietnamese words (`bán` +
    // `s` -> `bans`) are kept as typed.
    if input.explicit_revert {
        if input.restore_priority && is_english(&raw) && !is_vietnamese(&rendered) {
            return true;
        }
        return !is_english(&rendered);
    }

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

    // A `đ` stroke with no vowel is a deliberate Vietnamese abbreviation
    // (`ddc` -> `đc`, `ddt` -> `đt`, `ddg` -> `đg`). No English word produces
    // this shape: a `dd` inside one (`add`, `middle`) never validates into a
    // stroke, so the rendered form is intentional and must survive the
    // boundary.
    if input.stroke_abbrev {
        return false;
    }

    // Validation first: every transformation is gated on the buffer being a
    // valid syllable, so a rendering that is not one can only be English
    // letters read as Telex modifiers (`extras` -> `ẽtras`,
    // `water` -> `ưater`). `f` and `j` are covered here too: they are not
    // Vietnamese initials, so a word starting with them is never valid.
    if !input.valid_word {
        return true;
    }

    // The rendering is a valid syllable from here on. The rules below only
    // disambiguate spellings that are also common English words.
    let core = strip_trailing_modifiers(&raw);

    // A tone key followed by a vowel is almost certainly an English letter.
    // Telex puts the tone key after the vowel cluster, and only final
    // consonants may follow it (`vieejt` -> việt, `hoanf` -> hoàn, `masi` ->
    // mái). Dictionary-gated so alternative Vietnamese orderings survive.
    if input.tone_mid_word && is_english(&raw) {
        return true;
    }

    // `p` + `ai` + tone is overwhelmingly English (pair, pairs).
    if input.tone_only && raw.starts_with('p') && raw.contains("ai") && is_english(&raw) {
        return true;
    }

    // `ei` is not a native Vietnamese diphthong (their, weird). It survives
    // validation as a plain Telex intermediate, hence the explicit rule.
    if input.tone_only && raw.contains("ei") && is_english(&raw) {
        return true;
    }

    // `w` at the end of a word is usually an English letter (raw, law, saw),
    // but in Telex it is also the modifier for ư/ơ/ă, and it can be the last key
    // of a Vietnamese word (`chuaw` -> chưa, `chuw` -> chư). Only restore when
    // the rendered word is not Vietnamese.
    if raw.ends_with('w') && !is_vietnamese(&rendered) {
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

    fn restore(raw: &str, rendered: &str, tone_only: bool, valid_word: bool) -> bool {
        restore_full(raw, rendered, tone_only, valid_word, false, false, false)
    }

    fn restore_mid(raw: &str, rendered: &str, tone_only: bool, valid_word: bool) -> bool {
        restore_full(raw, rendered, tone_only, valid_word, true, false, false)
    }

    fn restore_after_revert(raw: &str, rendered: &str, tone_only: bool, valid_word: bool) -> bool {
        restore_full(raw, rendered, tone_only, valid_word, false, true, false)
    }

    fn restore_after_revert_priority(
        raw: &str,
        rendered: &str,
        tone_only: bool,
        valid_word: bool,
    ) -> bool {
        restore_full(raw, rendered, tone_only, valid_word, false, true, true)
    }

    fn restore_full(
        raw: &str,
        rendered: &str,
        tone_only: bool,
        valid_word: bool,
        tone_mid_word: bool,
        explicit_revert: bool,
        restore_priority: bool,
    ) -> bool {
        should_restore(RestoreInput {
            raw,
            rendered,
            had_transform: true,
            tone_only,
            tone_mid_word,
            explicit_revert,
            restore_priority,
            valid_word,
            stroke_abbrev: false,
        })
    }

    #[test]
    fn english_patterns() {
        assert!(restore("text", "tẽt", true, false));
        assert!(restore("expect", "ẽpect", true, false));
        assert!(restore("their", "thẻi", true, true));
        assert!(restore("pair", "pải", true, true));
        assert!(restore("raw", "ră", false, true));
        assert!(restore("risk", "rík", true, true));
        assert!(restore("looks", "lốk", false, true));
        assert!(restore("things", "thíng", true, false));
        assert!(restore("see", "sê", false, true));
        assert!(restore("keep", "kêp", false, true));
        assert!(restore("tree", "trê", false, true));
        assert!(restore("water", "ưater", true, false));
        assert!(restore("user", "uẻ", true, true));
        assert!(restore("off", "off", false, false));
        assert!(restore("offline", "offline", false, false));
    }

    #[test]
    fn invalid_renderings_are_always_restored() {
        // No dictionary entry is needed: the rendering is not a Vietnamese
        // syllable, so the modifiers must have been English letters.
        assert!(restore("extras", "ẽtras", false, false));
    }

    #[test]
    fn stroke_abbreviations_are_kept() {
        // A vowel-less `đ` stroke is a deliberate shorthand (`đc`, `đt`), not
        // an English word, even though it is not a valid syllable.
        assert!(!should_restore(RestoreInput {
            raw: "ddc",
            rendered: "đc",
            had_transform: true,
            tone_only: false,
            tone_mid_word: false,
            explicit_revert: false,
            restore_priority: false,
            valid_word: false,
            stroke_abbrev: true,
        }));

        // Without the stroke the invalid rendering is still restored.
        assert!(restore("extras", "ẽtras", false, false));
    }

    #[test]
    fn mid_word_tone_keys_are_english() {
        // `there`: the `r` key is followed by another vowel, so it was an
        // English letter rather than a tone mark.
        assert!(restore_mid("there", "thể", true, true));
        assert!(restore_mid("here", "hể", true, true));

        // The `r` of `theer` is the final key: a real tone mark.
        assert!(!restore("theer", "thể", true, true));

        // A Vietnamese alternative ordering is not an English word.
        assert!(!restore_mid("masi", "mái", true, true));
    }

    #[test]
    fn explicit_revert_wins_when_it_forms_a_word() {
        // `hiss`/`ass`: the second `s` cancels the tone mark on purpose and
        // the result is itself an English word.
        assert!(!restore_after_revert("hiss", "his", false, false));
        assert!(!restore_after_revert("ass", "as", true, true));

        // The corrected form is not a word: keep the original English word
        // rather than leaving `mis`/`les` on screen.
        assert!(restore_after_revert("miss", "mis", false, false));
        assert!(restore_after_revert("less", "les", false, false));

        // `z` is the Telex remove key, but English words contain it too.
        assert!(restore_after_revert("serializer", "seialier", false, false));

        // Without the explicit revert the dictionary rule restores the raw key.
        assert!(restore("hiss", "his", false, false));
    }

    #[test]
    fn restore_priority_lets_the_raw_keys_win() {
        // With restore priority, raw keys that form an English word beat the
        // double-tap correction.
        assert!(restore_after_revert_priority("hiss", "his", false, false));
        assert!(restore_after_revert_priority("ass", "as", true, true));
        assert!(restore_after_revert_priority("miss", "mis", false, false));
        assert!(restore_after_revert_priority("less", "les", false, false));
        assert!(restore_after_revert_priority("serializer", "seialier", false, false));

        // Corrections on Vietnamese words are untouched (`bán` + `s` -> the
        // raw keys `banss` are not English, and the corrected `bans` is kept).
        assert!(!restore_after_revert_priority("banss", "bans", false, false));
    }

    #[test]
    fn untouched_words_are_never_rewritten() {
        // A word the engine never transformed already shows the raw keys.
        assert!(!should_restore(RestoreInput {
            raw: "fax",
            rendered: "fax",
            had_transform: false,
            tone_only: false,
            tone_mid_word: false,
            explicit_revert: false,
            restore_priority: false,
            valid_word: false,
            stroke_abbrev: false,
        }));
    }

    #[test]
    fn vietnamese_words_are_kept() {
        assert!(!restore("bans", "bán", true, true));
        assert!(!restore("as", "á", true, true));
        assert!(!restore("this", "thí", true, true));
        assert!(!restore("bee", "bê", false, true));
        assert!(!restore("ddawks", "đắk", true, true));
        assert!(!restore("lawks", "lắk", true, true));
        assert!(!restore("buks", "búk", true, true));
    }

    #[test]
    fn trailing_w_modifier_is_kept() {
        // `w` was the Telex modifier for ư and the word is Vietnamese.
        assert!(!restore("chuaw", "chưa", false, true));
        assert!(!restore("chuw", "chư", false, true));
        assert!(!restore("muaw", "mưa", false, true));
        assert!(!restore("thuaw", "thưa", false, true));
        assert!(!restore("xuaw", "xưa", false, true));

        // English words that really end in `w` are still restored.
        assert!(restore("raw", "ră", false, true));
        assert!(restore("law", "lă", false, true));
        assert!(restore("saw", "să", false, true));
    }
}
