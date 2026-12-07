# xer-natif — le xer VRAIMENT natif (egui, sans moteur web)

Niveau 3 du plan `labo/docs/plans/xer-natif-v0.md`. RS-7 : « mais pourquoi pas utiliser directement un GUI avec
Rust natif ? » — voilà : une fenêtre eframe/egui (OpenGL via glow), zéro WebView, zéro JavaScript. Tout ce qu'elle
affiche vient du **xion local** (`xion.exe serve`, http://127.0.0.1:8730) :

| zone | source | ce que ça fait |
|---|---|---|
| barre du haut (HUD) | `GET /healthz` toutes les 5 s + `hud` de l'instantané + `GET /boxions` | mode · type · xerion · ploxions ; « Dossier xerboxion », « Rafraîchir », **« ◈ Ouvrir le labo »** (le mode labo natif de ce même exécutable, `--labo https://labo.j0bot.ch` = `xb labo` ; jamais un navigateur), compteur **« miroirs : N boxions, M fichiers »** (clic → onglet Boxions) ; les éléments du HUD filtrent les panneaux |
| gauche : Fichiers | `/fichiers/list · mkdir · delete · move · read · write` | racine à 3 positions : **« Mes fichiers »** (xerion), **« Nexus »**, **« Boxions (miroirs) »** (`racine=boxions`, **lecture seule** : nouveau dossier / renommer / supprimer grisés, dépôt refusé avec « miroir en lecture seule ») ; fil d'Ariane, parent, nouveau dossier, renommer, supprimer (confirmation), ouvrir (téléchargé dans `%TEMP%\xer-natif` puis app système, ou dans le navigateur), **glisser-déposer natif** depuis l'explorateur → `POST /fichiers/write` dans le dossier courant |
| gauche : Boxions (onglet) | `GET /boxions` toutes les 5 s · `POST /boxions` · `DELETE /boxions/<nom>` · `POST /boxions/<nom>/importer` · événements `boxions.import` du bus | la liste des miroirs (nom, URL, dernier import : quand / N fichiers / Mio / sautés / erreurs, état « en cours »), cases **fs** / **silo boxion**, « Importer maintenant » (202, le xion tire en fond), « Retirer » (confirmation), **barre de progression** (phase, fichier courant, fait/total, octets) ; formulaire « Ajouter un boxion » (nom, URL, jeton en champ mot de passe) |
| centre : Panneaux | `GET /store/xui/snapshot` toutes les 5 s | un panneau par ploxion de l'**instantané XUI** publié par le xer web : `stat` (label + valeur), `gauge` (barre), `action` (bouton → `POST /emit {topic, payload}`), `list` (5 puces), `text` ; filtre texte ; « web » ouvre la page du ploxion |
| bas : Journal | `GET /events` (SSE) | les 5 derniers événements du bus + la dernière action envoyée ; un `boxions.import` s'affiche lisible (« import labo · fs 3/10 · 2.0 Kio · docs/a.txt », vert, rouge si `erreur`) |

Erreurs → bandeau rouge (et `<home>\journal\xer-natif.log`), jamais de panic. Trois threads de fond (sonde,
opérations, flux SSE) parlent à l'UI par des channels : l'UI ne bloque jamais sur le réseau.

Sans xer web ouvert au moins une fois avec ce xion, il n'y a **pas d'instantané** (les `describe()` sont du
JavaScript) : le centre dit en une ligne que les panneaux viendront du labo, en natif (05.12 : plus de bouton « Ouvrir le xer web » ;
RS-7 : « le xer web c'est xerboxion.org, donc le labo ; ce xer, je l'ai jamais utilisé de ma vie »). Contrat de l'instantané = `XerploxionSnapshot`
d'iOS (`ios/Sources/XerploxionShared/XerploxionShared.swift`) : `{v, quand, node, hud, ploxions:[{id, name, icon,
items:[{p, kind, label, value, unit, min, max, items, act:{port, payload}}]}]}` — coupé à p ≤ 3, 8 items, 80 ploxions.
La forme iOS (`consoles[].panneaux[]`) est acceptée aussi.

## Utiliser le labo dans le natif

RS-7 (22.09) : « le seul xer que j'utilise c'est labo.j0bot.ch ». Le natif ne remplace pas le labo : il montre **ses
données** — les panneaux XUI que le labo publie au xion local, et le **miroir** du labo tiré dans
`<home>\boxions\labo\` (plan `labo/docs/plans/dossier-xerboxion-v0.md` §2 : redondance, données entre xerboxions).
En trois étapes :

1. **Le labo** : bouton « ◈ Ouvrir le labo » du HUD : le mode labo natif (coord, ses images, les ploxions ; voir plus bas). Le labo
   web, ouvert dans un navigateur avec ce xion (`?xion=1`), publiait son instantané XUI dans le store du xion : les panneaux apparaissaient
   au centre dans les 5 s ; sans navigateur, ils viendront du labo (« Les ploxions en natif », plus bas).
2. **Le jeton** : dans le labo, Fichiers → Ce PC (xion) → « Importer ce boxion », ou Réglages › Données › Jetons — le labo
   émet un **jeton d'accès par appareil** (le cœur l'enverra en `X-Xer-Jeton` sur `/fs/list`, `/fs/read`,
   `/px/boxion/files`, `/px/boxion/file/<id>`). Dans le natif : onglet **Boxions** → « le labo » (pré-remplit nom `labo`
   et URL `https://labo.j0bot.ch`) → colle le jeton → « Ajouter » (`POST /boxions {nom, url, jeton}`).
