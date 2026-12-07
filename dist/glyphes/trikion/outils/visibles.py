# Les traits masqués dans le Figma (un masque cache une partie d'un groupe) n'existent pas pour l'œil : on garde un trait si au moins la moitié
# de ses points tombe sur du trait dans le rendu PNG de FigCraft (à `marge` pixels près).
#   python3 -I visibles.py traits.json rendu.png echelle dx dy sortie.json [marge]   (pixel = (x - dx) * echelle)
import sys, json, cairo
T = json.load(open(sys.argv[1])); S = cairo.ImageSurface.create_from_png(sys.argv[2])
k, dx, dy = float(sys.argv[3]), float(sys.argv[4]), float(sys.argv[5]); marge = int(sys.argv[7]) if len(sys.argv) > 7 else 2
SEUIL = int(sys.argv[8]) if len(sys.argv) > 8 else 380
W, H, st = S.get_width(), S.get_height(), S.get_stride(); D = S.get_data()
def clair(x, y):
    for j in range(-marge, marge + 1):
        for i in range(-marge, marge + 1):
            u, v = int(x) + i, int(y) + j
            if 0 <= u < W and 0 <= v < H:
                o = v * st + u * 4
                if D[o] + D[o + 1] + D[o + 2] > SEUIL: return True
    return False
G = []
for t in T:
    P = t['pts'] + ([t['pts'][0]] if t.get('closed') else [])
    ech = []
    for a, b in zip(P, P[1:]):
        n = max(1, int(((b[0] - a[0]) ** 2 + (b[1] - a[1]) ** 2) ** 0.5 * k / 3))
        ech += [(a[0] + (b[0] - a[0]) * s / n, a[1] + (b[1] - a[1]) * s / n) for s in range(n)]
    if not ech: continue
    vus = sum(clair((x - dx) * k, (y - dy) * k) for x, y in ech)
    if vus >= 0.5 * len(ech): G.append(t)
json.dump(G, open(sys.argv[6], 'w')); print(len(T), '->', len(G))
