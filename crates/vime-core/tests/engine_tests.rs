//! Behavioural tests for the Telex engine.
//!
//! The tests drive the engine exactly like the platform layer does: apply the
//! returned [`Step`] to a simulated text field.

use vime_core::{Engine, EngineConfig, Step};

/// A minimal simulated text field.
struct Screen {
    text: String,
    engine: Engine,
}

impl Screen {
    fn new(config: EngineConfig) -> Self {
        Self {
            text: String::new(),
            engine: Engine::new(config),
        }
    }

    fn apply(&mut self, step: Step) {
        for _ in 0..step.backspace {
            self.text.pop();
        }
        self.text.push_str(&step.text);
    }

    fn type_str(&mut self, input: &str) -> &mut Self {
        for c in input.chars() {
            let step = if c.is_ascii_alphabetic() {
                self.engine.type_char(c)
            } else {
                // Word boundary: replacement first, then the literal key.
                let step = self.engine.boundary();
                self.apply(step);
                self.text.push(c);
                continue;
            };
            self.apply(step);
        }
        self
    }

    fn backspace(&mut self) -> &mut Self {
        let step = self.engine.backspace();
        self.apply(step);
        self
    }

    fn escape(&mut self) -> &mut Self {
        let step = self.engine.undo_word();
        self.apply(step);
        self
    }
}

fn typer(input: &str) -> String {
    let mut s = Screen::new(EngineConfig::default());
    s.type_str(input);
    s.text
}

fn typer_old(input: &str) -> String {
    let mut cfg = EngineConfig::default();
    cfg.modern_tone = false;
    let mut s = Screen::new(cfg);
    s.type_str(input);
    s.text
}

fn typer_restore_priority(input: &str) -> String {
    let mut cfg = EngineConfig::default();
    cfg.restore_priority = true;
    let mut s = Screen::new(cfg);
    s.type_str(input);
    s.text
}

// ---------------------------------------------------------------------------
// Basic Telex
// ---------------------------------------------------------------------------

#[test]
fn basic_words() {
    assert_eq!(typer("vieejt"), "việt");
    assert_eq!(typer("tieengs"), "tiếng");
    assert_eq!(typer("dduwowcj"), "được");
    assert_eq!(typer("nguyeenx"), "nguyễn");
    assert_eq!(typer("hoaf"), "hoà");
    assert_eq!(typer("thuys"), "thuý");
    assert_eq!(typer("muaf"), "mùa");
    assert_eq!(typer("quaf"), "quà");
    assert_eq!(typer("dduwowngf"), "đường");
    assert_eq!(typer("huowng"), "hương");
    assert_eq!(typer("duowcj"), "dược");
    assert_eq!(typer("huow"), "huơ");
    assert_eq!(typer("awn"), "ăn");
    assert_eq!(typer("ow"), "ơ");
    assert_eq!(typer("uw"), "ư");
    assert_eq!(typer("dd"), "đ");
    assert_eq!(typer("w"), "ư");
}

#[test]
fn old_tone_style() {
    assert_eq!(typer_old("hoaf"), "hòa");
    assert_eq!(typer_old("thuys"), "thúy");
    assert_eq!(typer_old("hoef"), "hòe");
    // A final consonant forces the mark onto the second vowel in both styles.
    assert_eq!(typer_old("hoanf"), "hoàn");
    assert_eq!(typer("hoanf"), "hoàn");
    assert_eq!(typer_old("hoas"), "hóa");
}

#[test]
fn tone_position_rules() {
    assert_eq!(typer("masi"), "mái"); // typing the final i after the mark
    assert_eq!(typer("mias"), "mía");
    assert_eq!(typer("cuar"), "của");
    assert_eq!(typer("quar"), "quả");
    assert_eq!(typer("chuaw"), "chưa");
    assert_eq!(typer("chuaarn"), "chuẩn");
    assert_eq!(typer("truowngf"), "trường");
    assert_eq!(typer("nguowif"), "người");
    assert_eq!(typer("hieeur"), "hiểu");
    assert_eq!(typer("tuyeetj"), "tuyệt");
}

