"""Kadın bacak derisinin arkasındaki dalgalanmayı giderir (30 Ara 2026).
  python duz_bacak.py <girdi integumentary.glb> <çıktı integumentary.glb> [boy=35] [bukum=22]
Bölge: iki bacağın arka ve yan yüzü (diz kapağı, ayak bileği, kalça kıvrımı dışarıda, yumuşak geçiş). Deri orada büzülmesi telafi edilmiş geniş
yumuşatmaya çekilir; kas/kemik/damar payı (fit_deri.PAY) alt sınırdır ve en az BÜKÜLEN alanla sağlanır (sırt sırt iz kalmasın diye).
"""
import os, sys  # noqa: E401
import numpy as np
from scipy.sparse import diags
from scipy.sparse.linalg import splu

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from fit_deri import DERI, DOGAL, DOGAL_RE, KOK, PAY, PAY_DAMAR, SIS, Deri, Yuzey, adlar, basamak, bozuk, coz, glb, laplas, log, normaller, ornekle, yaz_glb  # noqa: E402


def bolge(V, ns):
    y = V[:, 1]
    return basamak(y, -700, -630) * (1 - basamak(y, -190, -115)) * (1 - basamak(ns[:, 2], 0.05, 0.5)) * (np.abs(V[:, 0] + 10) < 230)


def yumusak(L, M, X, b):
    S = coz(L, M, b / 2)
    return np.stack([S.solve(M * S.solve(M * X[:, c])) for c in range(X.shape[1])], 1)


def icbukey(V, F, m):
    """dalga ölçüsü: m bölgesinde, 5 mm yumuşatılmış yüzeyin içbükey (vadi) alan payı ve ortalama eğriliğinin yayılımı (1/m)"""
    L, M = laplas(V, F)
    X = yumusak(L, M, V, 5.0)
    L, M = laplas(X, F)
    H = ((L @ X) * normaller(X, F)).sum(1) / M / 2 * 1000
    return (M * (H < -3))[m].sum() / M[m].sum() * 100, np.sqrt(np.average((H[m] - np.average(H[m], weights=M[m])) ** 2, weights=M[m]))


def main():
    girdi, cikti, *ek = sys.argv[1:]
    a = dict(boy=35.0, bukum=22.0, tur=10)
    for e in ek:
        k, v = e.split("=")
        a[k] = type(a[k])(float(v))
    kok, ad = os.path.join(KOK, "assets/models/female"), adlar()
    parca = {k: (p.astype(float) * 1000, t) for k, p, t in glb(girdi)}
    V, F = parca[DERI["kadin"]]
    dis = np.ones(len(F), bool)  # kadın derisi tek duvar
    L, M = laplas(V, F)
    n = yumusak(L, M, normaller(V, F), 12.0)
    n /= np.linalg.norm(n, axis=1, keepdims=True)
    w = bolge(V, n)
    log(a, f"bölge köşesi {(w > 0).sum()}")
    X1 = yumusak(L, M, V, a["boy"])
    hedef = 2 * X1 - yumusak(L, M, X1, a["boy"])  # büzülme telafisi: 2S - S²
    u0 = ((hedef - V) * n).sum(1) * w
    log(f"hedef kayma {u0.min():.1f} .. {u0.max():.1f} mm")
    r = np.nonzero(w > 0)[0]
    no = np.full(len(V), -1)
    no[r] = np.arange(len(r))
    b4 = a["bukum"] ** 4
    A = (diags(M) + b4 * (L @ diags(1 / M) @ L)).tocsr()[r][:, r]
    Q, m = [], []
    S0 = Deri(V, F, dis)
    for s in SIS:
        for k, p, t in glb(os.path.join(kok, s + ".glb")):
            if k in DOGAL or DOGAL_RE.search(k + " " + ad.get(k, k)):
                continue
            p = p.astype(float) * 1000
            t = t[(p[t][:, :, 1].max(1) > -720) & (p[t][:, :, 1].min(1) < -90)]
            if len(t):
                q = ornekle(p, t, 1.2)[0]
                q = np.concatenate([p[np.unique(t)], q])
                d = S0.isaretli(q)[0]
                q, d = q[d < 25], d[d < 25]
                Q.append(q)
                # girdide payı zaten küçük olan yerde o pay korunur, gerisinde PAY
                m.append(np.minimum(PAY if s in ("muscular", "skeletal") else PAY_DAMAR, np.maximum(d, PAY_DAMAR)))
    Q, m = np.concatenate(Q), np.concatenate(m)
    log(f"engel noktası {len(Q) / 1e6:.2f} M")
    alt, u = np.full(len(V), -np.inf), u0.copy()
    et = np.zeros(len(r), bool)
    for tur in range(a["tur"]):
        VV = V + n * u[:, None]
        s, t, _, b = Deri(VV, F, dis).isaretli(Q)
        v = m - s
        g = F[t]
        x = (v > 0.01) & (w[g].max(1) > 0)
        log(f"tur {tur}: ihlal {x.sum()}, dışarıda {(s < 0).sum()}, en kötü {v[x].max() if x.any() else 0:.2f} mm, kayma {u.min():.1f}..{u.max():.1f}, bozuk {bozuk(V, VV, F).sum()}")
        if not x.any():
            break
        fn = normaller(VV, F)
        for k in range(3):
            j = g[x][:, k]
            c = np.clip((n[j] * fn[j]).sum(1), 0.5, 1)
            np.maximum.at(alt, j, np.where(b[x][:, k] > 0.02, u[j] + v[x] / c + 0.02, -np.inf))
        gr = alt[r] - u0[r]  # e = u - u0 >= gr, en az bükülerek
        var = np.isfinite(gr)
        gr = np.where(var, gr, 0)
        et &= var
        et |= var & (gr > 0)
        for _ in range(12):
            P = np.where(et, 1e6 * M[r], 0)
            e = splu((A + diags(P)).tocsc(), permc_spec="MMD_AT_PLUS_A", options=dict(SymmetricMode=True)).solve(P * gr)
            yeni = var & ((e < gr - 1e-3) | (et & (P * (gr - e) > 0)))
            if (yeni == et).all():
                break
            et = yeni
        u[r] = u0[r] + np.where(var, np.maximum(e, gr), e)
    U = n * u[:, None]
    k = (w > 0.5)
    for ad_, Z in (("önce", V), ("sonra", V + U)):
        x, y = icbukey(Z, F, k)
        log(f"{ad_}: vadi alanı %{x:.1f}, eğrilik yayılımı {y:.1f} 1/m")
    Sd = Yuzey(V, F)
    yeni = {DERI["kadin"]: V + U}
    for k, (p, _) in parca.items():
        if k != DERI["kadin"]:
            _, t, _, b = Sd.yakin(p)
            yeni[k] = p + (U[F[t]] * b[..., None]).sum(1)
    yaz_glb(girdi, cikti, yeni)
    log(f"yazıldı {cikti}; kayma ortanca {np.median(np.abs(u[w > .5])):.1f}, {u.min():.1f}..{u.max():.1f} mm")


if __name__ == "__main__":
    main()
