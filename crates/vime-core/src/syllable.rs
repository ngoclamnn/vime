//! Vietnamese syllable parser: `(C1)(G)V(C2)`.

use crate::buffer::Unit;
use crate::constants::is_vowel;

/// Byte/char ranges inside the word buffer describing the syllable parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Syllable {
    pub initial_start: usize,
    pub initial_end: usize,
    pub vowel_start: usize,
    pub vowel_end: usize,
    pub final_start: usize,
    pub final_end: usize,
}

impl Syllable {
    pub fn initial<'a>(&self, keys: &'a [char]) -> String {
        keys[self.initial_start..self.initial_end].iter().collect()
    }

    pub fn final_c<'a>(&self, keys: &'a [char]) -> String {
        keys[self.final_start..self.final_end].iter().collect()
    }

    pub fn has_final(&self) -> bool {
        self.final_end > self.final_start
    }

    pub fn has_vowel(&self) -> bool {
        self.vowel_end > self.vowel_start
    }
}

/// Parse a word buffer into syllable parts.
///
/// Returns `None` when no vowel can be found at all (after resolving the `qu`
/// and `gi` initials).
pub fn parse(units: &[Unit]) -> Option<Syllable> {
    let keys: Vec<char> = units.iter().map(Unit::key).collect();
    parse_keys(&keys)
}

/// Parse a sequence of lowercase base keys.
pub fn parse_keys(keys: &[char]) -> Option<Syllable> {
    if keys.is_empty() {
        return None;
    }

    let first_vowel = keys.iter().position(|&c| is_vowel(c))?;
    let mut initial_end = first_vowel;
    let mut vowel_start = first_vowel;

    // "qu" is a single initial consonant unit. `u` is not part of the vowel
    // nucleus in words like qua, quê, quy, quyên.
    if first_vowel == 1 && keys[0] == 'q' && keys.get(1) == Some(&'u') {
        initial_end = 2;
        vowel_start = 2;
    }

    // "gi" is a single initial consonant unit when followed by another vowel
    // (gia, gió, giữ...). When followed by a consonant (gìn), `i` is the vowel
    // and the initial is only `g`.
    if first_vowel == 1 && keys[0] == 'g' && keys.get(1) == Some(&'i') {
        if keys.len() >= 3 && is_vowel(keys[2]) {
            initial_end = 2;
            vowel_start = 2;
        }
    }

    let mut vowel_end = vowel_start;
    while vowel_end < keys.len() && is_vowel(keys[vowel_end]) {
        vowel_end += 1;
    }

    if vowel_end == vowel_start {
        // Things like "qu" with nothing after the u.
        return Some(Syllable {
            initial_start: 0,
            initial_end,
            vowel_start,
            vowel_end,
            final_start: vowel_end,
            final_end: keys.len(),
        });
    }

    Some(Syllable {
        initial_start: 0,
        initial_end,
        vowel_start,
        vowel_end,
        final_start: vowel_end,
        final_end: keys.len(),
    })
}