#[test]
fn more_real_words() {
    assert_eq!(typer("thuowng"), "thương");
    assert_eq!(typer("chuowng"), "chương");
    assert_eq!(typer("quyeen"), "quyên");
    assert_eq!(typer("quyeenr"), "quyển");
    assert_eq!(typer("chuyeenj"), "chuyện");
    assert_eq!(typer("giuwax"), "giữa");
    assert_eq!(typer("nghieengs"), "nghiếng");
    assert_eq!(typer("nghieemj"), "nghiệm");
    assert_eq!(typer("gias"), "giá");
    assert_eq!(typer("gins"), "gín");
    assert_eq!(typer("quys"), "quý");
    assert_eq!(typer("tooi"), "tôi");
    assert_eq!(typer("toois"), "tối");
    assert_eq!(typer("toans"), "toán");
    assert_eq!(typer("tieens"), "tiến");
    assert_eq!(typer("hoawcj"), "hoặc");
    assert_eq!(typer("hoef"), "hoè");
}

#[test]
fn uppercase_and_mixed_case() {
    assert_eq!(typer("Vieejt"), "Việt");
    assert_eq!(typer("VIEEJT"), "VIỆT");
    assert_eq!(typer("Dduwowcj"), "Được");
    assert_eq!(typer("DDUWOWCJ"), "ĐƯỢC");
}

#[test]
fn double_key_revert() {
    assert_eq!(typer("aaa"), "aa");
    assert_eq!(typer("aaaa"), "aaa");
    assert_eq!(typer("ass"), "as");
    // The double f collapses to a single literal f, like every other tone
    // key; `off` is restored at the boundary (see the boundary tests).
    assert_eq!(typer("off"), "of");
    assert_eq!(typer("offline"), "ofline");
    assert_eq!(typer("dod"), "đo");
    assert_eq!(typer("dodd"), "dod");
    assert_eq!(typer("aww"), "aw");
    assert_eq!(typer("ww"), "w");
}

#[test]
fn escape_restores_the_raw_keys() {
    // The first Esc undoes the whole word back to its raw keystrokes.
    let mut s = Screen::new(EngineConfig::default());
    s.type_str("vieejt");
    assert_eq!(s.text, "việt");
    s.escape();
    assert_eq!(s.text, "vieejt");
    // The word is finished: what follows starts a fresh word.
    s.type_str(" tooi");
    assert_eq!(s.text, "vieejt tôi");
}

#[test]
fn escape_is_a_noop_without_transformations() {
    // A plain English word renders exactly as typed, so Esc has nothing to
    // undo and the platform may hand the key to the application.
    let mut s = Screen::new(EngineConfig::default());
    s.type_str("hello");
    s.escape();
    assert_eq!(s.text, "hello");
}

#[test]
fn escape_undo_works_for_tone_only_and_macros() {
    // Tone-only words are undone as well.
    let mut s = Screen::new(EngineConfig::default());
    s.type_str("caf");
    assert_eq!(s.text, "cà");
    s.escape();
    assert_eq!(s.text, "caf");

    // So are multi-transform words.
    let mut s = Screen::new(EngineConfig::default());
    s.type_str("dduwowcj");
    assert_eq!(s.text, "được");
    s.escape();
    assert_eq!(s.text, "dduwowcj");
}

#[test]
fn explicit_revert_survives_the_boundary() {
    // A double key cancels the mark; the correction wins when it forms a word.
    assert_eq!(typer("hiss "), "his ");
    assert_eq!(typer("ass "), "as ");
    assert_eq!(typer("dodd "), "dod ");
    assert_eq!(typer("aww "), "aw ");
    assert_eq!(typer("aaa "), "aa ");

    // The double f collapses too: pressing f again to remove the huyền keeps
    // a single literal f (`of`), and a third f types the literal pair (`off`).
    assert_eq!(typer("off "), "of ");
    assert_eq!(typer("offf "), "off ");

    // Doubled-letter English words still restore when the correction alone
    // would not be a word.
    assert_eq!(typer("miss "), "miss ");
    assert_eq!(typer("less "), "less ");
    assert_eq!(typer("offline "), "offline ");
    assert_eq!(typer("coffee "), "coffee ");
}

#[test]
fn restore_priority_returns_raw_english_at_the_boundary() {
    // With restore priority, raw keys that form an English word beat the
    // double-tap correction: `hiss` stays `hiss`.
    assert_eq!(typer_restore_priority("hiss "), "hiss ");
    assert_eq!(typer_restore_priority("ass "), "ass ");
    assert_eq!(typer_restore_priority("miss "), "miss ");
    assert_eq!(typer_restore_priority("off "), "off ");

    // Corrections on Vietnamese words are untouched (`bán` + `s` -> `bans`).
    assert_eq!(typer_restore_priority("banss "), "bans ");
    assert_eq!(typer_restore_priority("dodd "), "dod ");
    assert_eq!(typer_restore_priority("aww "), "aw ");
    assert_eq!(typer_restore_priority("aaa "), "aa ");

    // The default config keeps the current undo-priority behaviour.
    assert_eq!(typer("hiss "), "his ");
}

