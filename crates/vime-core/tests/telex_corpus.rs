//! Regression corpus: every Vietnamese Telex spelling in the GoNhanh pair list
//! must render exactly as documented.
//!
//! The list uses the old tone-placement style (`hòa`, `thúy`), so the engine is
//! configured accordingly.

use vime_core::{Engine, EngineConfig};

const PAIRS: &str = include_str!("data/vietnamese_telex_pairs.txt");

#[test]
fn renders_go_nhanh_telex_corpus() {
    let mut config = EngineConfig::default();
    config.modern_tone = false;

    let mut checked = 0usize;
    let mut mismatch_count = 0usize;
    let mut mismatches = Vec::new();

    for (line_no, line) in PAIRS.lines().enumerate() {
        let Some((input, expected)) = line.split_once('\t') else {
            continue;
        };
        // Skip the header and any VNI/numeric rows.
        if input.is_empty() || !input.chars().all(|c| c.is_ascii_alphabetic()) {
            continue;
        }

        let mut engine = Engine::new(config.clone());
        for c in input.chars() {
            engine.type_char(c);
        }
        let got = engine.render();
        checked += 1;

        if got != expected {
            mismatch_count += 1;
            if mismatches.len() < 20 {
                mismatches.push(format!(
                    "line {}: {input:?} -> {got:?} (want {expected:?})",
                    line_no + 1
                ));
            }
        }
    }

    assert_eq!(checked, 30_336, "unexpected number of corpus entries");
    assert!(
        mismatch_count == 0,
        "{mismatch_count} Telex spellings did not match (showing {}):\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
}
