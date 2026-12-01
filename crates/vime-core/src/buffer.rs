//! Internal word buffer and character representation.

use crate::constants::{compose, is_vowel};

/// A vowel diacritic (or the stroke on `d`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Diacritic {
    #[default]
    None,
    /// `^` on a/e/o
    Circumflex,
    /// `ʼ` (horn) on o/u
    Horn,
    /// `˘` (breve) on a
    Breve,
    /// `đ`
    Stroke,
}

/// One of the six Vietnamese tones.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tone {
    #[default]
    Ngang,
    Sac,
    Huyen,
    Hoi,
    Nga,
    Nang,
}

impl Tone {
    #[inline]
    pub fn index(self) -> usize {
        match self {
            Tone::Ngang => 0,
            Tone::Sac => 1,
            Tone::Huyen => 2,
            Tone::Hoi => 3,
            Tone::Nga => 4,
            Tone::Nang => 5,
        }
    }

    /// Tones allowed on a syllable closed by a stop consonant (`p t c ch`).
    #[inline]
    pub fn is_stop_allowed(self) -> bool {
        matches!(self, Tone::Ngang | Tone::Sac | Tone::Nang)
    }

    /// Map a Telex tone key to a tone.
    pub fn from_key(c: char) -> Option<Tone> {
        match c.to_ascii_lowercase() {
            's' => Some(Tone::Sac),
            'f' => Some(Tone::Huyen),
            'r' => Some(Tone::Hoi),
            'x' => Some(Tone::Nga),
            'j' => Some(Tone::Nang),
            _ => None,
        }
    }

    pub fn from_vietnamese_char(c: char) -> Option<Tone> {
        // The tone is encoded in the codepoint; this helper is only used by the
        // config/UI when a user pastes a word. Keeping it simple, we return the
        // tone only for the basic Latin vowels with combining marks is out of
        // scope. The engine itself never needs this.
        let _ = c;
        None
    }
}

/// A single character in the word buffer.
///
/// `base` is always a lowercase ASCII letter. Case and Vietnamese diacritics
/// are stored separately so that transformations can be re-applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unit {
    pub base: char,
    pub caps: bool,
    pub diacritic: Diacritic,
}

impl Unit {
    pub fn new(base: char, caps: bool) -> Self {
        Self {
            base: base.to_ascii_lowercase(),
            caps,
            diacritic: Diacritic::None,
        }
    }

    pub fn with_diacritic(base: char, caps: bool, diacritic: Diacritic) -> Self {
        Self {
            base: base.to_ascii_lowercase(),
            caps,
            diacritic,
        }
    }

    #[inline]
    pub fn is_vowel(&self) -> bool {
        is_vowel(self.base)
    }

    /// Render without a tone mark.
    pub fn glyph(&self) -> char {
        let c = compose(self.base, self.diacritic, Tone::Ngang);
        if self.caps {
            c.to_uppercase().next().unwrap_or(c)
        } else {
            c
        }
    }

    /// Render with a tone mark.
    pub fn glyph_with_tone(&self, tone: Tone) -> char {
        let c = compose(self.base, self.diacritic, tone);
        if self.caps {
            c.to_uppercase().next().unwrap_or(c)
        } else {
            c
        }
    }

    /// Plain ASCII representation ignoring case and diacritics.
    pub fn key(&self) -> char {
        self.base
    }
}

/// Check whether a unit already carries a Vietnamese-specific diacritic.
#[inline]
pub fn has_diacritic(unit: &Unit) -> bool {
    unit.diacritic != Diacritic::None
}
