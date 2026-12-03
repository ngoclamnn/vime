//! The Telex typing engine.

use serde::{Deserialize, Serialize};

use crate::buffer::{Diacritic, Tone, Unit};
use crate::constants::{is_vowel, MAX_WORD_CHARS};
use crate::restore::{self, RestoreInput};
use crate::shortcut::{self, Shortcut};
use crate::syllable;
use crate::validation::{self, ValidationError};
use crate::vowel_matrix;

/// Engine settings.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EngineConfig {
    /// New tone placement (`hoà`, `thuý`) when true, old style (`hòa`, `thúy`)
    /// when false.
    #[serde(default = "default_true")]
    pub modern_tone: bool,
    /// Restore English words at word boundaries.
    #[serde(default = "default_true")]
    pub auto_restore: bool,
    /// When false (default), an explicit double-tap correction (`hí` + `s` ->
    /// `his`) is still overridden at the boundary when the raw keys form an
    /// English word, so `hiss` stays `hiss`. When true, the correction wins
    /// whenever it is itself an English word.
    #[serde(default)]
    pub restore_priority: bool,
    /// Enable abbreviations/macros.
    #[serde(default = "default_true")]
    pub macros_enabled: bool,
    #[serde(default)]
    pub shortcuts: Vec<Shortcut>,
}

fn default_true() -> bool {
    true
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            modern_tone: true,
            auto_restore: true,
            restore_priority: false,
            macros_enabled: true,
            shortcuts: default_shortcuts(),
        }
    }
}

pub fn default_shortcuts() -> Vec<Shortcut> {
    vec![
        Shortcut::new("vn", "Việt Nam"),
        Shortcut::new("hcm", "Hồ Chí Minh"),
        Shortcut::new("ko", "không"),
        Shortcut::new("dc", "được"),
        Shortcut::new("ng", "người"),
        Shortcut::new("sđt", "số điện thoại"),
    ]
}

/// Result of feeding one key to the engine.
///
/// The platform should delete `backspace` characters before the caret and then
/// insert `text`. When `consumed` is true the original key must be swallowed;
/// otherwise it should be passed through to the application (after applying the
/// replacement, if any).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Step {
    pub consumed: bool,
    pub backspace: usize,
    pub text: String,
    pub boundary: bool,
}

impl Step {
    pub fn pass() -> Self {
        Self::default()
    }

