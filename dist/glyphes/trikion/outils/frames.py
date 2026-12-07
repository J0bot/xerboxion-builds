# La page « xer » du trikion : 42 planches de 1024 x 1024 ; les traits de l'export (svg2traits.py ; visibles.py seulement pour les téléphones) coupés à chaque cadre et
# ramenés à 0..100. Le cadre 39 est à la même place que le 38 : il est exporté à part.
#   python3 -I frames.py xer-pagev.json xer-39v.json xer-frames.json
import sys, json, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from couper import couper
F = json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'cadres-xer.json')))
T, T39 = json.load(open(sys.argv[1])), json.load(open(sys.argv[2]))
X0, Y0 = min(f[2] for f in F), min(f[3] for f in F)
out = {}
for fid, nom, ax, ay in F:
    S, (x0, y0) = (T39, (0, 0)) if fid == 8971 else (T, (ax - X0, ay - Y0))
    R = []
    for t in S:
        for c in couper(t, (x0, y0, x0 + 1024, y0 + 1024)):
            R.append({'pts': [[(p[0] - x0) / 10.24, (p[1] - y0) / 10.24] for p in c['pts']], 'closed': c['closed']})
    out[str(fid)] = {'nom': nom, 'traits': R}
json.dump(out, open(sys.argv[3], 'w'))