#[test]
fn stop_finals_only_take_sac_or_nang() {
    assert_eq!(typer("mats"), "mát");
    assert_eq!(typer("mawtj"), "mặt");
    // huyền/hỏi/ngã are not allowed on stop finals, so the key stays literal.
    assert_eq!(typer("matf"), "matf");
    assert_eq!(typer("matr"), "matr");
    assert_eq!(typer("matx"), "matx");
}

#[test]
fn invalid_spelling_is_left_alone() {
    assert_eq!(typer("ce"), "ce");
    assert_eq!(typer("ka"), "ka");
    assert_eq!(typer("qa"), "qa");
    assert_eq!(typer("nghe"), "nghe");
    assert_eq!(typer("nghi"), "nghi");
}

// ---------------------------------------------------------------------------
// Backspace replay
// ---------------------------------------------------------------------------

#[test]
fn backspace_replays_raw_keys() {
    let mut s = Screen::new(EngineConfig::default());
    s.type_str("vieejt");
    assert_eq!(s.text, "việt");

    // Remove the final `t`; the tone moves onto the now-open syllable.
    s.backspace();
    assert_eq!(s.text, "việ");

    s.backspace(); // remove `j` (tone)
    assert_eq!(s.text, "viê");

    s.backspace(); // remove `e` (circumflex)
    assert_eq!(s.text, "vie");

    s.backspace();
    assert_eq!(s.text, "vi");
}

#[test]
fn backspace_across_diacritic_and_tone() {
    let mut s = Screen::new(EngineConfig::default());
    s.type_str("dduwowcj");
    assert_eq!(s.text, "được");

    s.backspace();
    assert_eq!(s.text, "đươc");

    s.backspace();
    assert_eq!(s.text, "đươ");

    s.backspace();
    assert_eq!(s.text, "đưo");

    s.backspace();
    assert_eq!(s.text, "đư");
}

// ---------------------------------------------------------------------------
// Buffer limit
// ---------------------------------------------------------------------------

#[test]
fn long_runs_stop_being_a_word() {
    use vime_core::constants::MAX_WORD_CHARS;

    let mut engine = Engine::new(EngineConfig::default());

    // Every letter is inserted literally, one at a time, until the buffer is
    // full. (The engine reports the letter in `text` and the platform passes
    // the key through, so nothing is duplicated.)
    for _ in 0..MAX_WORD_CHARS {
        let step = engine.type_char('b');
        assert!(!step.consumed);
        assert_eq!(step.text, "b");
    }
    assert!(engine.has_content());

    // One key past the limit: the word is abandoned, the text already on screen
    // stays, and the key goes straight to the application.
    let step = engine.type_char('b');
    assert!(!step.consumed);
    assert!(step.is_noop());
    assert!(!engine.has_content());

    // The next key starts a fresh word.
    let step = engine.type_char('a');
    assert_eq!(step.text, "a");
    assert!(engine.has_content());
}

// ---------------------------------------------------------------------------
// English auto-restore at word boundaries
// ---------------------------------------------------------------------------

#[test]
fn stroke_abbreviations_survive_the_boundary() {
    // `đ` + consonant shorthands are deliberate abbreviations: `đc` (được),
    // `đt` (điện thoại), `đg` (đang). They are not valid syllables, but they
    // must not be reverted to the raw `dd...` keys at the word boundary.
    assert_eq!(typer("ddc "), "đc ");
    assert_eq!(typer("ddt "), "đt ");
    assert_eq!(typer("ddg "), "đg ");
    assert_eq!(typer("DDC "), "ĐC ");
    assert_eq!(typer("dd "), "đ ");

    // English words that contain `dd` never take the stroke, so they are
    // unaffected by the rule.
    assert_eq!(typer("add "), "add ");
}

#[test]
fn english_is_restored_on_boundary() {
    for word in [
        "text", "expect", "water", "window", "their", "pair", "raw", "fix", "risk", "disk",
        "looks", "things", "of", "if", "see", "offline", "search", "you", "user", "metric",
        "claus", "coffee", "there", "here", "mere",
    ] {
        let out = typer(&format!("{word} "));
        assert_eq!(out, format!("{word} "), "word {word:?} was not restored");
    }
}