    pub fn is_noop(&self) -> bool {
        self.backspace == 0 && self.text.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
enum LastTransform {
    #[default]
    None,
    Stroke {
        target: usize,
    },
    Circumflex {
        key: char,
        target: usize,
    },
    Horn {
        targets: Vec<usize>,
    },
    Breve {
        target: usize,
    },
    Mark {
        key: char,
    },
    WAsVowel,
}

pub struct Engine {
    config: EngineConfig,
    units: Vec<Unit>,
    raw: Vec<char>,
    tone: Tone,
    last: LastTransform,
    reverted_circumflex: Option<char>,
    pending_u_horn: Option<usize>,
    had_transform: bool,
    /// A vowel was typed after a tone key had been applied (`there` -> thể).
    tone_mid_word: bool,
    /// The user explicitly undid a transformation by double-tapping a key or
    /// pressing `z` (the Telex remove key). Such a correction takes priority
    /// over English auto-restore.
    explicit_revert: bool,
    last_rendered: String,
}

impl Engine {
    pub fn new(config: EngineConfig) -> Self {
        Self {
            config,
            units: Vec::with_capacity(32),
            raw: Vec::with_capacity(32),
            tone: Tone::Ngang,
            last: LastTransform::None,
            reverted_circumflex: None,
            pending_u_horn: None,
            had_transform: false,
            tone_mid_word: false,
            explicit_revert: false,
            last_rendered: String::new(),
        }
    }

    pub fn config(&self) -> &EngineConfig {
        &self.config
    }

    pub fn set_config(&mut self, config: EngineConfig) {
        self.config = config;
        // Recompute the word with the new tone style / macros.
        self.rebuild();
    }

    pub fn has_content(&self) -> bool {
        !self.raw.is_empty()
    }

    pub fn raw_text(&self) -> String {
        self.raw.iter().collect()
    }

    /// Whether the current word is a complete, valid Vietnamese syllable.
    ///
    /// This is the same predicate that gates every transformation, so it can be
    /// used at a word boundary to decide whether the rendering is real
    /// Vietnamese or an artefact of English letters that happen to be Telex
    /// modifiers.
    pub fn is_valid_word(&self) -> bool {
        validation::is_valid_word(&self.units, self.tone)
    }

    /// Render the current word, including its tone mark.
    pub fn render(&self) -> String {
        if self.units.is_empty() {
            return String::new();
        }
        if let Some(syl) = syllable::parse(&self.units) {
            if syl.has_vowel() {
                let pos = vowel_matrix::tone_position(
                    &self.units[syl.vowel_start..syl.vowel_end],
                    syl.has_final(),
                    self.config.modern_tone,
                );
                let tone_index = syl.vowel_start + pos;
                return self
                    .units
                    .iter()
                    .enumerate()
                    .map(|(i, u)| {
                        if i == tone_index {
                            u.glyph_with_tone(self.tone)
                        } else {
                            u.glyph()
                        }
                    })
                    .collect();
            }
        }
        self.units.iter().map(Unit::glyph).collect()
    }

    /// Feed a letter. Non-letters are treated as a word boundary.
    pub fn type_char(&mut self, c: char) -> Step {
        if !c.is_ascii_alphabetic() {
            return self.boundary();
        }

        let consumed = self.feed_letter(c);

        // Immediate macro expansion.
        if self.config.macros_enabled && !self.raw.is_empty() {
            let raw = self.raw_text();
            if let Some(sc) = shortcut::find_immediate(&raw, &self.config.shortcuts) {
                let replacement = shortcut::apply_case(sc, &raw);
                let old = self.last_rendered.clone();
                let step = diff_replace(&old, &replacement, true);
                self.reset_word();
                self.last_rendered.clear();
                return step;
            }
        }

        self.step_from_render(consumed)
    }

    /// Handle the Backspace key.
    ///
    /// The engine removes the last *raw* key and replays the rest of the word,
    /// which correctly recomputes diacritics and tone placement.
    pub fn backspace(&mut self) -> Step {
        if self.raw.is_empty() {
            self.reset_word();
            self.last_rendered.clear();
            return Step::pass();
        }
        let old = self.last_rendered.clone();
        self.raw.pop();
        self.rebuild();
        let new = self.render();
        let step = diff_replace(&old, &new, true);
        self.last_rendered = new;
        step
    }

    /// Finish the current word (space, punctuation, enter, focus change...).
    ///
    /// Returns the replacement that must be applied *before* the boundary key is
    /// passed to the application. The engine always resets afterwards.
    pub fn boundary(&mut self) -> Step {
        let old = self.last_rendered.clone();
        let rendered = self.render();
        let raw = self.raw_text();

        let mut final_text = rendered.clone();

        if !raw.is_empty() {
            let mut done = false;

            if self.config.macros_enabled {
                if let Some(sc) = shortcut::find(&raw, &self.config.shortcuts, true) {
                    final_text = shortcut::apply_case(sc, &raw);
                    done = true;
                }
            }

            if !done && self.config.auto_restore {
                let tone_only = self.tone != Tone::Ngang
                    && !self.units.iter().any(|u| u.diacritic != Diacritic::None);
                let stroke_abbrev = self
                    .units
                    .iter()
                    .any(|u| u.diacritic == Diacritic::Stroke)
                    && !self.units.iter().any(Unit::is_vowel);
                if restore::should_restore(RestoreInput {
                    raw: &raw,
                    rendered: &rendered,
                    had_transform: self.had_transform,
                    tone_only,
                    tone_mid_word: self.tone_mid_word,
                    explicit_revert: self.explicit_revert,
                    restore_priority: self.config.restore_priority,
                    valid_word: self.is_valid_word(),
                    stroke_abbrev,
                }) {
                    final_text = raw;
                }
            }
        }

        let step = diff_replace(&old, &final_text, false);
        self.reset_word();
        self.last_rendered.clear();
        step
    }

    /// Clear the current word without producing any replacement. Used when the
    /// user clicks elsewhere or presses a navigation key.
    pub fn cancel_word(&mut self) {
        self.reset_word();
        self.last_rendered.clear();
    }

    /// Replace the current word with its raw keystrokes and end the word.
    ///
    /// Used for the Esc key: the first press undoes every transformation of
    /// the word (`việt` -> `vieett`); a second press finds no word left, the
    /// step is a no-op and the platform lets the key through to the
    /// application.
    pub fn undo_word(&mut self) -> Step {
        let old = self.last_rendered.clone();
        let raw = self.raw_text();
        let step = if raw.is_empty() {
            Step::pass()
        } else {
            diff_replace(&old, &raw, true)
        };
        self.reset_word();
        self.last_rendered.clear();
        step
    }

    /// Force a full re-render from the raw keys (used after a config change).
    pub fn rebuild(&mut self) {
        let raw = self.raw.clone();
        let mut fresh = Engine::new(self.config.clone());
        for c in raw {
            fresh.feed_letter(c);
        }
        self.units = fresh.units;
        self.raw = fresh.raw;
        self.tone = fresh.tone;
        self.last = fresh.last;
        self.reverted_circumflex = fresh.reverted_circumflex;
        self.pending_u_horn = fresh.pending_u_horn;
        self.had_transform = fresh.had_transform;
        self.tone_mid_word = fresh.tone_mid_word;
        self.explicit_revert = fresh.explicit_revert;
    }

    // -----------------------------------------------------------------
    // Internals
    // -----------------------------------------------------------------

    fn reset_word(&mut self) {
        self.units.clear();
        self.raw.clear();
        self.tone = Tone::Ngang;
        self.last = LastTransform::None;
        self.reverted_circumflex = None;
        self.pending_u_horn = None;
        self.had_transform = false;
        self.tone_mid_word = false;
        self.explicit_revert = false;
    }

    fn step_from_render(&mut self, consumed: bool) -> Step {
        let new = self.render();
        let step = diff_replace(&self.last_rendered, &new, consumed);
        self.last_rendered = new;
        step
    }

    /// Process a key and update the internal state. Returns whether the key was
    /// consumed (i.e. not inserted literally).
    fn feed_letter(&mut self, c: char) -> bool {
        // The word buffer is bounded on purpose: no Vietnamese syllable comes
        // anywhere near `MAX_WORD_CHARS`. Once a run of letters is that long it
        // cannot be a syllable any more, so the current word is abandoned (the
        // text already on screen stays) and the key is passed through
        // literally. This keeps pastes, key repeat and long English runs from
        // being rewritten character by character.
        if self.raw.len() >= MAX_WORD_CHARS {
            self.cancel_word();
            return false;
        }

        let lower = c.to_ascii_lowercase();
        let caps = c.is_ascii_uppercase();

        // A vowel typed while a tone mark is already applied means the tone
        // key was not at the end of the word (`there` -> thể). Remember it so
        // English auto-restore can prefer the raw keys at the boundary.
        if self.tone != Tone::Ngang && is_vowel(lower) {
            self.tone_mid_word = true;
        }

        self.raw.push(c);

        // 1. Stroke (d -> đ)
        if lower == 'd' {
            if let Some(consumed) = self.try_stroke(caps) {
                return consumed;
            }
        }

        // 2. Diacritics (aa, ee, oo, aw, ow, uw)
        if matches!(lower, 'a' | 'e' | 'o' | 'w') {
            if let Some(consumed) = self.try_diacritic(lower, caps) {
                return consumed;
            }
        }

        // 3. Tone marks (s, f, r, x, j)
        if let Some(tone) = Tone::from_key(lower) {
            if let Some(consumed) = self.try_mark(lower, tone) {
                return consumed;
            }
        }

        // 4. Remove (z)
        if lower == 'z' {
            if let Some(consumed) = self.try_remove() {
                return consumed;
            }
        }

        // 5. W as a vowel (ư)
        if lower == 'w' {
            if let Some(consumed) = self.try_w_vowel(caps) {
                return consumed;
            }
        }

        // 6. Literal letter
        self.push_normal(lower, caps);
        false
    }

    fn try_stroke(&mut self, caps: bool) -> Option<bool> {
        // Revert a previous dd -> đ when d is pressed again immediately.
        let prev_is_d =
            self.raw.len() >= 2 && self.raw[self.raw.len() - 2].eq_ignore_ascii_case(&'d');
        if prev_is_d {
            if let LastTransform::Stroke { target } = self.last {
                if let Some(unit) = self.units.get_mut(target) {
                    unit.diacritic = Diacritic::None;
                }
                self.last = LastTransform::None;
                self.explicit_revert = true;
                self.push_normal('d', caps);
                return Some(true);
            }
        }

        // dd at the beginning of the word.
        if self.units.len() == 1
            && self.units[0].base == 'd'
            && self.units[0].diacritic == Diacritic::None
        {
            self.units[0].diacritic = Diacritic::Stroke;
            self.last = LastTransform::Stroke { target: 0 };
            self.had_transform = true;
            return Some(true);
        }

        // d as modifier for an earlier d (dod -> đo).
        if let Some(pos) = self
            .units
            .iter()
            .position(|u| u.base == 'd' && u.diacritic == Diacritic::None)
        {
            // Validate the *keys* as well as the rendered word. A delayed
            // stroke often arrives before a horn/circumflex key completes the
            // cluster, e.g. "duwod..." where the buffer is "dưo" (rendered
            // "ưo" is not a cluster yet) but the keys "duo" are fine.
            //
            // A failed tone key stays in the buffer as a literal letter until
            // the horn absorbs it ("duwocjdw"). A tone key after the first
            // vowel can never be a Vietnamese consonant (s/x/r are only
            // initials), so ignore it when validating the keys.
            let first_vowel = self.units.iter().position(Unit::is_vowel);
            let plain: Vec<Unit> = self
                .units
                .iter()
                .enumerate()
                .filter(|(i, u)| {
                    !(Tone::from_key(u.base).is_some() && first_vowel.is_some_and(|v| *i > v))
                })
                .map(|(_, u)| Unit::new(u.base, u.caps))
                .collect();
            let valid = validation::validate(&self.units, self.tone).is_ok()
                || validation::validate(&plain, self.tone).is_ok();
            if valid {
                self.units[pos].diacritic = Diacritic::Stroke;
                self.last = LastTransform::Stroke { target: pos };
                self.had_transform = true;
                return Some(true);
            }
        }

        None
    }

    fn try_diacritic(&mut self, lower: char, caps: bool) -> Option<bool> {
        if lower == 'w' {
            self.try_w(caps)
        } else {
            self.try_circumflex(lower, caps)
        }
    }

    fn try_circumflex(&mut self, key: char, caps: bool) -> Option<bool> {
        // Double-key revert: aa -> â, aaa -> aa. Only when the modifier is
        // pressed immediately after the transformed key.
        let prev_is_key =
            self.raw.len() >= 2 && self.raw[self.raw.len() - 2].eq_ignore_ascii_case(&key);
        if prev_is_key {
            if let LastTransform::Circumflex {
                key: last_key,
                target,
            } = self.last
            {
                if last_key == key {
                    if let Some(unit) = self.units.get_mut(target) {
                        unit.diacritic = Diacritic::None;
                    }
                    self.last = LastTransform::None;
                    self.reverted_circumflex = Some(key);
                    self.explicit_revert = true;
                    self.push_normal(key, caps);
                    return Some(true);
                }
            }
        }

        // After a revert, further copies of the same vowel are literal
        // ("aaaa" -> "aaa").
        if self.reverted_circumflex == Some(key) {
            self.push_normal(key, caps);
            return Some(true);
        }

        let syl = syllable::parse(&self.units)?;
        if !syl.has_vowel() {
            return None;
        }

        // Find the last plain vowel that can receive the circumflex.
        let target = (syl.vowel_start..syl.vowel_end)
            .rev()
            .find(|&i| self.units[i].base == key && self.units[i].diacritic == Diacritic::None)?;

        // If another vowel already carries a diacritic, append raw (#312).
        if self
            .units
            .iter()
            .enumerate()
            .any(|(i, u)| i != target && u.is_vowel() && u.diacritic != Diacritic::None)
        {
            return None;
        }

        // Simulate the result. A delayed (non-adjacent) circumflex is allowed
        // when the resulting vowel cluster is valid: "oio" -> "ôi",
        // "aua" -> "âu", "asam" -> "ấm".
        let adjacent =
            self.raw.len() >= 2 && self.raw[self.raw.len() - 2].eq_ignore_ascii_case(&key);
        let mut proposed = self.units.clone();
        proposed[target].diacritic = Diacritic::Circumflex;

        if !adjacent {
            let proposed_syl = syllable::parse(&proposed)?;
            if !vowel_matrix::is_valid_cluster(
                &proposed[proposed_syl.vowel_start..proposed_syl.vowel_end],
            ) {
                return None;
            }
        }

        // If a tone is present, the circumflex must land on the vowel that
        // currently carries the tone ("quasa" -> "quấ"). This still keeps
        // "quá" + "a" -> "quấ" rather than shifting the mark.
        if self.tone != Tone::Ngang {
            let pos = vowel_matrix::tone_position(
                &proposed[syl.vowel_start..syl.vowel_end],
                syl.has_final(),
                self.config.modern_tone,
            );
            let tone_index = syl.vowel_start + pos;
            if tone_index != target {
                return None;
            }
        }

        if validation::validate(&proposed, self.tone).is_err() {
            return None;
        }

        self.units = proposed;
        self.last = LastTransform::Circumflex { key, target };
        self.had_transform = true;
        Some(true)
    }

    fn try_w(&mut self, caps: bool) -> Option<bool> {
        // Revert a previous horn/breve transformation when `w` is pressed
        // immediately after it (`aww` -> `aw`, `uww` -> `uw`).
        let prev_is_w =
            self.raw.len() >= 2 && self.raw[self.raw.len() - 2].eq_ignore_ascii_case(&'w');
        if prev_is_w {
            match self.last.clone() {
                LastTransform::Horn { targets } => {
                    for pos in targets {
                        if let Some(unit) = self.units.get_mut(pos) {
                            if unit.diacritic == Diacritic::Horn {
                                unit.diacritic = Diacritic::None;
                            }
                        }
                    }
                    self.last = LastTransform::None;
                    self.explicit_revert = true;
                    self.push_normal('w', caps);
                    return Some(true);
                }
                LastTransform::Breve { target } => {
                    if let Some(unit) = self.units.get_mut(target) {
                        unit.diacritic = Diacritic::None;
                    }
                    self.last = LastTransform::None;
                    self.explicit_revert = true;
                    self.push_normal('w', caps);
                    return Some(true);
                }
                LastTransform::WAsVowel => {
                    self.units.pop();
                    self.last = LastTransform::None;
                    self.explicit_revert = true;
                    self.push_normal('w', caps);
                    return Some(true);
                }
                _ => {}
            }
        }

        let syl = syllable::parse(&self.units)?;
        if !syl.has_vowel() {
            return None;
        }

        let vowel_start = syl.vowel_start;
        let vowel_end = syl.vowel_end;
        let vowels = &self.units[vowel_start..vowel_end];

        // uo compound -> ươ (or uơ when there is no final). A tone key that was
        // typed while the intermediate cluster was still invalid (`buwocs`)
        // is absorbed here, then re-applied to the completed cluster.
        if let Some(rel) = vowels
            .windows(2)
            .position(|w| w[0].base == 'u' && w[1].base == 'o')
        {
            let u_pos = vowel_start + rel;
            let o_pos = u_pos + 1;

            let absorbed_tone = ((o_pos + 1)..self.units.len()).find_map(|i| {
                Tone::from_key(self.units[i].key()).map(|tone| (i, self.units[i].key(), tone))
            });
            if let Some((index, _, _)) = absorbed_tone {
                self.units.remove(index);
            }

            let has_after = o_pos + 1 < self.units.len();
            if has_after {
                self.apply_horn(u_pos);
                self.apply_horn(o_pos);
                self.last = LastTransform::Horn {
                    targets: vec![u_pos, o_pos],
                };
                self.pending_u_horn = None;
            } else {
                self.apply_horn(o_pos);
                self.last = LastTransform::Horn {
                    targets: vec![o_pos],
                };
                self.pending_u_horn = Some(u_pos);
            }

            if let Some((_, key, tone)) = absorbed_tone {
                self.tone = tone;
                self.last = LastTransform::Mark { key };
            }

            self.had_transform = true;
            return Some(true);
        }

        // o/u + w -> ơ/ư, a + w -> ă.
        let mut target: Option<usize> = None;

        // uu -> ưu (horn and tone stay on the first u: "buuw" -> "bưu").
        if target.is_none()
            && vowels.len() >= 2
            && vowels[vowels.len() - 2].base == 'u'
            && vowels[vowels.len() - 1].base == 'u'
        {
            target = Some(vowel_end - 2);
        }

        // oa -> oă (hoa + w = hoă)
        if vowels.len() >= 2
            && vowels[vowels.len() - 2].base == 'o'
            && vowels[vowels.len() - 1].base == 'a'
        {
            target = Some(vowel_end - 1);
        }

        // ua -> ưa (mua + w = mưa)
        if target.is_none()
            && vowels.len() >= 2
            && vowels[vowels.len() - 2].base == 'u'
            && vowels[vowels.len() - 1].base == 'a'
        {
            target = Some(vowel_end - 2);
        }

        if target.is_none() {
            // Prefer the last u/o (horn), then a (breve).
            target = (vowel_start..vowel_end)
                .rev()
                .find(|&i| self.units[i].base == 'u' || self.units[i].base == 'o');
        }
        if target.is_none() {
            target = (vowel_start..vowel_end)
                .rev()
                .find(|&i| self.units[i].base == 'a');
        }

        let target = target?;
        let base = self.units[target].base;
        let diacritic = match base {
            'a' => Diacritic::Breve,
            'o' | 'u' => Diacritic::Horn,
            _ => return None,
        };

        // Allow switching ô -> ơ with w.
        let mut proposed = self.units.clone();
        if proposed[target].diacritic == Diacritic::Circumflex && base == 'o' {
            proposed[target].diacritic = Diacritic::Horn;
        } else if proposed[target].diacritic == Diacritic::None {
            proposed[target].diacritic = diacritic;
        } else {
            return None;
        }

        if validation::validate(&proposed, self.tone).is_err() {
            return None;
        }

        self.units = proposed;
        self.last = if base == 'a' {
            LastTransform::Breve { target }
        } else {
            LastTransform::Horn {
                targets: vec![target],
            }
        };
        self.pending_u_horn = None;
        self.had_transform = true;
        Some(true)
    }

    fn apply_horn(&mut self, pos: usize) {
        if let Some(unit) = self.units.get_mut(pos) {
            match unit.base {
                'o' | 'u' => unit.diacritic = Diacritic::Horn,
                'a' => unit.diacritic = Diacritic::Breve,
                _ => {}
            }
        }
    }

    fn try_mark(&mut self, key: char, tone: Tone) -> Option<bool> {
        // Double-key revert: ss -> as, ff -> of. Every tone key behaves the
        // same: the second press cancels the mark and stays as one literal
        // letter. Whether the raw keys win at the boundary is decided by
        // `restore_priority` (e.g. `off ` -> `off` when English wins).
        let prev_is_key =
            self.raw.len() >= 2 && self.raw[self.raw.len() - 2].eq_ignore_ascii_case(&key);
        if prev_is_key {
            if let LastTransform::Mark { key: last_key } = self.last {
                if last_key == key {
                    self.tone = Tone::Ngang;
                    self.last = LastTransform::None;
                    self.tone_mid_word = false;
                    self.explicit_revert = true;
                    let caps = self
                        .raw
                        .last()
                        .map(|c| c.is_ascii_uppercase())
                        .unwrap_or(false);
                    self.push_normal(key, caps);
                    return Some(true);
                }
            }
        }

        let result = validation::validate(&self.units, tone);
        match result {
            Ok(_) => {
                self.tone = tone;
                self.last = LastTransform::Mark { key };
                self.had_transform = true;
                Some(true)
            }
            Err(ValidationError::InvalidTone) | Err(ValidationError::InvalidFinal) => None,
            Err(_) => None,
        }
    }

    fn try_remove(&mut self) -> Option<bool> {
        if self.tone != Tone::Ngang {
            self.tone = Tone::Ngang;
            self.last = LastTransform::None;
            self.tone_mid_word = false;
            self.explicit_revert = true;
            return Some(true);
        }
        if let Some(pos) = self
            .units
            .iter()
            .rposition(|u| u.diacritic != Diacritic::None)
        {
            // Keep the stroke on d: z removes vowel marks only.
            if self.units[pos].base == 'd' {
                return None;
            }
            self.units[pos].diacritic = Diacritic::None;
            self.last = LastTransform::None;
            self.explicit_revert = true;
            return Some(true);
        }
        None
    }

    fn try_w_vowel(&mut self, caps: bool) -> Option<bool> {
        if self.last == LastTransform::WAsVowel {
            self.units.pop();
            self.last = LastTransform::None;
            self.explicit_revert = true;
            self.push_normal('w', caps);
            return Some(true);
        }

        let mut proposed = self.units.clone();
        proposed.push(Unit::with_diacritic('u', caps, Diacritic::Horn));
        if validation::validate(&proposed, self.tone).is_err() {
            return None;
        }
        self.units = proposed;
        self.last = LastTransform::WAsVowel;
        self.had_transform = true;
        Some(true)
    }

    fn push_normal(&mut self, lower: char, caps: bool) {
        // A pending u-horn (from `huow`) is completed by a following final
        // consonant (`huowng` -> `hương`) or by a vowel that makes the full
        // `ươi` cluster valid (`nguowi` -> `ngươi`).
        if let Some(pos) = self.pending_u_horn {
            if !is_vowel(lower) {
                self.pending_u_horn = None;
                self.apply_horn(pos);
            } else {
                let mut proposed = self.units.clone();
                if let Some(unit) = proposed.get_mut(pos) {
                    if unit.base == 'u' {
                        unit.diacritic = Diacritic::Horn;
                    }
                }
                proposed.push(Unit::new(lower, caps));
                let completes_cluster = syllable::parse(&proposed)
                    .map(|syl| {
                        vowel_matrix::is_valid_cluster(&proposed[syl.vowel_start..syl.vowel_end])
                    })
                    .unwrap_or(false);
                if completes_cluster {
                    self.units = proposed;
                    self.pending_u_horn = None;
                    self.last = LastTransform::None;
                    return;
                }
            }
        }

        self.units.push(Unit::new(lower, caps));
        self.last = LastTransform::None;
        if self.reverted_circumflex != Some(lower) {
            self.reverted_circumflex = None;
        }
    }
}

/// Produce a replacement Step from an old and new rendering.
fn diff_replace(old: &str, new: &str, consumed: bool) -> Step {
    let old_chars: Vec<char> = old.chars().collect();
    let new_chars: Vec<char> = new.chars().collect();
    let mut prefix = 0;
    while prefix < old_chars.len()
        && prefix < new_chars.len()
        && old_chars[prefix] == new_chars[prefix]
    {
        prefix += 1;
    }
    let backspace = old_chars.len() - prefix;
    let text: String = new_chars[prefix..].iter().collect();
    Step {
        consumed,
        backspace,
        text,
        boundary: false,
    }
}

/// Convenience: type a whole string (tests and CLI).
pub fn type_word(engine: &mut Engine, input: &str) -> String {
    for c in input.chars() {
        engine.type_char(c);
    }
    engine.render()
}
