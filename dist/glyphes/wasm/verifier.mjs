/* Une seule géométrie : le plan du wasm (celui que xb xer2 embarque) est comparé, octet par octet, à celui du même code compilé en natif
   (examples/plan.rs), pour des tailles de terminal, chaque focus, le centre ouvert ou non, un panneau actif, le curseur, les anneaux.
   node verifier.mjs <glyphes.wasm> [rice.glyphes] */
import fs from 'node:fs';
import { spawnSync } from 'node:child_process';
const [wasm, rice] = process.argv.slice(2);
const { instance } = await WebAssembly.instantiate(fs.readFileSync(wasm), {});
const x = instance.exports, enc = new TextEncoder(), dec = new TextDecoder();
const ecrire = (t) => { const b = enc.encode(t), p = x.tampon(b.length); new Uint8Array(x.memory.buffer, p, b.length).set(b); return b.length; };
const lire = (n) => dec.decode(new Uint8Array(x.memory.buffer, x.sortie(), n));
if (rice) { const n = ecrire(fs.readFileSync(rice, 'utf8')); if (!x.cadre_lire(n)) { console.error('le rice ne se lit pas : ' + lire(x.sortie_len())); process.exit(1); } } else x.cadre_defaut();
const cas = [];
for (const [c, r] of [[80, 24], [100, 30], [120, 40], [160, 48], [200, 54], [250, 70]])
  for (const f of [-1, 0, 1, 2, 3, 4]) for (const o of [0, 1]) for (const a of ['', 'koins', 'ploxions', 'centre', 'lecteur.pause', 'lecteur.suivant'])
    cas.push([c * 8, r * 16, f, f === 3 ? '0.37' : '-', o, a === 'centre' ? 2 : -1, a]);
/* le format de ses téléphones (393 × 844) et un portrait de terminal */
for (const [w, h] of [[393, 844], [786, 1688], [98 * 8, 106 * 16]]) for (const f of [-1, 1, 4]) for (const a of ['', 'lecteur.pause', 'lecteur.precedent'])
  cas.push([w, h, f, '-', 0, -1, a]);
const natif = spawnSync('cargo', ['run', '--quiet', '--release', '--example', 'plan', ...(rice ? [rice] : [])], { input: cas.map((l) => l.join(' ')).join('\n') + '\n', encoding: 'utf8', maxBuffer: 1 << 30 });
if (natif.status !== 0) { console.error(natif.stderr); process.exit(1); }
const L = natif.stdout.split('\n');
let diff = 0, octets = 0;
cas.forEach((k, i) => {
  const n = ecrire(k[6]);
  const s = lire(x.disposer(k[0], k[1], k[2], k[6] ? n : 0, k[3] === '-' ? NaN : +k[3], k[4], k[5]));
  octets += s.length;
  if (s !== L[i]) { diff++; if (diff <= 3) console.error('✗ ' + k.join(' ') + ' : le wasm et le natif diffèrent'); }
  JSON.parse(s);
});
console.log((diff ? '✗ ' + diff + ' plan(s) sur ' + cas.length + ' diffèrent' : '✓ ' + cas.length + ' plans, le wasm = le natif, octet par octet') + ' (' + (octets / cas.length / 1024).toFixed(1) + ' Ko par plan)');
process.exit(diff ? 1 : 0);