#[test]
fn unknown_english_words_are_restored_too() {
    // None of these are in the embedded English dictionary. Validation alone
    // decides that the rendering is not a Vietnamese syllable, so the raw keys
    // win (`texted` -> `tẽted` would otherwise stay on screen).
    assert_eq!(typer("extras "), "extras ");
    assert_eq!(typer("texted "), "texted ");
    assert_eq!(typer("serde "), "serde ");
    assert_eq!(typer("wayland "), "wayland ");
    assert_eq!(typer("worktrees "), "worktrees ");
    assert_eq!(typer("serializer "), "serializer ");
}

#[test]
fn tone_key_in_the_middle_is_english() {
    // `there` / `here`: the `r` key is followed by a vowel, so it was an
    // English letter, not a tone mark.
    assert_eq!(typer("there "), "there ");
    assert_eq!(typer("here "), "here ");

    // The `r` of `theer` is the final key: a real tone mark.
    assert_eq!(typer("theer "), "thể ");

    // Vietnamese alternative ordering is still a Vietnamese word.
    assert_eq!(typer("masi "), "mái ");
}

#[test]
fn clear_vietnamese_is_not_restored() {
    assert_eq!(typer("bans "), "bán ");
    assert_eq!(typer("as "), "á ");
    assert_eq!(typer("this "), "thí ");
    assert_eq!(typer("bee "), "bê ");
    assert_eq!(typer("ddawks "), "đắk ");
    assert_eq!(typer("lawks "), "lắk ");
    assert_eq!(typer("buks "), "búk ");
    assert_eq!(typer("vieejt "), "việt ");
}

#[test]
fn trailing_w_modifier_is_not_restored() {
    // `w` as the last key still forms a Vietnamese word; auto-restore must not
    // undo it when the word boundary arrives.
    assert_eq!(typer("chuaw "), "chưa ");
    assert_eq!(typer("chuw "), "chư ");
    assert_eq!(typer("muaw "), "mưa ");
    assert_eq!(typer("thuaw "), "thưa ");
    assert_eq!(typer("xuaw "), "xưa ");
    assert_eq!(typer("nguaw "), "ngưa ");
}

#[test]
fn auto_restore_can_be_disabled() {
    let mut cfg = EngineConfig::default();
    cfg.auto_restore = false;
    let mut s = Screen::new(cfg);
    s.type_str("text ");
    assert_eq!(s.text, "tẽt ");
}

// ---------------------------------------------------------------------------
// Macros
// ---------------------------------------------------------------------------

#[test]
fn word_boundary_macros() {
    assert_eq!(typer("vn "), "Việt Nam ");
    assert_eq!(typer("VN "), "VIỆT NAM ");
    assert_eq!(typer("Vn "), "Việt Nam ");
    assert_eq!(typer("hcm "), "Hồ Chí Minh ");
    assert_eq!(typer("dc "), "được ");
}

#[test]
fn immediate_macros() {
    let mut cfg = EngineConfig::default();
    cfg.shortcuts = vec![vime_core::Shortcut {
        trigger: "ko".into(),
        replacement: "không".into(),
        condition: vime_core::MacroCondition::Immediate,
        case_mode: vime_core::CaseMode::MatchCase,
        enabled: true,
    }];
    let mut s = Screen::new(cfg);
    s.type_str("ko");
    assert_eq!(s.text, "không");
}

#[test]
fn disabled_macro_is_ignored() {
    let mut cfg = EngineConfig::default();
    cfg.shortcuts = vec![vime_core::Shortcut {
        trigger: "vn".into(),
        replacement: "Việt Nam".into(),
        condition: vime_core::MacroCondition::OnWordBoundary,
        case_mode: vime_core::CaseMode::MatchCase,
        enabled: false,
    }];
    let mut s = Screen::new(cfg);
    s.type_str("vn ");
    assert_eq!(s.text, "vn ");
}

// ---------------------------------------------------------------------------
// Focus loss / navigation
// ---------------------------------------------------------------------------

#[test]
fn cancel_word_does_not_touch_the_screen() {
    let mut s = Screen::new(EngineConfig::default());
    s.type_str("vieej");
    let before = s.text.clone();
    s.engine.cancel_word();
    // The already-inserted text stays; the next word starts fresh.
    assert_eq!(s.text, before);
    s.type_str("t");
    assert_eq!(s.text, format!("{before}t"));
}
