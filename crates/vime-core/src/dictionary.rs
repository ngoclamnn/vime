//! Embedded English / Vietnamese word lists used by English auto-restore.
//!
//! The English list is derived from the SCOWL word lists (levels 10–40) plus a
//! small supplement of modern slang; the Vietnamese list is compiled from the
//! word list in `crates/vime-core/data-src/`. See `THIRD_PARTY_NOTICES.md` in
//! the repository root and `crates/vime-core/data-src/generate.mjs`, which
//! regenerates both files.

use std::collections::HashSet;
use std::sync::LazyLock;

const ENGLISH: &str = include_str!("data/english_words.txt");
const VIETNAMESE: &str = include_str!("data/vietnamese_words.txt");
const KEEP: &str = include_str!("data/keep_words.txt");

fn load_words(data: &'static str, skip_first_line: bool) -> HashSet<&'static str> {
    data.lines()
        .skip(if skip_first_line { 1 } else { 0 })
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .filter(|w| w.chars().all(|c| c.is_ascii_alphabetic()))
        .collect()
}

// The `.dic` files mix case and contain Vietnamese diacritics, so lowercasing
// may change the byte length. Store owned `String`s; lookups still borrow `str`.
fn load_lower(data: &'static str, skip_first_line: bool) -> HashSet<String> {
    data.lines()
        .skip(if skip_first_line { 1 } else { 0 })
        .map(str::trim)
        .filter(|w| !w.is_empty() && w.chars().all(char::is_alphabetic))
        .map(str::to_lowercase)
        .collect()
}

static ENGLISH_DICT: LazyLock<HashSet<&'static str>> = LazyLock::new(|| load_words(ENGLISH, false));
static VIETNAMESE_DICT: LazyLock<HashSet<String>> = LazyLock::new(|| load_lower(VIETNAMESE, true));
static KEEP_DICT: LazyLock<HashSet<String>> = LazyLock::new(|| load_lower(KEEP, true));

pub fn is_english(word: &str) -> bool {
    let lower = word.to_ascii_lowercase();
    ENGLISH_DICT.contains(lower.as_str())
}

pub fn is_vietnamese(word: &str) -> bool {
    let lower = word.to_lowercase();
    VIETNAMESE_DICT.contains(lower.as_str())
}

pub fn should_keep(word: &str) -> bool {
    let lower = word.to_ascii_lowercase();
    KEEP_DICT.contains(lower.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_words() {
        assert!(is_english("this"));
        assert!(is_english("user"));
        assert!(is_english("keep"));
        assert!(!is_english("qqqqq"));
        assert!(is_vietnamese("bán"));
        assert!(is_vietnamese("Việt"));
        assert!(!is_vietnamese("hello"));
        assert!(should_keep("as"));
    }
}
