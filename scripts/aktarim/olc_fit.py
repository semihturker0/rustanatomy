"""Fit deri adayının biçim denetimi (çözücüden ayrı; DENEME-1.md şart 5-9 + hacim ve çevre).
  python olc_fit.py <erkek|kadin> <aday integumentary.glb> [...]
Çevre: gerdirilmiş şerit (kesitin dışbükey zarfı); modelin kendi ölçüsüdür, bir kişinin ölçüsü değil.
"""
import os, sys  # noqa: E401
import numpy as np
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components
from scipy.spatial import ConvexHull

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from fit_deri import KOK, Bolge, cukur, noktalar  # noqa: E402
from olc_yuzey import DERI, Deri, adlar, duvar, glb  # noqa: E402
from yuzey import Yuzey  # noqa: E402


def kesit(V, F, o, n):
    """düzlem (o, n) kesitinin parçaları: her biri (nokta kümesi)"""
    n = n / np.linalg.norm(n)
    s = (V - o) @ n
    f = F[(s[F].min(1) < 0) & (s[F].max(1) >= 0)]
    P, E = [], []
    for i, j in ((0, 1), (1, 2), (2, 0)):
        a, b = np.minimum(f[:, i], f[:, j]), np.maximum(f[:, i], f[:, j])
        m = (s[a] < 0) != (s[b] < 0)
        t = s[a] / np.where(m, s[a] - s[b], 1)
        P.append(V[a] + (V[b] - V[a]) * t[:, None]); E.append(np.where(m, a * len(V) + b, -1))  # noqa: E702
    P, E = np.stack(P, 1), np.stack(E, 1)
    k = E >= 0
    u, inv = np.unique(E[k], return_inverse=True)
    q = np.zeros((len(u), 3)); q[inv] = P[k]  # noqa: E702
    e = inv.reshape(-1, 2)
    c, l = connected_components(coo_matrix((np.ones(len(e)), e.T), (len(u),) * 2), directed=False)
    x = np.linalg.svd(np.eye(3) - np.outer(n, n))[0][:, :2]
    return [(q[l == i], (q[l == i]) @ x) for i in range(c) if (l == i).sum() > 5]


def cevre(V, F, o, n):
    """o noktasına en yakın kesit parçasının şerit çevresi, cm"""
    K = kesit(V, F, o, n)
    if not K:
        return np.nan
    q = min(K, key=lambda k: np.linalg.norm(k[0].mean(0) - o))[1]
    h = q[ConvexHull(q).vertices]
    return np.linalg.norm(h - np.roll(h, 1, 0), axis=1).sum() / 10


def hacim(S):
    A = S.W[S.G]
    return np.einsum("ij,ij->i", A[:, 0], np.cross(A[:, 1], A[:, 2])).sum() / 6e6


def duzlemler(beden, kok):
    ad = adlar()
    K = {}
    for k, p, _ in glb(os.path.join(kok, "skeletal.glb")):
        K[(ad.get(k, k) if beden == "erkek" else k).lower()] = p.astype(float) * 1000
    b = lambda *w: np.concatenate([p for n, p in K.items() if any(x in n for x in w)])  # noqa: E731
    out = {}
    if beden == "erkek":
        T = {i: K[n] for i, n in ((4, "fourth thoracic vertebra"), (8, "eighth thoracic vertebra")) if n in K}
        hum, fem = b("left humerus"), b("left femur")
        bel, gogus = b("third lumbar vertebra", "fourth lumbar vertebra")[:, 1].mean(), T[8][:, 1].mean() if 8 in T else 1220
    else:
        hum, fem = b("humerus_left"), b("left_bone_femur", "femur_left")
        bel, gogus = b("vertebra_l3", "vertebra_l4")[:, 1].mean(), b("vertebra_t8")[:, 1].mean()
    kal = np.concatenate([fem])[:, 1].max() - 45
    orta = np.array([0, 0, b("vertebra")[:, 2].mean() + 60])
    y = np.array([0, 1.0, 0])
    for n, h in (("göğüs", gogus), ("bel", bel), ("kalça", kal)):
        out[n] = (orta * [1, 0, 1] + y * h, y)
    for n, p, w in (("uyluk", fem, .55), ("üst kol", hum, .25 if beden == "erkek" else .5)):
        c = p.mean(0); e = np.linalg.svd(p - c, full_matrices=False)[2][0]  # noqa: E702
        s = (p - c) @ e
        if e[1] < 0:
            e, s = -e, -s
        out[n] = (c + e * (s.min() + w * (s.max() - s.min())), e)
    return out


def aynali(V, S):
    x0 = 0.5 * (V[:, 0].min() + V[:, 0].max())
    kd = np.unique(S.G)
    kd = kd[kd < len(V)]
    return min(S.d.yakin(V[kd] * [-1, 1, 1] + [2 * (x0 + k), 0, 0])[0].mean() for k in np.arange(-12, 13, 3))


def main():
    beden, *aday = sys.argv[1:]
    kok = os.path.join(KOK, "assets/models" + ("/female" if beden == "kadin" else ""))
    oku = lambda y: next((p.astype(float) * 1000, t) for k, p, t in glb(y) if k == DERI[beden])  # noqa: E731
    V0, F = oku(os.path.join(kok, "integumentary.glb"))
    dis = duvar(beden, V0, F)
    kd = np.unique(F[dis])
    B = Bolge(beden, kok).agirlik(V0[kd])
    D = duzlemler(beden, kok)
    N = noktalar(beden, V0[kd])
    uclar = dict(zip(("göbek", "meme ucu sağ", "meme ucu sol"), [kd[np.linalg.norm(V0[kd] - c, axis=1).argmin()] for c in N]))
    fn0 = np.cross(V0[F[:, 1]] - V0[F[:, 0]], V0[F[:, 2]] - V0[F[:, 0]])
    ilk = None
    for y in [os.path.join(kok, "integumentary.glb")] + aday:
        V, F1 = oku(y)
        assert (F1 == F).all() and len(V) == len(V0)
        S = Deri(V, F, dis)
        kes, isr = Yuzey(V, F).kesisen()
        fn = np.cross(V[F[:, 1]] - V[F[:, 0]], V[F[:, 2]] - V[F[:, 0]])
        a = np.linalg.norm(fn0, axis=1) / 2
        t = ((fn * fn0).sum(1) < 0) & (a > 0.01) & (np.linalg.norm(fn, axis=1) / 2 > 0.01)
        r = dict(hacim=hacim(S), **{k: cevre(S.W, S.G, *v) for k, v in D.items()})
        ilk = ilk or r
        print(f"== {y}")
        print("  kesişen çift", kes, V[F[isr]].mean((0, 1)).round().tolist() if kes else "", "| ters üçgen dış", int((t & dis).sum()), "iç", int((t & ~dis).sum()), V[F[t]].mean(1).round()[:4].tolist())
        k = np.linalg.norm(V[kd] - V0[kd], axis=1)
        print("  korunan bölge kayması mm (%99 / en çok):", " | ".join(f"{n} {np.quantile(k[w < 0.02], .99):.2f} / {k[w < 0.02].max():.2f}" for n, w in B.items()))
        print("  yerel derinlik mm:", " | ".join(f"{n} {cukur(V[kd], V[i]):.2f}" for n, i in uclar.items()))
        print(f"  sol-sağ fark {aynali(V, S):.2f} mm")
        print("  " + " | ".join(f"{n} {x:.1f} ({(x / ilk[n] - 1) * 100:+.1f}%)" for n, x in r.items()), "(L, cm)")


if __name__ == "__main__":
    main()
