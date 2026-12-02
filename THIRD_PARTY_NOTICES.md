# Third-party notices

Vime's Rust source code is licensed under the MIT License (see `LICENSE`).

## SCOWL

The English word list `crates/vime-core/src/data/english_words.txt` is derived
from the SCOWL word lists (Spell Checker Oriented Word Lists, levels 10–40),
plus a small hand-picked supplement of modern slang (`dod`, `afk`, `ofc`,
`rawr`, `aw`, `ew`, `er`, `ur`, `aa`). The SCOWL source lists are kept in
`crates/vime-core/data-src/`.

The collective work is Copyright 2000-2016 by Kevin Atkinson as well as any of
the copyrights mentioned below:

  Copyright 2000-2016 by Kevin Atkinson

  Permission to use, copy, modify, distribute and sell these word
  lists, the associated scripts, the output created from the scripts,
  and its documentation for any purpose is hereby granted without fee,
  provided that the above copyright notice appears in all copies and
  that both that copyright notice and this permission notice appear in
  supporting documentation. Kevin Atkinson makes no representations
  about the suitability of this array for any purpose. It is provided
  "as is" without express or implied warranty.

The SCOWL lists themselves aggregate public-domain sources, including the
Moby (TM) Words II package by Grady Ward and Brian Kelk's "UK English
Wordlist with Frequency Classification", plus the 12Dicts package by Alan
Beale. See `crates/vime-core/data-src/` and the upstream SCOWL copyright file
for the full list of sources and credits.

## Slint

The GUI uses [Slint](https://slint.dev/), licensed under GPL-3.0-only or
Royalty-free 2.0 (or a commercial license), at the user's choice.
