# Data sources

This directory holds the inputs for `generate.mjs`, which regenerates the
embedded data files of `vime-core`:

- `../src/data/vietnamese_words.txt` — Vietnamese syllable dictionary used by
  the English auto-restore gate
- `../src/data/english_words.txt` — English word list used by the same gate
- `../tests/data/vietnamese_telex_pairs.txt` — Telex regression corpus

Regenerate from the repository root:

```bash
node crates/vime-core/data-src/generate.mjs
```

After regenerating, paste the printed corpus count into the
`assert_eq!(checked, ...)` line of `crates/vime-core/tests/telex_corpus.rs`.

## Inputs

- `vi-dict.txt` — Vietnamese word/phrase list, compiled by hand from online
  Vietnamese dictionaries. Phrases are split into single syllables; only
  syllables the engine can parse and render are kept.
- `english-words.{10,20,35,40}` and `american-words.{10,20,35,40}` — SCOWL
  word-list level increments (Spell Checker Oriented Word Lists, Kevin
  Atkinson). Merging levels 10–40 yields the common-word set; see
  `THIRD_PARTY_NOTICES.md` in the repository root for the license notice.

## Corpus generation

The Telex encoder in `generate.mjs` is written independently of the engine and
acts as the oracle for the regression corpus: for every syllable it emits a
canonical spelling plus systematic variants (tone key after the final
consonant, tone key inside the diacritic key sequence). The corpus uses the
traditional tone placement (`hòa`, `thúy`), matching the `modern_tone = false`
configuration forced by the corpus test.
