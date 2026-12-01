//! Vietnamese syllable validation (pre-transformation gate).
//!
//! Rules are checked in order and the first failure is returned. Validation is
//! intentionally a little permissive while the user is still typing, but it
//! rejects foreign consonant clusters, invalid vowel combinations and illegal
//! tone/final combinations.

use crate::buffer::{Diacritic, Tone, Unit};
use crate::constants::{is_valid_final, is_valid_initial, is_valid_mark, FINALS_2, STOP_FINALS};
use crate::syllable::{self, Syllable};
use crate::vowel_matrix;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidationError {
    NoVowel,
    InvalidInitial,
    InvalidFinal,
    InvalidSpelling,
    InvalidVowelPattern,
    InvalidTone,
}

impl ValidationError {
    /// True when the error is about the overall consonant frame rather than the
    /// vowel pattern. Used by English auto-restore.
    pub fn is_structural(self) -> bool {
        matches!(
            self,
            ValidationError::NoVowel
                | ValidationError::InvalidInitial
                | ValidationError::InvalidFinal
                | ValidationError::InvalidSpelling
        )
    }
}

/// Validate a word buffer with an optional tone.
pub fn validate(units: &[Unit], tone: Tone) -> Result<Syllable, ValidationError> {
    if units.is_empty() {
        return Err(ValidationError::NoVowel);
    }

    let keys: Vec<char> = units.iter().map(Unit::key).collect();
    let syl = syllable::parse_keys(&keys).ok_or(ValidationError::NoVowel)?;

    if !syl.has_vowel() {
        return Err(ValidationError::NoVowel);
    }

    let initial = syl.initial(&keys);
    if initial == "q" {
        // q must always be followed by u.
        return Err(ValidationError::InvalidInitial);
    }
    if !is_valid_initial(&initial) {
        return Err(ValidationError::InvalidInitial);
    }

    let final_c = syl.final_c(&keys);
    if !is_valid_final(&final_c) {
        return Err(ValidationError::InvalidFinal);
    }

    // Every diacritic must be meaningful for its base letter.
    for unit in units {
        if !is_valid_mark(unit.base, unit.diacritic) {
            return Err(ValidationError::InvalidVowelPattern);
        }
    }

    let vowels = &units[syl.vowel_start..syl.vowel_end];
    if !vowel_matrix::is_valid_cluster(vowels) {
        return Err(ValidationError::InvalidVowelPattern);
    }

    validate_spelling(&initial, vowels)?;
    validate_final_rules(vowels, &final_c, tone)?;

    Ok(syl)
}

/// Check `c/k/q`, `g/gh`, `ng/ngh` distribution.
fn validate_spelling(initial: &str, vowels: &[Unit]) -> Result<(), ValidationError> {
    let first = vowels[0].base;
    let first_is_front = matches!(first, 'e' | 'i' | 'y');
    let first_is_back = matches!(first, 'a' | 'o' | 'u');

    match initial {
        "c" if first_is_front => return Err(ValidationError::InvalidSpelling),
        "k" if first_is_back => return Err(ValidationError::InvalidSpelling),
        "g" if first == 'e' => return Err(ValidationError::InvalidSpelling),
        "gh" if first_is_back => return Err(ValidationError::InvalidSpelling),
        "ng" if matches!(first, 'e' | 'i') => return Err(ValidationError::InvalidSpelling),
        "ngh" if first_is_back => return Err(ValidationError::InvalidSpelling),
        _ => {}
    }
    Ok(())
}

/// Check phonotactic restrictions on the final consonant and tone.
fn validate_final_rules(vowels: &[Unit], final_c: &str, tone: Tone) -> Result<(), ValidationError> {
    let last = vowels[vowels.len() - 1];

    if STOP_FINALS.contains(&final_c) && !tone.is_stop_allowed() {
        return Err(ValidationError::InvalidTone);
    }

    // Vietnamese has "-inh", not "-ing" with a tone mark.
    if tone != Tone::Ngang
        && final_c == "ng"
        && vowels.len() == 1
        && last.base == 'i'
        && last.diacritic == Diacritic::None
    {
        return Err(ValidationError::InvalidTone);
    }

    // Avoid an unused-import warning on platforms where the constant is only
    // used in tests.
    let _ = FINALS_2;

    Ok(())
}

/// Whether the rendered word looks like a complete Vietnamese syllable.
pub fn is_valid_word(units: &[Unit], tone: Tone) -> bool {
    validate(units, tone).is_ok()
}
