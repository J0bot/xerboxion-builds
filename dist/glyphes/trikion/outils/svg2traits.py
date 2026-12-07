# SVG (export FigCraft : M L C Z, transform matrix) -> traits en polylignes, JSON. Ignore defs, mask, clipPath, les fonds remplis.
#   python3 -I svg2traits.py dessin.svg traits.json [--occulter] [--masquer]
# --occulter : un fond sombre (le #0D0000 de ses triangles) cache ce qui est dessous ; chaque trait est coupé par les fonds posés APRÈS
# lui dans l'ordre du dessin (le téléphone 2 : un triangle rempli, puis son contour, puis le triangle suivant par-dessus).
# --masquer : un groupe sous mask="url(#id)" ne garde de ses traits que ce qui tombe dans les formes du masque (le @losange-trions :
# des contours entiers coupés par un triangle).
import sys, json, re, math
import xml.etree.ElementTree as ET
NS = '{http://www.w3.org/2000/svg}'
def mat(t):
    m = [1,0,0,1,0,0]
    for a in re.findall(r'matrix\(([^)]*)\)', t or ''):
        v = [float(x) for x in re.split(r'[ ,]+', a.strip())]
        m = mul(m, v)
    for a in re.findall(r'translate\(([^)]*)\)', t or ''):
        v = [float(x) for x in re.split(r'[ ,]+', a.strip())] + [0]
        m = mul(m, [1,0,0,1,v[0],v[1]])
    return m
def mul(a, b):
    return [a[0]*b[0]+a[2]*b[1], a[1]*b[0]+a[3]*b[1], a[0]*b[2]+a[2]*b[3], a[1]*b[2]+a[3]*b[3], a[0]*b[4]+a[2]*b[5]+a[4], a[1]*b[4]+a[3]*b[5]+a[5]]
def ap(m, p):
    return [m[0]*p[0]+m[2]*p[1]+m[4], m[1]*p[0]+m[3]*p[1]+m[5]]
def chemin(d, m):
    tok = re.findall(r'[MLCZ]|-?[0-9]*\.?[0-9]+(?:e-?[0-9]+)?', d)
    out, cur, i, cmd, start = [], None, 0, None, None
    def num():
        nonlocal i
        v = float(tok[i]); i += 1; return v
    while i < len(tok):
        t = tok[i]
        if t in 'MLCZ':
            cmd = t; i += 1
            if t == 'Z':
                if cur: cur['closed'] = True; out.append(cur); cur = None
                continue
        if cmd == 'M':
            if cur and len(cur['pts']) > 1: out.append(cur)
            p = [num(), num()]; cur = {'pts': [p], 'closed': False}; start = p; cmd = 'L'
        elif cmd == 'L':
            p = [num(), num()]
            if cur is None: cur = {'pts': [start or p], 'closed': False}
            cur['pts'].append(p)
        elif cmd == 'C':
            p1 = [num(), num()]; p2 = [num(), num()]; p3 = [num(), num()]
            p0 = cur['pts'][-1]
            L = math.dist(p0, p1) + math.dist(p1, p2) + math.dist(p2, p3)
            n = max(3, min(24, int(L / 3)))
            for k in range(1, n + 1):
                s = k / n; u = 1 - s
                cur['pts'].append([u*u*u*p0[0] + 3*u*u*s*p1[0] + 3*u*s*s*p2[0] + s*s*s*p3[0], u*u*u*p0[1] + 3*u*u*s*p1[1] + 3*u*s*s*p2[1] + s*s*s*p3[1]])
        else:
            i += 1
    if cur and len(cur['pts']) > 1: out.append(cur)
    for c in out:
        c['pts'] = [ap(m, p) for p in c['pts']]
        if c['closed'] and len(c['pts']) > 2 and math.dist(c['pts'][0], c['pts'][-1]) < 1e-6: c['pts'].pop()
    return out
traits = []
fonds = []
ordre = [0]
masques = {}
MASQUER = '--masquer' in sys.argv[3:]
def formes_du_masque(mk):
    P = []
    def w(e, m):
        m2 = mul(m, mat(e.get('transform')))
        if e.tag == NS + 'path' and (e.get('fill') or '#000000').upper() == '#FFFFFF':
            P.extend(c['pts'] for c in chemin(e.get('d', ''), m2) if len(c['pts']) > 2)
        for k in e: w(k, m2)
    for k in mk: w(k, [1,0,0,1,0,0])
    return P
