# couper un trait (polyligne) à un rectangle : les morceaux dedans (Liang-Barsky par segment)
def seg(p, q, r):
    x0, y0, x1, y1 = r; t0, t1 = 0.0, 1.0; dx, dy = q[0] - p[0], q[1] - p[1]
    for a, b in ((-dx, p[0] - x0), (dx, x1 - p[0]), (-dy, p[1] - y0), (dy, y1 - p[1])):
        if a == 0:
            if b < 0: return None
        else:
            t = b / a
            if a < 0:
                if t > t1: return None
                t0 = max(t0, t)
            else:
                if t < t0: return None
                t1 = min(t1, t)
    return [p[0] + t0 * dx, p[1] + t0 * dy], [p[0] + t1 * dx, p[1] + t1 * dy]
def couper(t, r, eps=0.01):
    P = t['pts']; ferme = t.get('closed')
    if all(r[0] - eps <= p[0] <= r[2] + eps and r[1] - eps <= p[1] <= r[3] + eps for p in P): return [t]
    segs = list(zip(P, P[1:] + ([P[0]] if ferme else [])))
    out, cur = [], None
    for p, q in segs:
        s = seg(p, q, r)
        if s is None:
            if cur: out.append(cur); cur = None
            continue
        a, b = s
        if cur and abs(cur[-1][0] - a[0]) < 1e-6 and abs(cur[-1][1] - a[1]) < 1e-6: cur.append(b)
        else:
            if cur: out.append(cur)
            cur = [a, b]
        if abs(b[0] - q[0]) > 1e-6 or abs(b[1] - q[1]) > 1e-6: out.append(cur); cur = None
    if cur: out.append(cur)
    return [{'pts': o, 'closed': False} for o in out if len(o) > 1 and max(abs(o[0][0] - o[-1][0]), abs(o[0][1] - o[-1][1]), len(o) - 2) > 0.3]
