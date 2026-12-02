// Generator for vime-core data: the Vietnamese syllable dictionary, the
// English word list and the Telex regression corpus.
//
// Inputs (all in this directory):
//   vi-dict.txt              Vietnamese word/phrase list (compiled by hand
//                            from online Vietnamese dictionaries)
//   english-words.{10,20,35,40}     SCOWL English word lists (level increments)
//   american-words.{10,20,35,40}    SCOWL American English word lists
//
// Run from the repository root:
//   node crates/vime-core/data-src/generate.mjs
//
// The Telex encoder in this script is written independently of the engine on
// purpose: it is the oracle for the regression corpus.
//
// The corpus uses the traditional tone placement (`hòa`/`thúy`), which the
// corpus test also forces via `modern_tone = false`. The dictionary contains
// both tone placements; the modern one is the engine default.

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const DATA = HERE;
const REPO = path.resolve(HERE, '..', '..', '..');

// ---------------------------------------------------------------------------
// Vietnamese syllable model
// ---------------------------------------------------------------------------

const RENDERED_CLUSTERS = [
  'a', 'ă', 'â', 'e', 'ê', 'i', 'o', 'ô', 'ơ', 'u', 'ư', 'y',
  'ai', 'ao', 'au', 'ay', 'âu', 'ây', 'eo', 'êu', 'ia', 'iê', 'iu', 'oa', 'oă', 'oe', 'oi', 'ôi',
  'ơi', 'ua', 'uâ', 'uê', 'ui', 'uô', 'uy', 'ưa', 'ưi', 'ươ', 'ưu', 'uơ', 'yê',
  'iêu', 'yêu', 'oai', 'oay', 'oeo', 'uây', 'uôi', 'uya', 'ươi', 'ươu', 'uyê', 'uyu', 'uêu',
  'oao',
];

const INITIALS_2 = ['ch', 'gh', 'gi', 'kh', 'kr', 'ng', 'nh', 'ph', 'qu', 'th', 'tr'];
const INITIALS_3 = ['ngh'];
const INITIALS_1 = ['b', 'c', 'd', 'g', 'h', 'k', 'l', 'm', 'n', 'p', 'q', 'r', 's', 't', 'v', 'x'];
const FINALS_1 = ['c', 'k', 'm', 'n', 'p', 't'];
const FINALS_2 = ['ch', 'ng', 'nh'];

const TONE_CHARS = {
  '\u0301': 's', // sắc
  '\u0300': 'f', // huyền
  '\u0309': 'r', // hỏi
  '\u0303': 'x', // ngã
  '\u0323': 'j', // nặng
};

const HORN = '\u031b';

// vowel glyph -> Telex keys
const VOWEL_TELEX = {
  a: 'a', '\u0103': 'aw', '\u00e2': 'aa',
  e: 'e', '\u00ea': 'ee',
  i: 'i',
  o: 'o', '\u00f4': 'oo', '\u01a1': 'ow',
  u: 'u', '\u01b0': 'uw',
  y: 'y',
};

const TONE_TELEX = { s: 's', f: 'f', r: 'r', x: 'x', j: 'j' };

const isVowelBase = (c) => 'aeiouy'.includes(c);

