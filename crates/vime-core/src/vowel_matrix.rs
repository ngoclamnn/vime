//! Valid Vietnamese vowel combinations and tone placement.
//!
//! This module implements the consolidated IME matrix from the Vietnamese
//! language-system reference (43 diphthongs/triphthongs), including the
//! context-sensitive `ua` rules and old/new tone placement.

use crate::buffer::{Diacritic, Tone, Unit};

/// All valid *rendered* vowel clusters (no tone mark).
pub const RENDERED_CLUSTERS: &[&str] = &[
    // singles
    "a", "ă", "â", "e", "ê", "i", "o", "ô", "ơ", "u", "ư", "y", // diphthongs
    "ai", "ao", "au", "ay", "âu", "ây", "eo", "êu", "ia", "iê", "iu", "oa", "oă", "oe", "oi", "ôi",
    "ơi", "ua", "uâ", "uê", "ui", "uô", "uy", "ưa", "ưi", "ươ", "ưu", "uơ", "yê",
    // triphthongs
    "iêu", "yêu", "oai", "oay", "oeo", "uây", "uôi", "uya", "ươi", "ươu", "uyê", "uyu", "uêu",
    "oao",
];

/// Plain base-key clusters accepted while the user is still typing (before the
/// diacritic key has been pressed).
pub const PLAIN_CLUSTERS: &[&str] = &[
    // singles
    "a", "e", "i", "o", "u", "y", // Telex intermediate doubling states
    "aa", "ee", "oo", "ei",
    // plain diphthongs (including the intermediate form of diacritic patterns)
    "ai", "ao", "au", "ay", "eo", "eu", "ia", "ie", "iu", "oa", "oe", "oi", "ua", "ue", "ui", "uo",
    "uy", "uu", "ye", // plain triphthongs
    "ieu", "yeu", "oai", "oay", "oeo", "uay", "uoi", "uya", "uou", "uye", "uyu", "ueu", "oao",
];

/// Concatenate the rendered (toneless) characters of a vowel run.
pub fn rendered(units: &[Unit]) -> String {
    units.iter().map(Unit::glyph).collect()
}

/// Concatenate the plain base keys of a vowel run.
pub fn plain(units: &[Unit]) -> String {
    units.iter().map(Unit::key).collect()
}

/// Check whether a vowel run is a valid Vietnamese vowel cluster *without*
/// considering the tone.
pub fn is_valid_cluster(units: &[Unit]) -> bool {
    if units.is_empty() || units.len() > 3 {
        return false;
    }
    if units.iter().any(|u| u.diacritic != Diacritic::None) {
        RENDERED_CLUSTERS.contains(&rendered(units).to_lowercase().as_str())
    } else {
        PLAIN_CLUSTERS.contains(&plain(units).as_str())
    }
}

/// Find the index (inside the vowel run) that should receive the tone mark.
///
/// This function is deliberately *lenient*: it always returns an index, even
/// for intermediate or slightly-invalid clusters, so that rendering remains
/// stable while the user is typing. Validation decides whether a tone may be
/// applied in the first place.
pub fn tone_position(units: &[Unit], has_final: bool, modern: bool) -> usize {
    let n = units.len();
    if n <= 1 {
        return 0;
    }
    let cluster = rendered(units).to_lowercase();
    match cluster.as_str() {
        // Tone on the first vowel.
        "ai" | "ao" | "au" | "ay" | "âu" | "ây" | "eo" | "êu" | "ia" | "iu" | "oi" | "ôi"
        | "ơi" | "ui" | "ưi" | "ưu" | "uu" | "ei" | "aa" | "ee" => 0,
        // "oo" only appears in loanwords such as "boong", where a final
        // consonant puts the mark on the second o. In an open reverted state
        // ("osoo" -> "óo") the mark stays on the first o.
        "oo" => {
            if has_final {
                1
            } else {
                0
            }
        }
        // Tone on the second vowel.
        "ie" | "iê" | "ye" | "yê" | "ue" | "uê" | "uô" | "uơ" | "ươ" => 1,
        // uo is context dependent before the diacritic key is typed.
        "uo" => {
            if has_final {
                1
            } else {
                0
            }
        }
        // ưa always takes the tone on ư.
        "ưa" => 0,
        // ua: open syllable -> u, closed syllable -> a, uâ -> â.
        "ua" => {
            if has_final {
                1
            } else {
                0
            }
        }
        "uâ" => 1,
        // oa/oă: oă always on a; oa depends on the tone style when open.
        "oa" | "oă" => {
            if cluster == "oă" || has_final {
                1
            } else if modern {
                1
            } else {
                0
            }
        }
        // oe/uy: old style places the mark on the first vowel when open.
        "oe" => {
            if has_final {
                1
            } else if modern {
                1
            } else {
                0
            }
        }
        "uy" => {
            if has_final {
                1
            } else if modern {
                1
            } else {
                0
            }
        }
        // Triphthongs with the mark on the middle vowel.
        "ieu" | "iêu" | "yeu" | "yêu" | "oai" | "oay" | "oeo" | "uay" | "uây" | "uoi" | "uôi"
        | "ươi" | "uya" | "uou" | "ươu" | "uyu" | "ueu" | "uêu" | "oao" => 1,
        // uyê places the mark on ê (the last vowel).
        "uye" | "uyê" => 2,
        // Fallback for intermediate/invalid clusters: use the first pair so
        // that a tone, once applied, stays where the user saw it.
        _ => {
            if n >= 3 {
                tone_position(&units[..2], false, modern)
            } else if units[1].diacritic != Diacritic::None {
                1
            } else if units[0].diacritic != Diacritic::None {
                0
            } else if has_final {
                1
            } else {
                0
            }
        }
    }
}

/// Convenience helper: tone position for a buffer split at `vowel_start..vowel_end`.
pub fn tone_position_in(
    units: &[Unit],
    vowel_start: usize,
    vowel_end: usize,
    has_final: bool,
    modern: bool,
) -> usize {
    if vowel_start >= vowel_end || vowel_end > units.len() {
        return 0;
    }
    tone_position(&units[vowel_start..vowel_end], has_final, modern)
}

/// Apply a tone to a vowel run and return the rendered characters.
pub fn apply_tone(units: &[Unit], tone: Tone, has_final: bool, modern: bool) -> Vec<char> {
    let pos = tone_position(units, has_final, modern);
    units
        .iter()
        .enumerate()
        .map(|(i, u)| {
            if i == pos {
                u.glyph_with_tone(tone)
            } else {
                u.glyph()
            }
        })
        .collect()
}