3. **Importer** : coche **fs** (le dossier de fichiers du labo → `boxions\labo\fs\`) et/ou **silo boxion** (les fichiers
   déposés → `boxions\labo\boxion\<catégorie>\`), puis « Importer maintenant » (`POST /boxions/labo/importer`, 202).
   La barre de progression suit les événements `boxions.import` du bus (phase `fs` / `boxion` / `fini` / `erreur`,
   fichier courant, fait/total, octets) ; à la fin, la liste relit `/boxions` (quand, fichiers, Mio, sautés, erreurs) et
   le compteur du HUD passe à « miroirs : 1 boxion, N fichiers ». Le miroir se parcourt dans Fichiers → racine
   « Boxions (miroirs) » (lecture seule ; « Ouvrir » et « Ouvrir dans le navigateur » marchent), et sur le disque dans
   `%USERPROFILE%\xerboxion\boxions\labo\`. Un import est relançable à volonté (le cœur saute ce qui n'a pas changé :
   `sautes`).

Un xion trop ancien (sans `/boxions`) : bandeau et pastille orange dans le HUD, l'onglet Boxions le dit, le reste marche.
Le miroir ne s'écrit jamais depuis le natif (racine `boxions` = lecture seule) : ce qui y est vient des imports.

## Le mode labo (`xb labo`, 05.12.2026)

RS-7, sur son Mac : « labo.j0bot.ch est inutilisable sur macOS et il n'y a plus de place : il faut un xb labo pour accéder au
build Rust d'un client du labo ultra optimisé ». Même binaire, deuxième source : `xer-natif --labo https://labo.j0bot.ch` lit le
labo lui-même en HTTPS (ureq + rustls), sans xion ni WebView (`src/labo.rs`). `xb labo` (xb 1.77) prend le kit natif et le lance.

| zone | route du labo | jeton |
|---|---|---|
| coord (centre) | `GET /coord/moteur[?depuis=<id>]` : les 30 derniers, puis toutes les 15 s (30 lectures par minute et par compte, partagées avec le moteur qwen et `xb coord`) ; chaque message dit ses pièces `{id, nom, type, taille, fichier}`, jamais leur chemin | `XB_LABO_JETON_COORD` (coord.moteur) |
| les images (centre) | `GET /coord/piece/<id>` : une vignette par image du message, à la demande ; un clic : en grand dans la fenêtre | `XB_LABO_JETON_ENVOI` (coord.envoyer) |
| écrire (bas) | `POST /coord/pieces` multipart `{content, cid, source=natif, fichiers[]}` : le texte et les fichiers lâchés sur la fenêtre, au nom de rs-7, sans topic (comme tapé dans coord) si le jeton a aussi coord.moteur, sinon #raccourci | `XB_LABO_JETON_ENVOI` (coord.envoyer) |
|  | sinon `POST /px/xb/tsoin` : le texte seul, #xb ; xb ≥ 1.78 ne le passe plus (cette route veut un jeton d'atelier d'un compte admin : refusé sur le Mac de RS-7) | `XB_LABO_JETON` (xb init, atelier) |
| ⚑ jour N (haut) | les jours à Europe/Zurich depuis le 05.12.2026 (jour 0) ; un clic : la fiche de `/px/xerboxion` | — |
| ploxions (gauche) | `GET /px/registry.json` (public), une recherche ; un clic : la fiche du ploxion | — |

- Les jetons passent par l'environnement, jamais en argument (un argument se voit dans la liste des processus), et en sont retirés
  au démarrage : ce que la fenêtre ouvre ensuite n'en hérite pas. Ils ne partent que vers le labo (redirections jamais suivies) ;
  l'image d'un LIEN (pas une pièce) se télécharge sans jeton dans `<tmp>/xer-natif-labo/` (50 Mio au plus) puis s'ouvre dans la visionneuse.
- Les liens d'un message (`https://…`, `/px/<id>`) sont cliquables. Un message sans texte d'un labo d'avant le 05.12 : « ◫ les pièces : sur /coord ».
- **Les images de coord** (05.12, RS-7 : « y a pas les images dans le coord du labo ») : une pièce png, jpeg, gif ou webp devient une
  vignette dans son message (le crate `image` qu'eframe compile déjà, plus trois décodeurs en Rust pur), demandée seulement quand le
  message est à l'écran ; un clic l'ouvre en grand dans la fenêtre (ajustée, jamais agrandie ; Échap, × ou un clic à côté la ferme ;
  « ↗ visionneuse » sur demande). Une heic : la tuile « ◫ heic » (aucun décodeur heic en Rust pur), un clic l'ouvre dans la visionneuse du
  système (Aperçu). Une image illisible : son nom en orange, un clic l'ouvre aussi dans la visionneuse. Les autres pièces : leur nom, un clic
  montre leur fiche (le QR de leur adresse, pour le téléphone). Le labo sert une pièce à la session web ou au jeton coord.envoyer d'un compte
  admin (le jeton du moteur qwen, coord.moteur seul : 403). Le cache : `~/xerboxion/natif/cache/coord/<hôte>/<id>.<ext>`, **200 Mo au plus**,
  les moins récemment vues partent d'abord ; 64 Mio au plus par pièce ; 48 vignettes au plus en mémoire graphique.
- **Le clavier** (05.12, RS-7 : « la touche espace marche pas ») : aucun raccourci à une touche dans cette fenêtre ; tout va au champ qui a
  le focus. Échap ferme seulement ce qui est ouvert (l'image en grand, puis la fiche), jamais pendant une saisie. Rien ici ni dans
  egui/egui-winit 0.29 et winit 0.30 n'avale l'espace : tests `la_touche_espace_tape_un_espace` et `l_espace_apres_une_touche_morte_sur_mac`
  (la suite IME qu'envoie macOS pour « ^ » puis « e »), et sous Xvfb (« a b c » tapé au clavier par XTest). Son message sans espaces
  (coord #4242) est arrivé sans topic : il n'est pas parti de cette fenêtre (alors en #raccourci), mais de xb coord ou du web.
- **La fiche** (05.12 : le Mac de RS-7 n'a plus de place, Safari ne s'ouvre plus) : un clic sur un ploxion, un lien de coord ou
  « ⚑ jour N » n'ouvre rien dans le navigateur. La fenêtre montre le glyphe (le sien, sinon celui de sa famille, `cat_icon` ; jamais
  un emoji, jamais un signe absent de la police), le nom, l'id, la description et le **QR de l'adresse**, dessiné en pixels (texture
  NEAREST, un module = un nombre entier de pixels de l'écran, marge de 4), à scanner avec le téléphone ; puis « ⧉ copier l'adresse »
  (le presse-papiers ; un clic sur le QR copie aussi) et, en second, « ↗ navigateur ». Échap ou × la ferme. Le QR : `qrcodegen`
  (Nayuki, le même encodeur que xb en JS, Rust pur). ⧉ n'est dans aucune police d'egui : il est dessiné.
- Pas de boucle : l'UI se redessine quand un thread apporte quelque chose, quand le bandeau s'efface, et à minuit (Zurich).
- Pas dans le mode labo, parce que le labo ne les sert qu'à une session web : les missions (`/px/admin-missions.json`) et la boucle
  (`/coord/boucle.json`).
- Sans écran : `xer-natif --labo URL --sonde [--dire T [--piece P]…]` (= `xb labo sonde`) : le registre, le jour, les 5 derniers
  messages (et leurs pièces), la première image de ces messages tirée dans le cache et décodée, et un envoi si `--dire`.
- Taille (Linux x86_64, release) : 5 739 984 → 6 853 624 octets (+1,06 Mio, surtout rustls + ring + les racines webpki) ;
  la fiche et son QR : → 6 878 416 (+24 792 octets) ; les images de coord (05.12) : → 7 348 624 (+470 208 octets, surtout les décodeurs
  jpeg, gif et webp).

### Les ploxions en natif (05.12 : ce qui existe, ce qui manque)

RS-7 : « je veux avoir accès à tous les ploxions en natif sur ce xer », puis « le but c'est d'avoir le xer du labo en entier et en natif,
parce qu'on peut coder avec mes glyphes ». Aujourd'hui **aucun ploxion ne s'ouvre en natif** dans le mode labo : la fenêtre montre coord, le
registre et la fiche de chacun. Pas de WebView : la direction est un xer entièrement natif dessiné avec ses glyphes (le cadre xer-2, le
prochain agent : `docs/go/2026-12-05-xer-terminal-xeroction.md` du labo).

**La source des panneaux XUI sans navigateur : il n'y en a pas** (cherché le 05.12) :
- `https://xion.j0bot.ch` répond 401 à tout (une authentification Basic de traefik : les lectures de `/store` ne sont plus publiques) ;
  le xion local du serveur (`10.0.0.1:8730`) a `xui/snapshot` vide (`[]`) ;
- le registre du labo (`/px/registry.json`, 763 ploxions) n'a aucun XUI : id, nom, glyphe, description, catégorie, `provides`, `api` ;
  ce que `jOSXui.fallback` en tire (le titre, le glyphe, « ouvrir ») est déjà la fiche ;
- le xer web (`jOSXuiPublie`) publie seulement depuis une page ouverte dans un navigateur, vers un xion en 127.0.0.1 (`?xion=1`) ; les
  `describe()` sont du JavaScript qui lit l'état de la page ; `/xui/montre.json` (la montre) est vide et veut la clé de la montre.

D'où pas de « ◈ ouvrir ici » : il n'y a rien à ouvrir. **Ce qui manque, ploxion par ploxion** : `ploxions-natif.json` (régénéré par
`python3 -I ploxions-natif.py <registry.json> <labo>/resources/views/ploxions`), rangé par ce que le cadre en glyphes aura à dessiner, la
sorte la plus exigeante d'abord (une estimation par motifs dans le code des vues et de leurs `@include`) :

| sorte | ploxions | dont avec un describe() XUI | ce que le natif a déjà, ce qui manque |
|---|---|---|---|
| 3d | 56 | 46 | glow (OpenGL) est là ; un moteur 3D natif existe dans ce dépôt (`dist/xbxr`, Bevy) : à composer, pas à refaire |
| carte | 28 | 27 | rien : des tuiles à télécharger et à dessiner au painter |
| image | 206 | 177 | les images (png, jpeg, gif, webp) depuis ce lot ; ni vidéo, ni son, ni dessin sur canvas |
| formulaire | 184 | 147 | les champs d'egui ; manquent les routes par jeton (les POST du labo veulent une session et son CSRF) |
| jauge | 7 | 7 | la jauge XUI (`ProgressBar`) ; pas de courbes |
| liste | 28 | 26 | la liste XUI (5 puces) |
| texte | 224 | 103 | le texte, les boutons ; les glyphes au trait : le codec en Rust (`../glyphes`) et le cadre en glyphes |
| autre | 30 | 0 | pas de vue (29 idées, 1 page) |

En plus, hors dessin : les capteurs (caméra, micro, série, BLE, MIDI) pour 62, le son pour 41, une page d'ailleurs (iframe) pour 35, du
wasm pour 12 (le cœur xion héberge déjà le wasm). **533 ploxions ont un `describe()` XUI** (stat 402, text 194, list 77, action 73, gauge
16) : ils s'ouvriraient dans les panneaux qui existent déjà (`panneau()` de `main.rs`) dès qu'un instantané arrive sans navigateur. Il manque
pour ça l'un des deux : le xer web d'un appareil qui a un navigateur (le téléphone) publie l'instantané AU LABO, rangé par compte, et la
fenêtre le lit avec le jeton de l'appareil (comme les pièces) ; ou le serveur calcule ces panneaux lui-même.

## Le cadre en glyphes (`--glyphes`, 05.12.2026)

RS-7 : « le but c'est d'avoir le xer du labo en entier et en natif, parce qu'on peut coder avec mes glyphes » ; « c'est un GUI complet,
utilisable avec WASD et les flèches » ; « on va le rice au max ». Le mode labo, dans son dessin **xer-2** (`docs/glyphes/xer-terminal/` du
labo), dessiné au painter d'egui : des traits de 1 point, pâles (#fbf1f6), emboîtés, jamais remplis, sur le brun de ses dessins (#0d0000).
Derrière une option, pour l'essayer à côté de l'actuel : `xer-natif --labo URL --glyphes`, ou `XB_GLYPHES=1 xb labo`.

- **Le codec** : `../glyphes` (Rust pur, sans dépendance), le portage de `window.jOSGlyphCodec` au bit près (`cargo test` dans `../glyphes`
  fait tourner le codec JavaScript du labo dans node et compare chaque SVG et chaque coordonnée).
- **Le cadre est une notation de glyphes** : `../glyphes/cadres/xer-2.glyphes` (dans le binaire), ou **`<home>/etat/xer.glyphes`** s'il
  existe : c'est **le rice**. Changer ce texte change le xer, sans relancer (un thread regarde la date du fichier toutes les secondes, sans
  rien redessiner ; un rice qui ne se lit pas garde le cadre d'avant et le dit dans le journal). Le koin « ◬ rice » montre la notation
  en cours et « ▣ poser xer.glyphes » écrit xer-2 dans ce fichier pour le changer.
- **Les panneaux** : le bandeau du haut (xb, le X du mode xeroction, l'hôte, ⚑ jour N, coord, ⟳), les coins, à gauche les koins (1 coord,
  2 ploxions, 3 jour N, 4 rice), le wormion (là où l'on est) et le journal ; à droite la recherche et la liste des ploxions, le sablier
  (le dernier numéro de coord), le curseur (où l'on est dans la liste ou le fil), le ploxion (le choix en cours) et sa fiche ; au
  centre le X quand rien n'est ouvert, sinon coord (ses images, le champ d'envoi), la fiche avec son QR, ou le rice ; en bas les touches.
- **Le clavier** : W ↑ le bandeau du haut, S ↓ celui du bas, A ← la colonne de gauche, D → celle de droite (la touche vers le centre y
  revient) ; Entrée ou espace entre dans le panneau, puis les mêmes touches bougent dedans, Entrée ouvre ; Échap ou Q revient ; / cherche ;
  1 à 4 les koins. W A S D et les chiffres par leur place sur le clavier (un AZERTY les a au même endroit). **Aucun raccourci pendant
  une saisie** (le champ de coord, la recherche) : « w a s d / 1 » tapé dans coord part tel quel (vérifié sous Xvfb).
- Plus la fenêtre est grande, plus il y a d'anneaux ; le panneau qui a le focus a son trait plus clair et un anneau de plus. Rien ne se
  redessine quand rien ne bouge (30 s au repos sous Xvfb : 0 tick de CPU).
- Les captures : `dist/out/natif/captures-glyphes/` (avec ses sept dessins à côté, `original-xer-*.png`).

## Arguments

```
xer-natif.exe [--xion http://127.0.0.1:8730] [--ecran 1] [--home C:\Users\moi\xerboxion] [--jeton T] [--sonde] [--aide]
xer-natif     --labo https://labo.j0bot.ch [--glyphes] [--taille 1440x900] [--sonde [--dire T] [--piece P]…]   (jetons : XB_LABO_JETON_COORD, _ENVOI, XB_LABO_JETON)
```

`--sonde` : pas de fenêtre — le même client que l'UI fait une passe (healthz, instantané, racines xerion/nexus/boxions,
`/boxions`, 4 s de bus) et écrit le résultat sur la console : le diagnostic quand « ça n'affiche rien », et le test de bout en
bout depuis le labo (sans écran). Vérifié le 19.09 contre le xion réel : healthz ok, snapshot vide (attendu tant
que le bion web ne publie pas), fichiers 404 (attendu : pas de dossier xerboxion sur ce nœud), bus SSE reçu.

`--home` : sinon le `home` que `/healthz` annonce, sinon `%XERBOXION_HOME%`, sinon `%USERPROFILE%\xerboxion`.
`--jeton` (ou env `XER_STORE_TOKEN`) n'est envoyé que s'il est posé : en loopback mode xerboxion le lanceur ne le
pose pas, l'écriture est ouverte.

## Compiler (depuis le labo Linux, mingw)

```
cd dist/xer-natif
cargo check --target x86_64-pc-windows-gnu -j 2          # 0 erreur
cargo build --target x86_64-pc-windows-gnu -j 2          # debug : target/x86_64-pc-windows-gnu/debug/xer-natif.exe
cargo build --release --target x86_64-pc-windows-gnu     # release (opt-level s, lto, strip, sans console)
```

`dist/windows/build-win64.sh` embarque `xer-natif.exe` dans le zip s'il existe (release, sinon debug ; `XB_NATIF=none`
pour ne pas l'embarquer). Sur le PC : lancer le xerboxion (le xion tourne), puis `xer-natif.exe`.

## Tester

1. Le xion tourne (`xerboxion.exe` ou `xion.exe serve --home …`) : la pastille de la barre passe au vert avec
   `xerboxion · pc · <xerion> · N ploxion(s)`.
2. Fichiers : glisser un fichier de l'explorateur dans la fenêtre → il apparaît dans la liste (et dans
   `<home>\xerions\<xerion>\fichiers`) ; clic droit → Renommer / Supprimer / Ouvrir.
3. Panneaux : un instantané publié dans le store du xion (par le labo web ouvert avec `?xion=1`) → les
   panneaux apparaissent dans les 5 s ; un bouton d'action → une ligne `emit ploxion.<id>.<port>` dans le journal du bas.
4. Sans xion : bandeau et pastille rouges, l'UI reste vivante.

Tests unitaires (modèle : instantané, fusion, `/boxions`, événement `boxions.import` ; multipart ; encodage) et sonde
depuis le labo (Linux, sans écran) :

```
cargo test  --target x86_64-unknown-linux-gnu --features eframe/x11 -j 2
cargo build --target x86_64-unknown-linux-gnu --features eframe/x11 -j 2
./target/x86_64-unknown-linux-gnu/debug/xer-natif --sonde --xion http://10.0.0.1:8730
```

## Limites v0

- Une fenêtre (une par écran = lancer l'exe une fois par écran avec `--ecran N`) ; le multi-viewport egui viendra après.
- Les emoji des icônes n'existent pas tous dans la police d'egui (Noto Emoji mono) : l'icône n'est affichée que si ses
  glyphes existent, sinon le nom seul.
- Les dossiers ne se déposent pas (fichiers seulement) ; les dépôts sont séquentiels ; 256 Mio max par fichier (cœur).
- Le compteur « M fichiers » du HUD = la somme des `dernier_import.fichiers + sautes` de `/boxions` (ce que le dernier
  import a vu dans le miroir : téléchargés + déjà à jour), pas un comptage du disque ; le nom d'un boxion suit la règle
  du cœur (`[a-z0-9_-]{1,40}`, minuscules) ; « Retirer » retire la déclaration au xion (ce que le cœur fait du dossier sur le
  disque = son contrat, pas le nôtre).
- Le jeton du formulaire part au xion en clair sur le loopback (`POST /boxions`), jamais gardé par le natif.
- Les panneaux sont lus, pas calculés : une valeur qui change sans nouvelle publication du xer web reste figée.
- Non testé sur Windows depuis le labo (pas de Windows ici) : cross-compilé et linké en mingw, API épinglées
  eframe/egui 0.29, ureq 2.

## Relecture adverse (19.09, soir)

- **Fusion des documents** : le bion web publie UN doc par fenêtre (`courant`, `courant-ecranN`, `px-<id>`) ; le natif
  les fusionne (`Snapshot::fusionner` : le plus récent donne l'enveloppe, les ploxions de tous sans doublon, 80 max).
  Avant : seul le doc le plus récent était lu — un `/px/<id>` ouvert masquait tout le reste.
- **`null` toléré** sur `node`, `hud`, `ploxions`, `items`, `elements`, `acts`, `consoles`, `entries` (le bion envoie
  `node: null` sans jOSAppareil ; `#[serde(default)]` ne couvrait que le champ ABSENT → l'instantané entier était ignoré).
- **Jeton** : `--jeton`, sinon env `XER_STORE_TOKEN`, sinon `<home>\etat\jeton.txt` (écrit par le lanceur en mode boxion —
  le natif lancé à part n'hérite pas de l'env). `XION_BUS_TOKEN` (env) → `Authorization: Bearer` sur `/emit`.
- **Un état par écran** : nom d'app `xer-natif-ecranN` pour N ≥ 2 (position de fenêtre, racine, dossier, filtre séparés).
- **`--aide` / `--sonde` en release** : rattachement à la console du parent (`AttachConsole`), sinon rien ne s'affichait
  (`windows_subsystem = "windows"`).
- Filtre HUD sur l'ID du ploxion (le nom HUD ≤ 40 et le nom du panneau ≤ 24 ne coïncidaient pas toujours) ; sous-items
  de liste affichés « label · value ».
- ⚠️ Toujours à faire côté cœur (lot serve.rs) : `cors_dossier` ne couvre pas `/store/` et `poser_cors` n'autorise pas
  `PUT`/`DELETE` → le bion ne peut publier qu'en même origine (page servie par le xion), pas depuis labo.j0bot.ch.
