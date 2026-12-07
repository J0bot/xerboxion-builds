# glyphes

Le codec des glyphes de RS-7 en Rust, au bit près du JavaScript du labo (`window.jOSGlyphCodec`), et le cadre xer-2 lu dans sa
notation (`cadre::disposer`, le rice `cadres/xer-2.glyphes`). Sans dépendance. La preuve : `cargo test` (tests/codec_js.rs compare
avec le codec JavaScript, lancé par node).

Deux xers dessinent ce même cadre :

- la fenêtre native : `dist/xer-natif` (`xb labo --glyphes`), par chemin ;
- le terminal : `xb xer2`, avec ce crate compilé en wasm et embarqué dans `xb.mjs` (Node pur, un seul fichier, hors ligne).

## Les planches du trikion (`trikion/`, `src/planches.rs`)

Ce que le codec ne dessine pas (le lecteur, les nœuds papillon, les sabliers, les spirales carrées, les bandeaux en trapèzes…) : 65 planches
prises telles quelles dans son Figma « trikion » (23 blocs de ses deux téléphones, les 42 planches de la page xer), en polylignes dans
`0 0 100 100` (`trikion/planches.txt`, embarqué). Le cadre les pose par leur nom (`@lecteur`, `@deux-koins/h`, `@spirale-carree`) ; le
codec ne les voit jamais et reste identique au JavaScript. Un bandeau fait de `rangee`s empile des rangées de blocs, comme le bas de ses
téléphones : `cadres/telephone-1.glyphes`, `cadres/telephone-2.glyphes` (`xb xer2 telephone-1`, `xb labo --glyphes --cadre telephone-1`).
Le catalogue (une image et le sens de chaque bloc) : `docs/glyphes/trikion/` du labo. Régénérer : `trikion/outils/` (depuis les exports
de FigCraft : `svg2traits.py`, `visibles.py`, `frames.py`, `planches.py`, `catalogue.py`).

## Le wasm du terminal (`wasm/`)

`wasm/lib.rs` expose `cadre::disposer` en fonctions `extern "C"` (sans wasm-bindgen) : node écrit le rice dans la mémoire du wasm,
appelle `disposer(w, h, focus, …)` et lit le plan en JSON. Une cellule du terminal = 8 × 16 points, ses points braille = 4 points.

Pour régénérer le wasm et le bloc embarqué dans `xb.mjs` (après un changement du codec ou du cadre) :

```sh
dist/glyphes/wasm/embarquer.sh                      # xb.mjs du labo : ~/labo/my_website2/public/downloads/xb/xb.mjs
dist/glyphes/wasm/embarquer.sh chemin/vers/xb.mjs   # un autre xb.mjs
```

Le script compile `wasm32-unknown-unknown` (si la cible manque : `rustup target add wasm32-unknown-unknown`), copie le résultat en
`wasm/glyphes.wasm`, vérifie avec `wasm/verifier.mjs` que le wasm donne les mêmes plans que le même code compilé en natif
(`wasm/examples/plan.rs`), octet par octet, pour xer-2, `cadres/exemple-trapezes.glyphes` et ses deux téléphones, puis remplace la ligne
`const XER2_WASM = '…';` de `xb.mjs` (gzip + base64) et lance `node --check`. Ensuite : la version de `xb.mjs` monte, et `xb maj`
la distribue.
