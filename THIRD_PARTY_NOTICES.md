# Third-party notices

Vime's Rust source code is licensed under the MIT License (see `LICENSE`).

## GoNhanh

The following data files are copied/derived from the
[GoNhanh](https://github.com/khaphanspace/gonhanh.org) project:

- `crates/vime-core/src/data/english_words.txt`
  (from `core/src/data/english_dict_merged.txt`)
- `crates/vime-core/src/data/vietnamese_words.txt`
  (from `core/src/data/dictionaries/vi.dic`)
- `crates/vime-core/src/data/keep_words.txt`
  (from `core/src/data/dictionaries/keep.dic`)
- `crates/vime-core/tests/data/vietnamese_telex_pairs.txt`
  (from `core/tests/data/vietnamese_telex_pairs.txt`), used as a
  Telex regression corpus

GoNhanh is distributed under the BSD 3-Clause License:

```
BSD 3-Clause License

Copyright (c) 2025, Gõ Nhanh Contributors

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its
   contributors may be used to endorse or promote products derived from
   this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

The English word list is ultimately based on the Google Web Trillion Word
Corpus (Linguistic Data Consortium), with cleanup by Peter Norvig and
Josh Kaufman (`first20hours/google-10000-english`). The Vietnamese word list is
based on community-maintained Vietnamese dictionaries.

## Slint

The GUI uses [Slint](https://slint.dev/), licensed under GPL-3.0-only or
Royalty-free 2.0 (or a commercial license), at the user's choice.
