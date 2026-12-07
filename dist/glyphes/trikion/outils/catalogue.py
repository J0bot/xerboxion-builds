# Le catalogue du trikion (docs/glyphes/trikion du labo) : une image par bloc (le rendu de FigCraft, découpé), catalogue.json.
#   python3 -I catalogue.py <dossier des exports> <dossier du catalogue>
# Les exports : tel1.png, tel2.png (les téléphones à l'échelle 2), xer-page.png (la page xer à l'échelle 0,25, son origine au coin du
# premier cadre), xer-39.png (le cadre 39, à part).
import sys, os, json, subprocess
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from blocs import TELEPHONES, LIGNES, CODEC_XER
D, C = sys.argv[1], sys.argv[2]
os.makedirs(os.path.join(C, 'images'), exist_ok=True)
ICI = os.path.dirname(os.path.abspath(__file__))
P = {}
for l in open(os.path.join(ICI, '..', 'planches.txt')):
    if l.startswith('@'): nm, r = l[1:].split(); P[nm] = {'ratio': float(r), 'traits': 0, 'touches': []}; cur = nm
    elif l[:1] in 'FL' and l.strip(): P[cur]['traits'] += 1
    elif l.startswith('T '): P[cur]['touches'].append(l.split()[1])
def crop(src, x, y, w, h, out, k):
    subprocess.run(['convert', src, '-crop', '%dx%d+%d+%d' % (round(w * k), round(h * k), round(x * k), round(y * k)), '+repage', out], check=True)
blocs = []
for b in TELEPHONES:
    x0, y0, x1, y1 = b['rect']; m = 2
    img = 'images/t%s-%s.png' % (b['source'][1], b['nom'])
    crop(os.path.join(D, 'tel%s.png' % b['source'][1]), x0 - m, y0 - m, x1 - x0 + 2 * m, y1 - y0 + 2 * m, os.path.join(C, img), 2)
    blocs.append({'id': b['nom'], 'planche': '@' + b['nom'], 'image': img,
                  'source': {'page': 'desktop', 'telephone': int(b['source'][1]), 'rect': b['rect']},
                  'voit': b['voit'], 'sens': b['sens'], 'ref': b.get('ref'),
                  'codec': {'notation': b['codec'], 'exact': b['codec_exact']} if b.get('codec') else None,
                  'cadre': b.get('cadre'), 'ratio': round(P[b['nom']]['ratio'], 4), 'traits': P[b['nom']]['traits'], 'touches': P[b['nom']]['touches']})
F = json.load(open(os.path.join(ICI, 'cadres-xer.json')))
X0, Y0 = min(f[2] for f in F), min(f[3] for f in F)
xer = []
for fid, nom, ax, ay in F:
    if nom.startswith('Wireframe - '): n = int(nom.split(' - ')[1]); nm = 'xer-%d' % n
    else: n = None; nm = 'zinzin-' + ('1' if fid == 9286 else '2')
    img = 'images/%s.png' % nm
    if fid == 8971: subprocess.run(['cp', os.path.join(D, 'xer-39.png'), os.path.join(C, img)], check=True)
    else: crop(os.path.join(D, 'xer-page.png'), ax - X0, ay - Y0, 1024, 1024, os.path.join(C, img), 0.25)
    ligne = next((l for l in LIGNES if n and l[0] <= n <= l[1]), None)
    e = {'id': nm, 'planche': '@' + nm, 'image': img, 'figma': nom, 'traits': P[nm]['traits']}
    if ligne: e.update(ligne=ligne[2], ref=ligne[3])
    else: e.update(ligne='la spirale carrée (« Tsoin de zinzin »)', ref='docs/glyphes/signification.md §3', alias=['@spirale-carree', '@tsoin-de-zinzin'] if nm == 'zinzin-1' else [])
    if n in CODEC_XER: e['codec'] = {'notation': CODEC_XER[n][0], 'exact': CODEC_XER[n][1]}
    xer.append(e)
xer.sort(key=lambda e: (e['id'].startswith('zinzin'), int(e['id'].split('-')[1])))
lignes = [{'de': 'xer-%d' % a, 'a': 'xer-%d' % b, 'nom': nm, 'ref': r, 'voit': v} for a, b, nm, r, v in LIGNES]
out = {'schema': 'glyphes/trikion/1',
       'source': 'trikion.figcraft, le fichier Figma de RS-7 (3 pages : phone, desktop, xer)',
       'planches': 'xerboxion-rt : dist/glyphes/trikion/planches.txt (les vecteurs, 0 0 100 100), lus par dist/glyphes/src/planches.rs',
       'ecrire': "dans un rice : @nom (une planche), @nom/h (en miroir), @nom:role ; les blocs du codec s'écrivent dans sa notation (p7, o4, k4[p3 p3 p3 p3])",
       'blocs': blocs, 'xer': xer, 'lignes_du_xer': lignes,
       'compte': {'blocs_des_telephones': len(blocs), 'planches_du_xer': len(xer), 'planches': len(P),
                  'codec_exact': sum(1 for b in blocs if b['codec'] and b['codec']['exact']) + sum(1 for e in xer if e.get('codec', {}).get('exact')),
                  'codec_approchant': sum(1 for b in blocs if b['codec'] and not b['codec']['exact']) + sum(1 for e in xer if e.get('codec') and not e['codec']['exact']),
                  'cadre': sum(1 for b in blocs if b['cadre'])}}
json.dump(out, open(os.path.join(C, 'catalogue.json'), 'w'), ensure_ascii=False, indent=1)
print(json.dumps(out['compte']))
