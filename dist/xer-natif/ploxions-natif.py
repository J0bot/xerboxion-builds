#!/usr/bin/env python3
"""Ce que le cadre en glyphes aura à dessiner pour chaque ploxion du labo (lecture seule : le registre public et les vues).
python3 -I sortes.py <registry.json> <dossier des vues : resources/views/ploxions> > ploxions-natif.json"""
import json, os, re, sys, collections

# du plus exigeant au plus simple : la sorte d'un ploxion = la première qu'il demande
ECHELLE = [
    ("3d",         r"THREE\.|three(\.module)?(\.min)?\.js|three@|WebGLRenderer|getContext\(\s*['\"](webgl2?|experimental-webgl)|babylon|<a-scene|jOS3D|jOSEngine|_jos3d|_moteur3d|_3d_"),
    ("carte",      r"leaflet|L\.tileLayer|maplibre|mapbox-gl|openlayers|\bol\.Map\b|cesium|tile\.openstreetmap|\{z\}/\{x\}/\{y\}|jOSCarte\b|jOSMap\b|_carte_bion|_mappion"),
    ("image",      r"<video|<audio|<img\b|new Image\(|getContext\(\s*['\"]2d|<canvas|jOSplayer|_player_bion|youtube\.com/embed|createObjectURL"),
    ("formulaire", r"<form\b|<input\b|<textarea\b|<select\b|contenteditable"),
    ("jauge",      r"<progress\b|<meter\b|kind:\s*['\"]gauge|_chart_bion|jOSChart|\bChart\(|sparkline"),
    ("liste",      r"<ul\b|<ol\b|<table\b|kind:\s*['\"]list"),
]
# hors dessin : ce qu'un cadre de glyphes ne fait pas seul (le son, les capteurs, une page d'ailleurs, du wasm)
HORS = [
    ("son",       r"AudioContext|webkitAudioContext|new Audio\(|Tone\.|jOSSon|_son_bion"),
    ("capteurs",  r"getUserMedia|navigator\.serial|navigator\.bluetooth|navigator\.usb|requestMIDIAccess|DeviceOrientation|geolocation\."),
    ("page",      r"<iframe\b"),
    ("wasm",      r"WebAssembly\."),
]
DESCRIBE = re.compile(r"describe\s*:\s*function|describe\s*\(\)\s*\{|\.describe\s*=\s*function|describe\s*:\s*\(\s*\)\s*=>")
KIND = re.compile(r"kind\s*:\s*['\"](stat|gauge|action|list|text)['\"]")

INCLUDE = re.compile(r"@include\(\s*'([A-Za-z0-9_.-]+)'")

def vue(nom):
    """resources/views/<nom en points>.blade.php : un @include de la vue, suivi sur un niveau (les bions partagés qu'elle compose)"""
    f = os.path.join(os.path.dirname(os.path.abspath(vues)), *nom.split(".")) + ".blade.php"
    try:
        return open(f, encoding="utf-8", errors="replace").read()
    except OSError:
        return ""

def lire(d):
    t = []
    for racine, _, fichiers in os.walk(d):
        for f in sorted(fichiers):
            if f.endswith((".php", ".js", ".mjs", ".html", ".css")):
                try:
                    t.append(open(os.path.join(racine, f), encoding="utf-8", errors="replace").read())
                except OSError:
                    pass
    s = "\n".join(t)
    return s + "\n" + "\n".join(vue(n) for n in sorted(set(INCLUDE.findall(s))))

reg = json.load(open(sys.argv[1], encoding="utf-8"))
vues = sys.argv[2]
out = []
for p in reg["ploxions"] if isinstance(reg, dict) else reg:
    i = p["id"]
    d = os.path.join(vues, i)
    if not os.path.isdir(d):
        out.append({"id": i, "sorte": "autre", "pourquoi": "pas de vue (" + str(p.get("status")) + ")", "besoins": [], "hors": [], "xui": None})
        continue
    t = lire(d)
    besoins = [n for n, r in ECHELLE if re.search(r, t)]
    hors = [n for n, r in HORS if re.search(r, t)]
    xui = sorted(set(KIND.findall(t))) if DESCRIBE.search(t) else None
    sorte = besoins[0] if besoins else "texte"
    out.append({"id": i, "sorte": sorte, "besoins": besoins, "hors": hors, "xui": xui})

c = collections.Counter(x["sorte"] for x in out)
tete = {"v": 1, "source": "le registre public du labo (/px/registry.json) et ses vues (resources/views/ploxions/<id>/, un niveau de @include)",
        "methode": "des motifs dans le code de chaque vue (une estimation : les bions chargés ailleurs ne sont pas suivis)",
        "ordre": ["3d", "carte", "image", "formulaire", "jauge", "liste", "texte", "autre"],
        "sortes": {k: c.get(k, 0) for k in ["3d", "carte", "image", "formulaire", "jauge", "liste", "texte", "autre"]}}
# une ligne par ploxion : un diff lisible quand la liste se régénère
print("{" + ", ".join(json.dumps(k, ensure_ascii=False) + ": " + json.dumps(v, ensure_ascii=False) for k, v in tete.items()) + ', "ploxions": [')
print(",\n".join(json.dumps(o, ensure_ascii=False) for o in out))
print("]}")
u = collections.Counter(b for x in out for b in x["besoins"])
h = collections.Counter(b for x in out for b in x["hors"])
x = sum(1 for o in out if o["xui"] is not None)
k = collections.Counter(b for o in out if o["xui"] for b in o["xui"])
print("\nsorte (la plus exigeante) :", dict(c), "\nbesoin (chevauchent) :", dict(u), "\nhors dessin :", dict(h), "\ndescribe() :", x, dict(k), file=sys.stderr)
