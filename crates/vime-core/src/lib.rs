//! Vime core: a pure-Rust Vietnamese Telex engine.
//!
//! The crate is platform independent. It turns a stream of key presses into
//! [`Step`]s describing how the text in front of the caret should be edited.
//!
//! ```no_run
//! use vime_core::{Engine, EngineConfig};
//!
//! let mut engine = Engine::new(EngineConfig::default());
//! for c in "vieejt".chars() {
//!     let step = engine.type_char(c);
//!     // Apply `step.backspace` deletions, then insert `step.text`.
//!     let _ = step;
//! }
//! assert_eq!(engine.render(), "việt");
//! ```

pub mod buffer;
pub mod constants;
pub mod dictionary;
pub mod engine;
pub mod restore;
pub mod shortcut;
pub mod syllable;
pub mod validation;
pub mod vowel_matrix;

pub use buffer::{Diacritic, Tone, Unit};
pub use engine::{type_word, Engine, EngineConfig, Step};
pub use shortcut::{CaseMode, MacroCondition, Shortcut};
