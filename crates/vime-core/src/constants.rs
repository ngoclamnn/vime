//! Vietnamese alphabet tables, constants and Unicode composition helpers.
//!
//! The composition table is the single source of truth for turning the
//! internal `(base letter, diacritic, tone)` representation into the correct
//! precomposed Unicode character.

use crate::buffer::{Diacritic, Tone};

pub const MAX_WORD_CHARS: usize = 32;

/// Vietnamese vowels, as their plain ASCII base letters.
pub const VOWELS: [char; 6] = ['a', 'e', 'i', 'o', 'u', 'y'];

/// Single-letter initial consonants (including `d`, which may carry a stroke).
pub const INITIALS_1: &[&str] = &[
    "b", "c", "d", "g", "h", "k", "l", "m", "n", "p", "q", "r", "s", "t", "v", "x",
];

/// Two-letter initial consonants. `kr` is accepted for ethnic-minority names
/// such as `Krông`.
pub const INITIALS_2: &[&str] = &[
    "ch", "gh", "gi", "kh", "kr", "ng", "nh", "ph", "qu", "th", "tr",
];

/// Three-letter initial consonant.
pub const INITIALS_3: &[&str] = &["ngh"];

/// Single-letter final consonants. `k` is accepted for ethnic-minority names
/// such as `Đắk Lắk`, `Búk`.
pub const FINALS_1: &[&str] = &["c", "k", "m", "n", "p", "t"];

/// Two-letter final consonants.
pub const FINALS_2: &[&str] = &["ch", "ng", "nh"];

/// Final consonants that only accept `sắc` or `nặng`.
pub const STOP_FINALS: &[&str] = &["p", "t", "c", "ch"];

/// Check whether `c` is a Vietnamese vowel base letter.
#[inline]
pub fn is_vowel(c: char) -> bool {
    matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y')
}

/// Check whether `initial` is an allowed initial consonant string.
pub fn is_valid_initial(initial: &str) -> bool {
    initial.is_empty()
        || INITIALS_1.contains(&initial)
        || INITIALS_2.contains(&initial)
        || INITIALS_3.contains(&initial)
}

/// Check whether `final_c` is an allowed final consonant string.
pub fn is_valid_final(final_c: &str) -> bool {
    final_c.is_empty() || FINALS_1.contains(&final_c) || FINALS_2.contains(&final_c)
}

// ---------------------------------------------------------------------------
// Unicode composition
// ---------------------------------------------------------------------------

const A: [char; 6] = ['a', 'á', 'à', 'ả', 'ã', 'ạ'];
const A_BREVE: [char; 6] = ['ă', 'ắ', 'ằ', 'ẳ', 'ẵ', 'ặ'];
const A_CIRC: [char; 6] = ['â', 'ấ', 'ầ', 'ẩ', 'ẫ', 'ậ'];
const E: [char; 6] = ['e', 'é', 'è', 'ẻ', 'ẽ', 'ẹ'];
const E_CIRC: [char; 6] = ['ê', 'ế', 'ề', 'ể', 'ễ', 'ệ'];
const I: [char; 6] = ['i', 'í', 'ì', 'ỉ', 'ĩ', 'ị'];
const O: [char; 6] = ['o', 'ó', 'ò', 'ỏ', 'õ', 'ọ'];
const O_CIRC: [char; 6] = ['ô', 'ố', 'ồ', 'ổ', 'ỗ', 'ộ'];
const O_HORN: [char; 6] = ['ơ', 'ớ', 'ờ', 'ở', 'ỡ', 'ợ'];
const U: [char; 6] = ['u', 'ú', 'ù', 'ủ', 'ũ', 'ụ'];
const U_HORN: [char; 6] = ['ư', 'ứ', 'ừ', 'ử', 'ữ', 'ự'];
const Y: [char; 6] = ['y', 'ý', 'ỳ', 'ỷ', 'ỹ', 'ỵ'];
const D: [char; 6] = ['d', 'd', 'd', 'd', 'd', 'd'];
const D_STROKE: [char; 6] = ['đ', 'đ', 'đ', 'đ', 'đ', 'đ'];

/// Compose a lowercase Vietnamese character from its base letter, diacritic
/// and tone. Invalid `(base, diacritic)` combinations fall back to the plain
/// base letter.
pub fn compose(base: char, diacritic: Diacritic, tone: Tone) -> char {
    let idx = tone.index();
    let row: &[char; 6] = match (base, diacritic) {
        ('a', Diacritic::None) => &A,
        ('a', Diacritic::Breve) => &A_BREVE,
        ('a', Diacritic::Circumflex) => &A_CIRC,
        ('e', Diacritic::None) => &E,
        ('e', Diacritic::Circumflex) => &E_CIRC,
        ('i', Diacritic::None) => &I,
        ('o', Diacritic::None) => &O,
        ('o', Diacritic::Circumflex) => &O_CIRC,
        ('o', Diacritic::Horn) => &O_HORN,
        ('u', Diacritic::None) => &U,
        ('u', Diacritic::Horn) => &U_HORN,
        ('y', Diacritic::None) => &Y,
        ('d', Diacritic::Stroke) => &D_STROKE,
        ('d', _) => &D,
        _ => return base,
    };
    row[idx]
}

/// Check whether a `(base, diacritic)` combination is meaningful in Vietnamese.
pub fn is_valid_mark(base: char, diacritic: Diacritic) -> bool {
    matches!(
        (base, diacritic),
        (_, Diacritic::None)
            | ('a', Diacritic::Breve)
            | ('a', Diacritic::Circumflex)
            | ('e', Diacritic::Circumflex)
            | ('o', Diacritic::Circumflex)
            | ('o', Diacritic::Horn)
            | ('u', Diacritic::Horn)
            | ('d', Diacritic::Stroke)
    )
}