// Parse a syllable string into { initial, units: [{glyph, telex}], final, tone }.
// Returns null when the string is not a well-formed syllable.
function parseSyllable(str) {
  const nfd = str.normalize('NFD');
  const units = []; // { base, diac: '' | 'breve' | 'circum' | 'horn' | 'stroke' }
  let tone = '';
  let cur = null;
  for (const ch of nfd) {
    if (TONE_CHARS[ch]) {
      if (tone) return null; // two tone marks
      tone = TONE_CHARS[ch];
      continue;
    }
    if (ch === '\u0306') { cur.diac = 'breve'; continue; }
    if (ch === '\u0302') { cur.diac = 'circum'; continue; }
    if (ch === HORN) {
      if (cur && (cur.base === 'o' || cur.base === 'u')) { cur.diac = 'horn'; continue; }
      return null;
    }
    if (ch === '\u0111') { // đ (not decomposed by NFD)
      units.push({ base: 'd', diac: 'stroke' });
      cur = units[units.length - 1];
      continue;
    }
    if (ch >= 'a' && ch <= 'z') {
      units.push({ base: ch, diac: '' });
      cur = units[units.length - 1];
      continue;
    }
    return null; // anything else is not a syllable
  }
  if (units.length === 0) return null;

  const glyph = (u) => {
    const base = { a: 'a', e: 'e', i: 'i', o: 'o', u: 'u', y: 'y', d: u.diac === 'stroke' ? '\u0111' : 'd' }[u.base];
    switch (u.diac) {
      case 'breve': return '\u0103';
      case 'circum': return { a: '\u00e2', e: '\u00ea', o: '\u00f4' }[u.base];
      case 'horn': return { o: '\u01a1', u: '\u01b0' }[u.base];
      default: return base;
    }
  };

  const glyphs = units.map(glyph);

  // split initial / vowel cluster / final
  const firstVowelIdx = units.findIndex((u) => isVowelBase(u.base));
  if (firstVowelIdx === -1) return null;

  let initialUnits = units.slice(0, firstVowelIdx);
  const restUnits = units.slice(firstVowelIdx);
  if (initialUnits.some((u) => u.diac === 'stroke' && u !== initialUnits[initialUnits.length - 1])) return null;

  const initials = initialUnits.map((u, i) => (u.diac === 'stroke' ? '\u0111' : u.base)).join('');
  let initial = initials;

  // greedy consonant matching with back-off
  const pickInitial = () => {
    for (let len = 3; len >= 1; len--) {
      if (initial.length < len) continue;
      const cand = initial.slice(0, len);
      const norm = cand.replace(/\u0111/g, 'd');
      const rest = glyphs.slice(len).join('');
      if (norm === 'ngh' && !/^[ei\u00ea]/.test(rest)) continue; // ngh only before e/ê/i
      if (norm === 'tr' && rest.startsWith('ươi')) continue; // "tươi", not "trươi"
      if (INITIALS_2.includes(norm) || INITIALS_3.includes(norm)) return { cand, cut: len };
      if (len === 1 && INITIALS_1.includes(norm)) return { cand, cut: len };
    }
    return null;
  };

  const picked = pickInitial();
  if (picked) {
    initial = picked.cand;
    initialUnits = units.slice(0, picked.cut);
  } else {
    initial = '';
  }
  // units after initial up to first final consonant
  const afterInitial = units.slice(initial.length);
  let clusterEnd = afterInitial.length;
  for (let i = 0; i < afterInitial.length; i++) {
    if (!isVowelBase(afterInitial[i].base)) { clusterEnd = i; break; }
  }
  let clusterUnits = afterInitial.slice(0, clusterEnd);
  // `gi` and `qu` are consonant initials (like the engine treats them), so the
  // following vowel belongs to the cluster only when the remainder still forms
  // a valid cluster.
  const fold = (two, firstBase) => {
    if (initial !== two[0] || clusterUnits.length < 2) return false;
    const u0 = clusterUnits[0];
    if (u0.base !== firstBase || u0.diac !== '') return false;
    const rest = clusterUnits.slice(1);
    if (!rest.every((u) => isVowelBase(u.base))) return false;
    const restCluster = rest.map(glyph).join('');
    if (!RENDERED_CLUSTERS.includes(restCluster)) return false;
    return true;
  };
  let folded = 0;
  if (fold('gi', 'i')) { initial = 'gi'; clusterUnits = clusterUnits.slice(1); folded = 1; }
  else if (fold('qu', 'u')) { initial = 'qu'; clusterUnits = clusterUnits.slice(1); folded = 1; }
  // before e/ê/i/y the initial must be `ngh`, not `ng` (the engine rejects ng+e/i)
  if (initial === 'ng' && /^[e\u00eaiy]/.test(clusterUnits.map(glyph).join(''))) return null;
  // vi-dict writes the ươ cluster sometimes as `uơ` (horn only on o); whenever a
  // final consonant follows, the engine renders the horn on u as well.
  const nextAfterCluster = afterInitial[clusterUnits.length + folded];
  if (clusterUnits.length === 2
    && clusterUnits[0].base === 'u' && clusterUnits[0].diac === ''
    && clusterUnits[1].diac === 'horn'
    && nextAfterCluster && !isVowelBase(nextAfterCluster.base)) {
    clusterUnits[0].diac = 'horn';
  }
  const clusterEndAdj = clusterUnits.length;
  const finalUnits = afterInitial.slice(clusterEndAdj + folded);
  const finalStr = finalUnits.map((u) => (u.diac === 'stroke' ? '\u0111' : u.base)).join('');
  if (finalStr && !FINALS_1.includes(finalStr) && !FINALS_2.includes(finalStr)) return null;
  if (finalUnits.some((u) => u.diac !== '')) return null;
  if (finalStr && finalStr[0] !== 'n' && finalStr.length === 2 && !['ch', 'nh', 'ng'].includes(finalStr)) return null;

  const cluster = clusterUnits.map(glyph).join('');
  if (!RENDERED_CLUSTERS.includes(cluster)) return null;
  if (initial.replace(/\u0111/g, 'd') && !INITIALS_1.includes(initial.replace(/\u0111/g, 'd')) && !INITIALS_2.includes(initial.replace(/\u0111/g, 'd')) && !INITIALS_3.includes(initial.replace(/\u0111/g, 'd'))) return null;

  const clusterTelex = clusterUnits.map((u) => {
    const g = glyph(u);
    if (u.diac === 'stroke') return 'dd'; // shouldn't happen inside cluster
    return VOWEL_TELEX[g] ?? null;
  });
  if (clusterTelex.some((t) => t === null)) return null;

  // old/new tone position (mirrors the engine rules)
  const hasFinal = finalStr !== '';
  const clusterLower = cluster.toLowerCase();
  let tonePos = 0;
  const n = clusterUnits.length;
  if (n > 1) {
    const first = ['ai', 'ao', 'au', 'ay', '\u00e2u', '\u00e2y', 'eo', '\u00eau', 'ia', 'iu', 'oi', '\u00f4i', '\u01a1i', 'ui', '\u01b0i', '\u01b0u'].includes(clusterLower);
    const second = ['ie', 'i\u00ea', 'ye', 'y\u00ea', 'ue', 'u\u00ea', 'u\u00f4', 'u\u01a1', '\u01b0\u01a1'].includes(clusterLower);
    if (first) tonePos = 0;
    else if (clusterLower === 'oo') tonePos = hasFinal ? 1 : 0;
    else if (second) tonePos = 1;
    else if (clusterLower === 'uo') tonePos = hasFinal ? 1 : 0;
    else if (clusterLower === '\u01b0a') tonePos = 0;
    else if (clusterLower === 'ua') tonePos = hasFinal ? 1 : 0;
    else if (clusterLower === 'u\u00e2') tonePos = 1;
    else if (clusterLower === 'oa' || clusterLower === 'o\u0103') tonePos = 1;
    else if (clusterLower === 'oe' || clusterLower === 'uy') tonePos = hasFinal ? 1 : 1; // modern
    else if (['ieu', 'i\u00eau', 'yeu', 'y\u00eau', 'oai', 'oay', 'oeo', 'uay', 'u\u00e2y', 'uoi', 'u\u00f4i', '\u01b0\u01a1i', 'uya', 'uou', '\u01b0\u01a1u', 'uyu', 'ueu', 'u\u00eau', 'oao'].includes(clusterLower)) tonePos = 1;
    else if (clusterLower === 'uye' || clusterLower === 'uy\u00ea') tonePos = 2;
    else tonePos = n >= 3 ? 1 : hasFinal ? 1 : 0;
  }

  return {
    initial,
    cluster,
    clusterUnits,
    clusterTelex,
    final: finalStr,
    hasFinal,
    tone,
    tonePosModern: tonePos,
  };
}

