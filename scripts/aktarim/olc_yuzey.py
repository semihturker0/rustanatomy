"""Deri taşması, YÜZEYDEN ölçüm (29 Ara 2026). olc_tum.py yalnız köşelere ve 2 mm ızgaraya bakar; bu betik iç yapıların üçgen içlerini de
`--aralik` mm'de bir örnekler ve derinin DIŞ duvarının ÜÇGENLERİNE gerçek işaretli uzaklığı (+ içeride) alır. Izgara yok.
  python olc_yuzey.py <models klasörü> <erkek|kadin> [--deri aday/integumentary.glb] [--ic mm] [--json çıktı] [--aralik 1.0]
--ic: sınama; deri dış duvarı bilerek içeri alınır.
"""
import argparse, json, os, re, sys, time  # noqa: E401
import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from carpisma_glb import glb  # noqa: E402
from yuzey import YON, Yuzey, dis_duvar, ornekle  # noqa: E402

SIS = "muscular skeletal nervous cardiovascular respiratory digestive urinary reproductive sensory endocrine other".split()
DERI = dict(erkek="FMA7163", kadin="HRA:VH_F_skin")
# doğal olarak deride/deri dışında duran parçalar: dış kulak, göz ve kapakları, dudak, burun ucu değil; meme ucu/areola; penis/skrotum
DOGAL = {"FMA52781", "FMA59816", "FMA54237", "FMA54241", "FMA54319"}
DOGAL_RE = re.compile(r"nipple|areola|cornea|conjunctiva|sclera|eyeball|iris|retina|lens|choroid|corona ciliaris|eyelid|lacrimal|eyebrow|hair|nail|penis|scrot|glans|prepuce|external ear|auricle|\blip\b|cavernos|spongios", re.I)


def adlar():
    p = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../assets/parts.json")
    return {x["fma"]: x["name"] for x in json.load(open(p))}


def duvar(beden, V, F):
    """dis_duvar, önbellekli (yayındaki deri için)"""
    y = os.path.join(os.path.dirname(os.path.abspath(__file__)), f"../../data/raw/deri/fit/dis-{beden}.npz")
    if os.path.exists(y):
        z = np.load(y)
        if z["V"].shape == V.shape and np.allclose(z["V"], V, atol=1e-3) and len(z["dis"]) == len(F):
            return z["dis"]
    d = dis_duvar(V, F)[0]
    np.savez_compressed(y, V=V.astype(np.float32), dis=d)
    return d


def normaller(V, F):
    fn = np.cross(V[F[:, 1]] - V[F[:, 0]], V[F[:, 2]] - V[F[:, 0]])
    n = np.stack([sum(np.bincount(F[:, k], fn[:, c], len(V)) for k in range(3)) for c in range(3)], 1)
    return n / np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)


def kapak(F, dis):
    """Dış duvarın açık halkaları (erkekte iki göz açıklığı): kenar listesi [(halka köşeleri sırayla)]"""
    G = F[dis]
    e = np.concatenate([G[:, [0, 1]], G[:, [1, 2]], G[:, [2, 0]]])
    n = int(F.max()) + 1
    tek = e[~np.isin(e[:, 0] * n + e[:, 1], e[:, 1] * n + e[:, 0])]
    sonra, H = dict(tek[:, ::-1].tolist()), []
    while sonra:
        b, x = sonra.popitem()
        h = [b]
        while x != b:
            h.append(x)
            x = sonra.pop(x)
        H.append(np.array(h))
    return H


class Deri:
    """Derinin dış duvarı, göz açıklıkları yelpazeyle kapatılmış: tek kapalı yüzey, içi = gövde."""

    def __init__(self, V, F, dis=None):
        self.V, self.F = V, F
        self.dis = dis_duvar(V, F)[0] if dis is None else dis
        self.no = np.nonzero(self.dis)[0]
        W, G = [V], [F[self.dis]]
        for h in kapak(F, self.dis):
            G.append(np.c_[h, np.roll(h, -1), np.full(len(h), sum(map(len, W)))])
            W.append(V[h].mean(0, keepdims=True))
        self.W, self.G = np.concatenate(W), np.concatenate(G)
        self.no = np.r_[self.no, np.full(len(self.G) - len(self.no), -1)]  # -1: kapak
        self.d = Yuzey(self.W, self.G)
        self.goz = self.W[len(V):]  # açıklık merkezleri

    def goz_disi(self, Q):
        """göz açıklığından 32 mm'den uzak: göz çevresinde kapak yapay yüzeydir, göz kasları/göz küresi ölçülmez"""
        k = np.ones(len(Q), bool)
        for g in self.goz:
            k &= ((Q - g) ** 2).sum(1) > 32 ** 2
        return k

    def isaretli(self, Q):
        """+ içeride (mm), en yakın dış duvar üçgeni (-1 kapak), noktası, barisentrik. En yakın nokta üçgenin İÇİNDEyse işaret o üçgenin
        normalinden (kapalı ağda kesindir); kenar/köşedeyse sarım sayısından."""
        Q = np.asarray(Q, np.float64)
        D, t, y, b = self.d.yakin(Q)
        A = self.W[self.G[t]]
        fn = np.cross(A[:, 1] - A[:, 0], A[:, 2] - A[:, 0])
        ic = ((Q - y) * fn).sum(1) < 0
        q = np.nonzero((b.min(1) < 1e-7) | (D < 1e-6))[0]
        if len(q):
            ic[q] = self.d.icte(Q[q])
        return np.where(ic, D, -D), self.no[t], y, b


