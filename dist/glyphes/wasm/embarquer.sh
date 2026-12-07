#!/bin/sh
# Régénère le wasm du cadre (le codec des glyphes et cadre::disposer) et le bloc embarqué dans xb.mjs (xb xer2) :
#   1. compile glyphes-wasm pour wasm32-unknown-unknown (cdylib seul : la lto entière ; sans wasm-bindgen), copié en glyphes.wasm ;
#   2. vérifie que le wasm donne les mêmes plans que le natif, octet par octet (verifier.mjs), pour xer-2, les trapèzes et ses deux téléphones ;
#   3. gzip + base64 de glyphes.wasm sur la ligne « const XER2_WASM = '…'; » de xb.mjs, puis node --check.
# Usage : ./embarquer.sh [chemin/vers/xb.mjs]   (par défaut ~/labo/my_website2/public/downloads/xb/xb.mjs)
# La cible, si elle manque : rustup target add wasm32-unknown-unknown
set -eu
ICI=$(cd "$(dirname "$0")" && pwd)
XB=${1:-$HOME/labo/my_website2/public/downloads/xb/xb.mjs}
cd "$ICI"
cargo rustc --quiet --release --target wasm32-unknown-unknown --lib --crate-type cdylib
cp target/wasm32-unknown-unknown/release/glyphes_wasm.wasm glyphes.wasm
node verifier.mjs glyphes.wasm
node verifier.mjs glyphes.wasm ../cadres/exemple-trapezes.glyphes
node verifier.mjs glyphes.wasm ../cadres/telephone-1.glyphes
node verifier.mjs glyphes.wasm ../cadres/telephone-2.glyphes
[ -f "$XB" ] || { echo "✗ $XB introuvable"; exit 1; }
node - glyphes.wasm "$XB" <<'JS'
const fs = require('fs'), zlib = require('zlib');
const [wasm, xb] = process.argv.slice(2);
const bin = fs.readFileSync(wasm), b64 = zlib.gzipSync(bin, { level: 9 }).toString('base64');
const t = fs.readFileSync(xb, 'utf8'), re = /^const XER2_WASM = '[A-Za-z0-9+\/=]*';$/m;
if (!re.test(t)) { console.error('✗ ' + xb + ' : pas de ligne « const XER2_WASM = \'…\'; »'); process.exit(1); }
const n = t.replace(re, () => "const XER2_WASM = '" + b64 + "';");
fs.writeFileSync(xb, n);
console.log('✓ ' + xb + ' : wasm ' + (bin.length / 1024).toFixed(1) + ' Ko, gzip + base64 ' + (b64.length / 1024).toFixed(1) + ' Ko' + (n === t ? ' (inchangé)' : ''));
JS
node --check "$XB"