// Old-style placement differs from modern only for open oa/oe/uy.
function tonePosOld(syl) {
  if (syl.hasFinal || syl.clusterUnits.length <= 1) return syl.tonePosModern;
  if (['oa', 'oe', 'uy'].includes(syl.cluster)) return 0;
  return syl.tonePosModern;
}

function tonePosFor(syl, modern) {
  return modern ? syl.tonePosModern : tonePosOld(syl);
}

// Compose the rendered syllable for a given tone position.
function renderSyllable(syl, modern) {
  const pos = tonePosFor(syl, modern);
  let out = syl.initial.replace(/^đ$/, 'd') === 'd' && syl.initial === '\u0111' ? '\u0111' : syl.initial;
  syl.clusterUnits.forEach((u, i) => {
    let g = glyphOf(u);
    if (i === pos && syl.tone) g = applyToneGlyph(g, syl.tone);
    out += g;
  });
  out += syl.final;
  return out.normalize('NFC');
}

function glyphOf(u) {
  if (u.diac === 'stroke') return '\u0111';
  switch (u.diac) {
    case 'breve': return '\u0103';
    case 'circum': return { a: '\u00e2', e: '\u00ea', o: '\u00f4' }[u.base];
    case 'horn': return { o: '\u01a1', u: '\u01b0' }[u.base];
    default: return u.base;
  }
}

