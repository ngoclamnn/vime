//! Abbreviations / macros ("gõ tắt").

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MacroCondition {
    /// Expand as soon as the trigger is completed.
    Immediate,
    /// Expand when the word boundary key (space, punctuation, enter) is pressed.
    OnWordBoundary,
}

impl Default for MacroCondition {
    fn default() -> Self {
        Self::OnWordBoundary
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaseMode {
    /// Use the replacement exactly as written.
    Exact,
    /// Follow the case of the typed trigger.
    MatchCase,
}

impl Default for CaseMode {
    fn default() -> Self {
        Self::MatchCase
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Shortcut {
    pub trigger: String,
    pub replacement: String,
    #[serde(default)]
    pub condition: MacroCondition,
    #[serde(default)]
    pub case_mode: CaseMode,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

impl Shortcut {
    pub fn new(trigger: impl Into<String>, replacement: impl Into<String>) -> Self {
        Self {
            trigger: trigger.into(),
            replacement: replacement.into(),
            condition: MacroCondition::OnWordBoundary,
            case_mode: CaseMode::MatchCase,
            enabled: true,
        }
    }
}

/// Find the best matching enabled shortcut for a typed word.
///
/// `boundary` is true when the caller is at a word boundary. Immediate
/// shortcuts are expected to be handled by [`find_immediate`].
pub fn find<'a>(word: &str, shortcuts: &'a [Shortcut], boundary: bool) -> Option<&'a Shortcut> {
    let lower = word.to_lowercase();
    let mut best: Option<&Shortcut> = None;
    for sc in shortcuts {
        if !sc.enabled || sc.trigger.is_empty() {
            continue;
        }
        if sc.condition == MacroCondition::OnWordBoundary && !boundary {
            continue;
        }
        if sc.trigger.to_lowercase() != lower {
            continue;
        }
        if best
            .map(|b| sc.trigger.chars().count() > b.trigger.chars().count())
            .unwrap_or(true)
        {
            best = Some(sc);
        }
    }
    best
}

/// Find an immediate shortcut that should expand right now.
pub fn find_immediate<'a>(word: &str, shortcuts: &'a [Shortcut]) -> Option<&'a Shortcut> {
    let lower = word.to_lowercase();
    shortcuts.iter().find(|sc| {
        sc.enabled
            && sc.condition == MacroCondition::Immediate
            && sc.trigger.to_lowercase() == lower
    })
}

/// Render the replacement with the requested case behaviour.
pub fn apply_case(shortcut: &Shortcut, typed: &str) -> String {
    match shortcut.case_mode {
        CaseMode::Exact => shortcut.replacement.clone(),
        CaseMode::MatchCase => {
            let letters: Vec<char> = typed.chars().filter(|c| c.is_alphabetic()).collect();
            if letters.is_empty() {
                return shortcut.replacement.clone();
            }
            let all_upper = letters.iter().all(|c| c.is_uppercase());
            let first_upper = letters[0].is_uppercase();
            if all_upper {
                shortcut.replacement.to_uppercase()
            } else if first_upper {
                let mut chars = shortcut.replacement.chars();
                match chars.next() {
                    Some(first) => {
                        let mut s: String = first.to_uppercase().collect();
                        s.push_str(chars.as_str());
                        s
                    }
                    None => String::new(),
                }
            } else {
                shortcut.replacement.clone()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_boundary_match_and_case() {
        let sc = Shortcut::new("vn", "Việt Nam");
        let list = [sc.clone()];
        assert!(find("vns", &list, true).is_none());
        let m = find("VN", &list, true).unwrap();
        assert_eq!(apply_case(m, "VN"), "VIỆT NAM");
        let m = find("Vn", &list, true).unwrap();
        assert_eq!(apply_case(m, "Vn"), "Việt Nam");
        assert_eq!(apply_case(m, "vn"), "Việt Nam");
    }
}