def olc(kok, beden, V, F, dis, aralik=1.0, sistemler=SIS, yaz=lambda x: print(x, flush=True)):
    ad = adlar()
    S = Deri(V, F, dis)
    R = []
    for s in sistemler:
        L = [(k, p.astype(float) * 1000, t) for k, p, t in glb(os.path.join(kok, s + ".glb"))]
        pay = []
        for k, p, t in L:
            # yalnız deriye 12 mm'den yakın üçgenleri sık örnekle (derindekilerin payı zaten büyük)
            d0 = S.d.yakin(p)[0]
            uz = np.linalg.norm(p[t] - p[t].mean(1, keepdims=True), axis=2).max(1)
            yk = d0[t].min(1) - uz * 2 < 12
            sk = np.full(len(p), 99.0)
            q = d0 < 40
            if not q.any():
                q[:] = True
            sk[q] = S.isaretli(p[q])[0]
            sk[~q] = d0[~q]  # deriye uzak: içeride sayılır
            sk[~S.goz_disi(p)] = 99.0
            r = dict(sistem=s, anahtar=k, ad=ad.get(k, k), kose=len(p), kose_disi=int((sk < 0).sum()), en_az=float(sk.min()), yer=p[sk.argmin()].round().tolist(), n=0, disi=0, az1=0, az2=0, az3=0)
            r["dogal"] = k in DOGAL or bool(DOGAL_RE.search(k + " " + r["ad"]))
            if yk.any():
                Q, _ = ornekle(p, t[yk], aralik)
                Q = Q[S.goz_disi(Q)]
            if yk.any() and len(Q):
                x = S.isaretli(Q)[0]
                r.update(n=len(Q), disi=int((x < 0).sum()), az1=int((x < 1).sum()), az2=int((x < 2).sum()), az3=int((x < 3).sum()))
                if x.min() < r["en_az"]:
                    r.update(en_az=float(x.min()), yer=Q[x.argmin()].round().tolist())
            pay.append(r)
        R += pay
        g = [r for r in pay if not r["dogal"]]
        n = max(1, sum(r["n"] for r in g))
        T = lambda a: sum(r[a] for r in g)  # noqa: E731
        yaz(f"{s:15s} parça {len(g):4d} nokta {n / 1e6:6.2f}M | taşan {T('disi'):7d} (%{T('disi') / n * 100:.4f}) parça {sum(r['en_az'] < 0 for r in g):3d} en derin {max(0, -min([r['en_az'] for r in g] + [9])):6.2f} mm"
            f" | pay<1 %{T('az1') / n * 100:.3f} <2 %{T('az2') / n * 100:.3f} <3 %{T('az3') / n * 100:.3f} en az {min([r['en_az'] for r in g] + [99]):.2f} | köşe dışı {T('kose_disi')}")
    return R


if __name__ == "__main__":
    a = argparse.ArgumentParser()
    a.add_argument("kok"); a.add_argument("beden"); a.add_argument("--deri"); a.add_argument("--ic", type=float, default=0); a.add_argument("--json"); a.add_argument("--aralik", type=float, default=1.0)  # noqa: E702
    a.add_argument("--sis", default=",".join(SIS))
    o = a.parse_args()
    t0 = time.time()
    f0 = os.path.join(o.kok, "integumentary.glb")
    _, V0, F0 = next(x for x in glb(f0) if x[0] == DERI[o.beden])
    dis = duvar(o.beden, V0.astype(float) * 1000, F0)  # duvar ayrımı hep yayındaki deriden: adayda üçgenler aynı
    _, V, F = next(x for x in glb(o.deri or f0) if x[0] == DERI[o.beden])
    assert (F == F0).all()
    V = V.astype(float) * 1000
    if o.ic:
        n = normaller(V, F)
        m = np.zeros(len(V), bool); m[F[dis]] = True  # noqa: E702
        V = V - n * (o.ic * np.where(m, 1, -1))[:, None]
    R = olc(o.kok, o.beden, V, F, dis, o.aralik, o.sis.split(","))
    print("EN KÖTÜ 15 (doğal hariç; + içeride):")
    for r in sorted((r for r in R if not r["dogal"]), key=lambda r: r["en_az"])[:15]:
        print(f"  {r['en_az']:7.2f} mm  taşan {r['disi']:6d}/{r['n']:7d} köşe {r['kose_disi']:4d}  {r['sistem']:14s} {r['anahtar']} {r['ad']} @ {r['yer']}")
    if o.json:
        json.dump(R, open(o.json, "w"), ensure_ascii=False, indent=0)
    print(f"{time.time() - t0:.0f} s")