const TONE_ON_BASE = {
  a: ['\u00e1', '\u00e0', '\u1ea3', '\u00e3', '\u1ea1'],
  '\u0103': ['\u1eaf', '\u1eb1', '\u1eb3', '\u1eb5', '\u1eb7'],
  '\u00e2': ['\u1ea5', '\u1ea7', '\u1ea9', '\u1eab', '\u1ead'],
  e: ['\u00e9', '\u00e8', '\u1ebb', '\u1ebd', '\u1eb9'],
  '\u00ea': ['\u1ebf', '\u1ec1', '\u1ec3', '\u1ec5', '\u1ec7'],
  i: ['\u00ed', '\u00ec', '\u1ec9', '\u0129', '\u1ecb'],
  o: ['\u00f3', '\u00f2', '\u1ecf', '\u00f5', '\u1ecd'],
  '\u00f4': ['\u1ed1', '\u1ed3', '\u1ed5', '\u1ed7', '\u1ed9'],
  '\u01a1': ['\u1edb', '\u1edd', '\u1edf', '\u1ee1', '\u1ee3'],
  u: ['\u00fa', '\u00f9', '\u1ee7', '\u0169', '\u1ee5'],
  '\u01b0': ['\u1ee9', '\u1eeb', '\u1eed', '\u1eef', '\u1ef1'],
  y: ['\u00fd', '\u1ef3', '\u1ef7', '\u1ef9', '\u1ef5'],
};
const TONE_ORDER = ['s', 'f', 'r', 'x', 'j'];
function applyToneGlyph(g, tone) {
  const row = TONE_ON_BASE[g];
  if (!row) return null;
  const c = row[TONE_ORDER.indexOf(tone)];
  return c ?? null;
}

// Encode a syllable into a Telex key sequence. `tonePos` decides where the
// tone key goes (after the carrier vowel's Telex expansion).
function encodeTelex(syl, tonePos, variant) {
  let initial = syl.initial;
  if (initial === '\u0111') initial = 'dd';
  const expansions = syl.clusterUnits.map((u) => {
    const g = glyphOf(u);
    const t = VOWEL_TELEX[g];
    return t ?? null;
  });
  if (expansions.some((t) => t === null)) return null;
  if (syl.tone && applyToneGlyph(glyphOf(syl.clusterUnits[tonePos]), syl.tone) === null) return null;

  let vowel = '';
  expansions.forEach((t, i) => {
    if (syl.tone && i === tonePos) {
      if (variant === 'tone-inside-expansion' && t.length >= 2) vowel += t[0] + syl.tone + t.slice(1);
      else vowel += t + syl.tone;
    } else {
      vowel += t;
    }
  });
  let out = initial + vowel + syl.final;
  if (variant === 'tone-at-end' && syl.tone) {
    if (!out.endsWith(syl.tone)) out = initial + vowel + syl.final + syl.tone;
  }
  return out;
}


// ---------------------------------------------------------------------------
// Build Vietnamese syllable set from vi-dict.txt
// ---------------------------------------------------------------------------

const viRaw = fs.readFileSync(path.join(DATA, 'vi-dict.txt'), 'utf8');
const syllables = new Map(); // rendered string -> {syl, modern}
let skipped = 0;

for (const line of viRaw.split(/\r?\n/)) {
  const t = line.trim();
  if (!t || /\d/.test(t)) continue;
  const parts = t.normalize('NFC').toLowerCase().split(/[\s-]+/).filter(Boolean);
  for (const p of parts) {
    const syl = parseSyllable(p);
    if (!syl) { skipped++; continue; }
    const modern = renderSyllable(syl, true);
    const old = renderSyllable(syl, false);
    if (!syllables.has(modern)) syllables.set(modern, { syl, modern, old });
  }
}