def aire(P):
    return sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(P, P[1:] + P[:1])) / 2
def convexe(Q):
    sg = [(b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]) for a, b, c in zip(Q, Q[1:] + Q[:1], Q[2:] + Q[:2])]
    return all(v >= -1e-9 for v in sg) or all(v <= 1e-9 for v in sg)
def decoupe(P, Q):
    # Sutherland-Hodgman : le polygone P coupé par le polygone convexe Q
    if aire(Q) < 0: Q = Q[::-1]
    for a, b in zip(Q, Q[1:] + Q[:1]):
        if not P: break
        dedans_ = lambda p: (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) >= 0
        def x(p, q):
            d1 = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]); d2 = (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0])
            t = d1 / (d1 - d2); return [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]
        R = []
        for p, q in zip(P, P[1:] + P[:1]):
            if dedans_(q):
                if not dedans_(p): R.append(x(p, q))
                R.append(q)
            elif dedans_(p): R.append(x(p, q))
        P = R
    return P
def marche(e, m, clip=None):
    tag = e.tag.replace(NS, '')
    if tag in ('defs', 'mask', 'clipPath', 'pattern', 'image', 'use'): return
    m2 = mul(m, mat(e.get('transform')))
    mm = re.search(r'url\(#([^)]+)\)', e.get('mask') or '')
    if mm and masques.get(mm.group(1)): clip = masques[mm.group(1)]
    if tag == 'path':
        ordre[0] += 1
        s = e.get('stroke')
        if s and s != 'none':
            for c in chemin(e.get('d', ''), m2):
                c['w'] = float(e.get('stroke-width', '1')); c['col'] = s; c['masque'] = False; c['z'] = ordre[0]
                if clip: c['clip'] = clip
                traits.append(c)
        f = e.get('fill')
        if f and f.startswith('#') and len(f) == 7 and sum(int(f[i:i+2], 16) for i in (1, 3, 5)) < 96 and e.get('fill-opacity', '1') == '1':
            for c in chemin(e.get('d', ''), m2):
                if len(c['pts']) > 2: fonds.append((ordre[0], c['pts']))
        if f and f.startswith('#') and len(f) == 7 and sum(int(f[i:i+2], 16) for i in (1, 3, 5)) > 384:
            # un trait vectorisé (le contour d'un trait, deux sous-chemins à 2 px) : un seul contour par paire
            gard = []
            cs = chemin(e.get('d', ''), m2)
            if MASQUER and clip and all(convexe(Q) for Q in clip):
                # une bande remplie sous un masque : la bande elle-même est coupée par les formes du masque
                cs = [{'pts': R, 'closed': True} for c in cs for Q in clip for R in [decoupe(c['pts'], Q)] if len(R) > 2 and abs(aire(R)) > 0.5]
                cl = None
            else: cl = clip
            for c in cs:
                xs = [q[0] for q in c['pts']]; ys = [q[1] for q in c['pts']]; bb = (min(xs), min(ys), max(xs), max(ys))
                if any(all(abs(bb[k] - g[k]) < 5 for k in range(4)) for g in gard): continue
                gard.append(bb); c['closed'] = True; c['w'] = 2.0; c['col'] = f; c['masque'] = False; c['z'] = ordre[0]
                if cl: c['clip'] = cl
                traits.append(c)
    for k in e: marche(k, m2, clip)
def dedans(P, x, y):
    r, j = False, len(P) - 1
    for i in range(len(P)):
        if (P[i][1] > y) != (P[j][1] > y) and x < (P[j][0] - P[i][0]) * (y - P[i][1]) / (P[j][1] - P[i][1]) + P[i][0]: r = not r
        j = i
    return r
def bord(P, x, y):
    d = 1e9
    for a, b in zip(P, P[1:] + P[:1]):
        dx, dy = b[0] - a[0], b[1] - a[1]; L = dx * dx + dy * dy
        t = 0 if L == 0 else max(0, min(1, ((x - a[0]) * dx + (y - a[1]) * dy) / L))
        d = min(d, math.hypot(x - a[0] - t * dx, y - a[1] - t * dy))
    return d
