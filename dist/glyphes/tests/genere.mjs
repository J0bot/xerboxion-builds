#!/usr/bin/env node
/* Le codec JavaScript, tel qu'il tourne dans le labo, sur une série de specs et de notations : ce que le test Rust (codec_js.rs)
   doit retrouver au bit près.
     node tests/genere.mjs <_glyph_codec.blade.php>            le JSON complet sur la sortie
     node tests/genere.mjs <_glyph_codec.blade.php> --fixture  la version courte (empreintes + un échantillon), tests/codec-js.json
   Le <script> du bion est extrait et lancé dans un contexte vm (window = {}), deux fois : tel quel (encode écrit au centième),
   puis avec fmt(v) = String(v) (chaque coordonnée en entier, pour la comparer au bit près). Rien d'aléatoire ici non plus : les
   arbres « au hasard » viennent d'un générateur à graine fixe (mulberry32). */
import fs from 'node:fs';
import vm from 'node:vm';
import crypto from 'node:crypto';

const chemin = process.argv[2];
const fixture = process.argv.includes('--fixture');
if (!chemin) { console.error('usage : node genere.mjs <_glyph_codec.blade.php> [--fixture]'); process.exit(2); }
const brut = fs.readFileSync(chemin, 'utf8');
const debut = brut.indexOf('<script>'), fin = brut.lastIndexOf('</script>');
if (debut < 0 || fin < 0) { console.error('pas de <script> dans ' + chemin); process.exit(2); }
const src = brut.slice(debut + 8, fin);
const FMT = 'function fmt(v) { return (Math.round(v * 100) / 100).toString(); }';
if (src.indexOf(FMT) < 0) { console.error('fmt() a changé dans le codec : adapter genere.mjs'); process.exit(3); }

function charger(code) { const ctx = { window: {}, console: { log() {}, warn() {}, error() {} } }; vm.createContext(ctx); vm.runInContext(code, ctx); return ctx.window.jOSGlyphCodec; }
const C = charger(src);
const P = charger(src.replace(FMT, 'function fmt(v) { return String(v); }'));

/* l'arbre lu, champs présents seulement, dans l'ordre g d n c l i seed (celui de Glyphe::json en Rust) */
function canon(n) {
  if (n == null || typeof n !== 'object') return JSON.stringify(n);
  const p = [];
  for (const k of ['g', 'd', 'n']) if (k in n && n[k] !== undefined) p.push(JSON.stringify(k) + ':' + JSON.stringify(n[k]));
  if ('c' in n && n.c !== undefined) p.push('"c":' + (n.c === null ? 'null' : '[' + n.c.map(canon).join(',') + ']'));
  for (const k of ['l', 'i', 'seed']) if (k in n && n[k] !== undefined) p.push(JSON.stringify(k) + ':' + JSON.stringify(n[k]));
  return '{' + p.join(',') + '}';
}

/* ---------- les specs ---------- */
const specs = [];
const G = ['koin', 'kion', 'wormion', 'portion', 'losange', 'xer'];
for (const g of G) for (let d = 0; d <= 8; d++) specs.push({ g, d });
for (let n = 0; n <= 9; n++) specs.push({ g: 'kion', n });
for (let n = 1; n <= 9; n++) specs.push({ g: 'kion', n, c: Array.from({ length: n }, () => ({ g: 'koin' })) });
for (let k = 1; k <= 9; k++) specs.push({ g: 'koin', c: Array.from({ length: k }, (_, i) => ({ g: 'koin', d: 1 + (i % 4) })) });
for (let k = 1; k <= 5; k++) specs.push({ g: 'koin', d: 3, c: Array.from({ length: k }, (_, i) => ({ g: G[(i + 2) % 6], d: 2 })) });
for (let k = 1; k <= 8; k++) specs.push({ g: 'xer', c: Array.from({ length: k }, () => ({ g: 'koin' })) });
for (let k = 1; k <= 6; k++) specs.push({ g: 'xer', c: Array.from({ length: k }, (_, i) => ({ g: G[i % 6], d: 1 + i })) });
for (let k = 1; k <= 7; k++) specs.push({ g: 'wormion', d: 4, c: Array.from({ length: k }, (_, i) => ({ g: G[(i + 1) % 6], d: 2 })) });
for (let k = 1; k <= 7; k++) specs.push({ g: 'portion', d: 1 + (k % 5), c: Array.from({ length: k }, (_, i) => ({ g: G[i % 6] })) });
for (let k = 1; k <= 7; k++) specs.push({ g: 'losange', d: 1 + (k % 4), c: Array.from({ length: k }, (_, i) => ({ g: G[(i + 3) % 6], d: 3 })) });
specs.push({}, { g: 'koin', l: 'a&b<c>"d"' }, { g: 'koin', i: '⚑', l: 'jour' }, { g: 'koin', d: 3, l: 'coin' }, { g: 'koin', i: '' },
  { g: 'kion', d: 2.7, n: 3.9 }, { g: 'kion', n: -3 }, { g: 'portion', d: 1e10 }, { g: 'wormion', d: -1 }, { g: 'xer', seed: 42 },
  { g: 'kion', n: 8, c: Array.from({ length: 8 }, () => ({ g: 'koin', d: 2 })) },
  { g: 'kion', n: 2, c: [{ g: 'wormion', d: 3 }, { g: 'losange', d: 4 }, { g: 'kion', n: 4 }] },
  { g: 'g-inconnu' }, { g: 'kion', c: [{ g: 'koin' }, { g: 'nope' }] });