// The dictionary: modern rendering always; old rendering additionally when it
// differs (open oa/oe/uy with a tone).
const dictLines = [];
const oldSet = new Set();
for (const { syl, modern, old } of syllables.values()) {
  dictLines.push(modern);
  if (old !== modern) {
    dictLines.push(old);
    oldSet.add(old);
  } else {
    oldSet.add(modern);
  }
}
dictLines.sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));

// ---------------------------------------------------------------------------
// Build corpus: for every old-style rendering, several Telex spellings
// ---------------------------------------------------------------------------

const corpus = [];
for (const { syl, old } of syllables.values()) {
  const oldSyl = parseSyllable(old);
  if (!oldSyl) continue;
  const pos = tonePosFor(oldSyl, false);
  const variants = new Set();
  for (const v of ['canonical', 'tone-at-end', 'tone-inside-expansion']) {
    const enc = encodeTelex(oldSyl, pos, v);
    if (enc && /^[a-z]+$/.test(enc)) variants.add(enc);
  }
  for (const enc of variants) corpus.push(`${enc}\t${old}`);
}
corpus.sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));

// ---------------------------------------------------------------------------
// English word list from SCOWL levels 10..40
// ---------------------------------------------------------------------------

const enFiles = [];
for (const lvl of ['10', '20', '35', '40']) {
  enFiles.push(`english-words.${lvl}`, `american-words.${lvl}`);
}
// English word list: SCOWL levels 10..40 (common words) plus a small
// hand-picked supplement of modern slang/abbreviations that collide with
// Telex modifier keys and are missing from SCOWL.
const SUPPLEMENT = ['dod', 'afk', 'ofc', 'rawr', 'aw', 'ew', 'er', 'ur', 'aa'];
const enSet = new Set(SUPPLEMENT);
for (const f of enFiles) {
  const p = path.join(DATA, f);
  if (!fs.existsSync(p)) { console.error(`missing ${p}`); continue; }
  for (const w of fs.readFileSync(p, 'utf8').split(/\r?\n/)) {
    const t = w.trim();
    if (!t || t.length > 15) continue;
    if (!/^[a-z]+$/.test(t)) continue;
    enSet.add(t);
  }
}
const enLines = [...enSet].sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));

// ---------------------------------------------------------------------------
// Report + write staged outputs
// ---------------------------------------------------------------------------

const mustHave = ['user', 'keep', 'this', 'text', 'expect', 'their', 'pair', 'risk', 'looks',
  'things', 'see', 'tree', 'water', 'off', 'offline', 'hiss', 'miss', 'less', 'raw', 'law',
  'saw', 'book', 'soon', 'cool', 'there', 'here', 'bee', 'the', 'ass', 'dod', 'afk', 'ofc', 'rawr'];
const mustNotHave = ['lawks', 'theer', 'mis', 'masi', 'bans', 'ddawks', 'chuaw', 'muaw', 'thuaw', 'xuaw'];
const missing = mustHave.filter((w) => !enSet.has(w));
const wronglyPresent = mustNotHave.filter((w) => enSet.has(w));

console.log(`vi-dict lines        : ${viRaw.split(/\r?\n/).filter((l) => l.trim()).length}`);
console.log(`skipped tokens       : ${skipped}`);
console.log(`unique syllables     : ${syllables.size}`);
console.log(`dictionary lines     : ${dictLines.length}`);
console.log(`corpus pairs         : ${corpus.length}`);
console.log(`english words        : ${enLines.length}`);
console.log(`english missing      : ${missing.join(', ') || '(none)'}`);
console.log(`english wrongly kept : ${wronglyPresent.join(', ') || '(none)'}`);

const CORE = path.join(REPO, 'crates', 'vime-core');
fs.writeFileSync(path.join(CORE, 'src', 'data', 'vietnamese_words.txt'),
  `${dictLines.length}\n${dictLines.join('\n')}\n`);
fs.writeFileSync(path.join(CORE, 'tests', 'data', 'vietnamese_telex_pairs.txt'),
  corpus.join('\n') + '\n');
fs.writeFileSync(path.join(CORE, 'src', 'data', 'english_words.txt'), enLines.join('\n') + '\n');
console.log(`written to ${CORE}/src/data and ${CORE}/tests/data`);
// corpus count to paste into telex_corpus.rs:
console.log(`assert_eq!(checked, ${corpus.length.toLocaleString('en-US').replace(/,/g, '_')}, ...)`);
