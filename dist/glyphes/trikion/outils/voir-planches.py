import sys, cairo
P = {}; cur = None; ordre = []
for l in open(sys.argv[1]):
    l = l.strip()
    if not l or l[0] == '#': continue
    if l[0] == '@': nm, r = l[1:].split(); cur = P[nm] = {'r': float(r), 't': [], 'T': []}; ordre.append(nm)
    elif l[0] in 'FL': cur['t'].append((l[0] == 'F', [tuple(map(float, q.split(','))) for q in l[2:].split()]))
    elif l[0] == 'T': _, nm, r = l.split(); cur['T'].append(list(map(float, r.split(','))))
noms = sys.argv[3].split(',') if len(sys.argv) > 3 else ordre
H = 120; col = 6; cw = 300
s = cairo.ImageSurface(cairo.FORMAT_RGB24, col * cw, ((len(noms) + col - 1) // col) * (H + 30)); c = cairo.Context(s)
c.set_source_rgb(.05, 0, 0); c.paint()
for i, nm in enumerate(noms):
    p = P[nm]; h = H; w = h * p['r']
    if w > cw - 10: w = cw - 10; h = w / p['r']
    ox, oy = (i % col) * cw + 5, (i // col) * (H + 30) + 22
    c.set_source_rgb(1, 1, .3); c.set_font_size(12); c.move_to(ox, oy - 6); c.show_text(nm)
    c.set_source_rgb(.98, .94, .96); c.set_line_width(1)
    for f, pts in p['t']:
        c.move_to(ox + pts[0][0] / 100 * w, oy + pts[0][1] / 100 * h)
        for q in pts[1:]: c.line_to(ox + q[0] / 100 * w, oy + q[1] / 100 * h)
        if f: c.close_path()
        c.stroke()
    c.set_source_rgb(.3, .9, .5)
    for r in p['T']: c.rectangle(ox + r[0] / 100 * w, oy + r[1] / 100 * h, (r[2] - r[0]) / 100 * w, (r[3] - r[1]) / 100 * h); c.stroke()
s.write_to_png(sys.argv[2])