/* ce que enumerate() du codec produit : des kions composés, emboîtés, dans l'ordre canonique */
for (const e of C.enumerate({ maxDepth: 3, maxKids: 4, limit: 500, includeLeaves: true })) specs.push(e.spec);

/* des arbres au hasard, à graine fixe */
function mulberry32(a) { return function () { a |= 0; a = a + 0x6D2B79F5 | 0; let t = Math.imul(a ^ a >>> 15, 1 | a); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296; }; }
const rnd = mulberry32(20261205);
function hasard(prof) {
  const n = { g: G[Math.floor(rnd() * 6)] };
  if (rnd() < 0.7) n.d = 1 + Math.floor(rnd() * 7);
  if (rnd() < 0.4) n.n = 1 + Math.floor(rnd() * 8);
  if (rnd() < 0.15) n.l = ['a', 'xb', 'jour', '⚑'][Math.floor(rnd() * 4)];
  if (prof < 4 && rnd() < 0.55) { const k = Math.floor(rnd() * 7); n.c = []; for (let i = 0; i < k; i++) n.c.push(hasard(prof + 1)); }
  return n;
}
for (let i = 0; i < 400; i++) specs.push(hasard(0));

/* ---------- les notations ---------- */
const notations = ['k', 'k4', 'o3', 'p2', 'x', 'X', 'k3[o2]', 'x:portail', 'X[k k k k]', 'p3{k2}', 'k2~3', 'x~4:ploxion',
  'k8:haut~3@xb', ' \t k4 [ k k\n k ] ', 'o3(k k)', 'p2{o1 x~2}', 'X:xer[k:coin~3 k:coin~3 p1:gauche[p1:koins o3:wormion]]',
  'k007', 'k99999999999999999999999', 'k:é@⚑', 'k k', 'k ', 'k﻿', 'k\u0085',
  '', '   ', 'q', 'k[', 'k(k', 'k{o2', 'k[o)', 'k:', 'k@', 'k~', 'k~x', 'k k', 'k]', 'k:a:b@c~2~3', 'X[k k k k k k k k k]'];
for (const s of specs) { try { notations.push(C.write(s)); } catch (e) { } }

function svgs(spec) {
  try { return { svg: C.encode(spec), plein: P.encode(spec), norm: canonNorm(C.normalize(spec)) }; }
  catch (e) { return { err: String(e.message) }; }
}
/* normalize : g d n c l i seed, tous présents sauf l i seed */
function canonNorm(n) {
  let s = '{"g":' + JSON.stringify(n.g) + ',"d":' + JSON.stringify(n.d) + ',"n":' + JSON.stringify(n.n) + ',"c":[' + n.c.map(canonNorm).join(',') + ']';
  for (const k of ['l', 'i', 'seed']) if (n[k] != null) s += ',' + JSON.stringify(k) + ':' + JSON.stringify(n[k]);
  return s + '}';
}

const fnv = (s) => { let h = 0xcbf29ce484222325n; for (const b of Buffer.from(s, 'utf8')) { h ^= BigInt(b); h = (h * 0x100000001b3n) & 0xffffffffffffffffn; } return h.toString(16).padStart(16, '0'); };
const sortie = { codec: 'resources/views/partials/' + chemin.split('/').pop(), sha256: crypto.createHash('sha256').update(brut).digest('hex'), version: C.version, node: process.version, specs: [], notations: [] };
specs.forEach((spec, k) => {
  const r = svgs(spec);
  const e = { spec: JSON.stringify(spec), write: (() => { try { return C.write(spec); } catch (x) { return null; } })() };
  if (r.err) e.err = r.err;
  else if (fixture) { e.svg_fnv = fnv(r.svg); e.norm_fnv = fnv(r.norm); e.plein_fnv = fnv(r.plein); if (k % 80 === 0) e.plein = r.plein; }
  else Object.assign(e, r);
  sortie.specs.push(e);
});
for (const n of notations) {
  const e = { n };
  try { const t = C.parse(n); if (fixture) e.parse_fnv = fnv(canon(t)); else e.parse = canon(t); e.write = C.write(t); } catch (x) { e.err = String(x.message); }
  sortie.notations.push(e);
}
process.stdout.write(JSON.stringify(sortie));
