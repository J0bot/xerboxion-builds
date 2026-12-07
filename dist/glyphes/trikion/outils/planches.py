# Les planches du trikion : les vecteurs de son Figma (exportés en SVG par FigCraft, puis svg2traits.py) normalisés dans 0 0 100 100,
# écrits dans ../planches.txt (lu par src/planches.rs, embarqué dans le crate et dans le wasm du terminal).
#   python3 -I planches.py <dossier des exports>   (tel1v.json, tel2v.json : les traits des deux téléphones ; xer-frames.json : les planches de la page xer)
# Le format : « @nom ratio » (largeur / hauteur), puis une ligne par trait, « F » fermé ou « L » ouvert, des points x,y (0 à 100, au dixième),
# et « T nom x0,y0,x1,y1 » une touche (une case qui répond au clavier).
import sys, json, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from couper import couper
from blocs import TELEPHONES, LIGNES
D = sys.argv[1]
T = {'t1': json.load(open(os.path.join(D, 'tel1v.json'))), 't2': json.load(open(os.path.join(D, 'tel2v.json')))}
XF = json.load(open(os.path.join(D, 'xer-frames.json')))
def dp(P, e):
    if len(P) < 3: return P
    a, b = P[0], P[-1]; dx, dy = b[0] - a[0], b[1] - a[1]; L = (dx * dx + dy * dy) ** 0.5
    def d(p):
        if L < 1e-9: return ((p[0] - a[0]) ** 2 + (p[1] - a[1]) ** 2) ** 0.5
        return abs(dy * (p[0] - a[0]) - dx * (p[1] - a[1])) / L
    i, m = max(((i, d(P[i])) for i in range(1, len(P) - 1)), key=lambda x: x[1])
    if m <= e: return [a, b]
    return dp(P[:i + 1], e)[:-1] + dp(P[i:], e)
def simplifier(t):
    P = t['pts']
    if t['closed']:
        # un contour fermé : le couper en deux au point le plus loin du premier, simplifier chaque moitié
        j = max(range(len(P)), key=lambda k: (P[k][0] - P[0][0]) ** 2 + (P[k][1] - P[0][1]) ** 2)
        Q = dp(P[:j + 1], 0.12)[:-1] + dp(P[j:] + [P[0]], 0.12)[:-1]
        return Q if len(Q) >= 3 else P
    return dp(P, 0.12)
def n(v): s = ('%.1f' % v).rstrip('0').rstrip('.'); return '0' if s in ('-0', '') else s
def ecrire(out, nom, ratio, traits, touches=()):
    out.append('@%s %s' % (nom, ('%.4f' % ratio).rstrip('0')))
    vus = set()
    for t in traits:
        P = simplifier(t)
        l = ('F ' if t['closed'] else 'L ') + ' '.join(n(p[0]) + ',' + n(p[1]) for p in P)
        if l in vus: continue
        vus.add(l); out.append(l)
    for nm, r in touches: out.append('T %s %s' % (nm, ','.join(n(v) for v in r)))
out = ['# Les planches du trikion (le fichier Figma de RS-7) : ses vecteurs, normalisés dans 0 0 100 100 (x et y chacun de 0 à 100 ; le ratio',
       '# largeur / hauteur après le nom). Généré par outils/planches.py depuis les exports de FigCraft : ne pas éditer à la main.',
       '# Les deux téléphones de la page « desktop » (blocs.py), puis les planches de la page « xer » (xer-1 à xer-40, zinzin-1 et zinzin-2).']
stat = {}
for b in TELEPHONES:
    x0, y0, x1, y1 = b['rect']; w, h = x1 - x0, y1 - y0
    R = []
    for t in T[b['source']]:
        xs = [p[0] for p in t['pts']]; ys = [p[1] for p in t['pts']]
        bb = (min(xs), min(ys), max(xs), max(ys))
        if b.get('dans'):
            if not (bb[0] >= x0 - 1 and bb[2] <= x1 + 1 and bb[1] >= y0 - 1 and bb[3] <= y1 + 1): continue
        else:
            cx, cy = (bb[0] + bb[2]) / 2, (bb[1] + bb[3]) / 2
            if not (x0 - 0.5 <= cx <= x1 + 0.5 and y0 - 0.5 <= cy <= y1 + 0.5): continue
        for c in couper(t, (x0 - 1, y0 - 1, x1 + 1, y1 + 1)):
            R.append({'pts': [[min(100, max(0, (p[0] - x0) / w * 100)), min(100, max(0, (p[1] - y0) / h * 100))] for p in c['pts']], 'closed': c['closed']})
    tou = [(nm, [(r[0] - x0) / w * 100, (r[1] - y0) / h * 100, (r[2] - x0) / w * 100, (r[3] - y0) / h * 100]) for nm, r in b.get('touches', [])]
    ecrire(out, b['nom'], w / h, R, tou); stat[b['nom']] = len(R)
for fid, f in XF.items():
    nom = f['nom']
    if nom.startswith('Wireframe - '): nm = 'xer-' + nom.split(' - ')[1]
    else: nm = 'zinzin-' + ('1' if fid == '9286' else '2')
    ecrire(out, nm, 1.0, f['traits']); stat[nm] = len(f['traits'])
dest = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'planches.txt')
open(dest, 'w').write('\n'.join(out) + '\n')
print(len(stat), 'planches,', sum(stat.values()), 'traits,', os.path.getsize(dest), 'octets')