def coupes(p, q, P):
    ts = [0.0, 1.0]; rx, ry = q[0] - p[0], q[1] - p[1]
    for a, b in zip(P, P[1:] + P[:1]):
        sx, sy = b[0] - a[0], b[1] - a[1]; den = rx * sy - ry * sx
        if abs(den) < 1e-12: continue
        t = ((a[0] - p[0]) * sy - (a[1] - p[1]) * sx) / den; u = ((a[0] - p[0]) * ry - (a[1] - p[1]) * rx) / den
        if 0 < t < 1 and 0 <= u <= 1: ts.append(t)
    return sorted(ts)
def trancher(t, Qs, cache):
    # coupe le trait t aux bords des polygones Qs ; jette les morceaux dont le milieu est cache(m) ; None = rien à couper
    P = t['pts'] + ([t['pts'][0]] if t['closed'] else [])
    morceaux, cur = [], []
    for p, q in zip(P, P[1:]):
        ts = sorted(set(sum((coupes(p, q, Q) for Q in Qs), [])))
        for t0, t1 in zip(ts, ts[1:]):
            if t1 - t0 < 1e-9: continue
            a = [p[0] + (q[0] - p[0]) * t0, p[1] + (q[1] - p[1]) * t0]; b = [p[0] + (q[0] - p[0]) * t1, p[1] + (q[1] - p[1]) * t1]
            if cache(((a[0] + b[0]) / 2, (a[1] + b[1]) / 2)):
                if len(cur) > 1: morceaux.append(cur)
                cur = []
            else:
                if cur and math.dist(cur[-1], a) < 1e-6: cur.append(b)
                else:
                    if len(cur) > 1: morceaux.append(cur)
                    cur = [a, b]
    if len(cur) > 1: morceaux.append(cur)
    if len(morceaux) == 1 and t['closed'] and math.dist(morceaux[0][0], morceaux[0][-1]) < 1e-6 and len(morceaux[0]) >= len(P):
        return [t]
    if t['closed'] and len(morceaux) > 1 and math.dist(morceaux[0][0], morceaux[-1][-1]) < 1e-6:
        morceaux[0] = morceaux.pop()[:-1] + morceaux[0]
    return [dict(t, pts=M, closed=False) for M in morceaux if sum(math.dist(u, v) for u, v in zip(M, M[1:])) >= 1.0]
def bboite(P):
    return (min(x for x, _ in P), min(y for _, y in P), max(x for x, _ in P), max(y for _, y in P))
def occulter(T, F, tol=0.6):
    bbF = [(z, P, bboite(P)) for z, P in F]
    out = []
    for t in T:
        xs = [x for x, _ in t['pts']]; ys = [y for _, y in t['pts']]
        dessus = [(Q, b) for z, Q, b in bbF if z > t['z'] and b[0] < max(xs) and b[2] > min(xs) and b[1] < max(ys) and b[3] > min(ys)]
        if not dessus: out.append(t); continue
        out += trancher(t, [Q for Q, _ in dessus], lambda m: any(bb[0] <= m[0] <= bb[2] and bb[1] <= m[1] <= bb[3] and dedans(Q, *m) and bord(Q, *m) > tol for Q, bb in dessus))
    return out
def masquer(T, tol=0.6):
    # ne garde que ce qui est dans (ou à tol du bord de) une des formes du masque
    out = []
    for t in T:
        Qs = t.pop('clip', None)
        if not Qs: out.append(t); continue
        out += trancher(t, Qs, lambda m: not any(dedans(Q, *m) or bord(Q, *m) <= tol for Q in Qs))
    return out
root = ET.parse(sys.argv[1]).getroot()
for mk in root.iter(NS + 'mask'): masques[mk.get('id')] = formes_du_masque(mk)
marche(root, [1,0,0,1,0,0])
if MASQUER:
    n = len(traits); traits = masquer(traits); print('masques :', n, '->', len(traits), 'traits')
else:
    for t in traits: t.pop('clip', None)
if '--occulter' in sys.argv[3:]:
    n = len(traits); traits = occulter(traits, fonds); print(len(fonds), 'fonds :', n, '->', len(traits), 'traits')
json.dump(traits, open(sys.argv[2], 'w'))
print(len(traits), 'traits')
