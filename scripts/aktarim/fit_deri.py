"""Fit deri (29 Ara 2026): deri alttaki kas/kemiğin hizasına çekilir, sonra gerekli pay kalana dek yerel olarak dışa itilir. İki beden.
  python fit_deri.py <erkek|kadin> <S|B|T> <çıktı integumentary.glb> [--kok assets/models[/female]] [ad=değer ...]
Yalnız deri ve deriyle taşınan integumentary parçaları (kadında 3 yağ örneği, erkekte kıllar) değişir; köşe sayısı ve üçgenler aynı kalır.
Baş, el, ayak, genital çevre ve kadın memesi içeri çekilmez (yumuşak geçiş); buralarda yalnız taşma varsa küçük itme olur.
Bir kişinin gerçek ölçüsü DEĞİLDİR: biçim, modeldeki kasların konumundan türetilir.
"""
import json, os, re, struct, sys, time  # noqa: E401
import numpy as np
from scipy.sparse import coo_matrix, diags
from scipy.sparse.linalg import splu
from scipy.spatial import cKDTree

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from carpisma_glb import glb  # noqa: E402
from olc_yuzey import DERI, DOGAL, DOGAL_RE, SIS, Deri, adlar, duvar, normaller  # noqa: E402
from yuzey import Yuzey, ornekle  # noqa: E402

KOK = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../..")
# taban: kas üstünde kalan en az doku (mm); oran: tabanın üstündeki yağdan kalan pay; duz: çekme alanının yumuşatma boyu (mm); encok: en çok çekilme (mm)
AYAR = {
    ("erkek", "S"): dict(taban=4.5, oran=0.50, duz=12.0, encok=14.0),
    ("erkek", "B"): dict(taban=3.0, oran=0.22, duz=5.0, encok=22.0),
    # T: yalnız taşma giderme; çekme yok (encok=0), deri yalnız payı yetmeyen yerde dışa itilir
    ("erkek", "T"): dict(taban=4.5, oran=1.0, duz=12.0, encok=0.0),
    ("kadin", "T"): dict(taban=6.0, oran=1.0, duz=16.0, encok=0.0),
    ("kadin", "S"): dict(taban=6.0, oran=0.42, duz=16.0, encok=30.0),
    ("kadin", "B"): dict(taban=4.0, oran=0.20, duz=7.0, encok=42.0),
}
PAY, PAY_UC, PAY_DAMAR = 2.15, 0.65, 0.65  # mm; şart 2,0 / 0,5 / 0,5 + küçük güvence
T0 = time.time()


def log(*a):
    print(f"[{time.time() - T0:6.1f}s]", *a, flush=True)


def basamak(x, a, b):
    """x<=a: 0, x>=b: 1, arası yumuşak"""
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


class Bolge:
    """Korunan bölgeler: her biri için 0 (korunur) .. 1 (serbest) ağırlık. olc_fit.py de bunu kullanır."""

    def __init__(self, beden, kok):
        ad = adlar()
        K = [(k, (ad.get(k, k)).lower(), p.astype(float) * 1000) for k, p, _ in glb(os.path.join(kok, "skeletal.glb"))]
        sec = lambda f: np.concatenate([p for k, n, p in K if f(k, n, p)])  # noqa: E731
        el = re.compile(r"metacarp|phalan|carpal|scaphoid|lunate|triquetr|pisiform|capitate|hamate|trapezi|trapezoid", re.I)
        talus = sec(lambda k, n, p: "talus" in n and "cartilage" not in n)
        self.ayak_y = talus[:, 1].max()
        self.el = cKDTree(sec(lambda k, n, p: bool(el.search(n)) and p[:, 1].mean() > self.ayak_y + 250))
        self.cene_y = sec(lambda k, n, p: "mandible" in n)[:, 1].min()
        self.beden = beden
        if beden == "erkek":
            kil = [p.astype(float) * 1000 for k, p, _ in glb(os.path.join(kok, "integumentary.glb")) if k == "FMA54319"]
            pen = [p.astype(float) * 1000 for k, p, _ in glb(os.path.join(kok, "reproductive.glb")) if k in ("FMA19617", "FMA19618", "FMA7211", "FMA7212")]
            self.gen, self.meme = cKDTree(np.concatenate(kil + [p[p[:, 2] > 110] for p in pen])), None
        else:
            pub = sec(lambda k, n, p: "pubis_compact" in k)
            x, t = pub[:, 0].mean(), np.linspace(0, 1, 40)[:, None]
            self.gen = cKDTree(np.array([x, pub[:, 1].min() + 15, pub[:, 2].max() + 5]) * (1 - t) + np.array([x, pub[:, 1].min() - 20, pub[:, 2].min() - 25]) * t)
            m = [p.astype(float) * 1000 for k, p, _ in glb(os.path.join(kok, "reproductive.glb")) if any(s in k for s in ("fat_", "nipple", "areola", "lactif", "mammary"))]
            self.meme = cKDTree(np.concatenate(m))

    def agirlik(self, P):
        W = dict(bas=1 - basamak(P[:, 1], self.cene_y - 75, self.cene_y - 5), ayak=basamak(P[:, 1], self.ayak_y + 12, self.ayak_y + 85),
                 el=basamak(self.el.query(P)[0], 24, 85))
        W["gen"] = basamak(self.gen.query(P)[0], *((14, 60) if self.beden == "erkek" else (38, 95)))
        if self.meme is not None:
            W["meme"] = basamak(self.meme.query(P)[0], 14, 62)
        return W


def laplas(V, F):
    """kotanjant ağırlıklı (negatifler kırpılmış) L ve köşe alanı M: yumuşatma ağın sıklığından bağımsız, uzunluklar mm"""
    n = len(V)
    I, J, Wt, M = [], [], [], np.zeros(n)
    A = V[F]
    ar = np.linalg.norm(np.cross(A[:, 1] - A[:, 0], A[:, 2] - A[:, 0]), axis=1) / 2
    for k in range(3):
        a, b, c = A[:, k], A[:, (k + 1) % 3], A[:, (k + 2) % 3]
        cot = ((b - a) * (c - a)).sum(1) / np.maximum(2 * ar, 1e-6)
        I.append(F[:, (k + 1) % 3]); J.append(F[:, (k + 2) % 3]); Wt.append(np.clip(cot, 0.02, 20) / 2)  # noqa: E702
        M += np.bincount(F[:, k], ar / 3, n)
    I, J, Wt = np.concatenate(I), np.concatenate(J), np.concatenate(Wt)
    W = coo_matrix((np.r_[Wt, Wt], (np.r_[I, J], np.r_[J, I])), (n, n)).tocsr()
    return diags(np.asarray(W.sum(1)).ravel()) - W, np.maximum(M, 1e-3)


def coz(L, M, boy):
    return splu((diags(M) + boy * boy * L).tocsc(), permc_spec="MMD_AT_PLUS_A", options=dict(SymmetricMode=True))


def it(L, M, boy, need):
    """u >= need, u >= 0 altında en yumuşak alan (birincil-ikincil etkin küme)"""
    A = (diags(M) + boy * boy * L).tocsr()
    et = need > 0
    for _ in range(12):
        P = diags(np.where(et, 1e5 * M, 0))
        u = splu((A + P).tocsc(), permc_spec="MMD_AT_PLUS_A", options=dict(SymmetricMode=True)).solve(np.where(et, 1e5 * M, 0) * need)
        r = A @ u  # etkin kısıtta tepki; negatifse kısıt gereksiz
        yeni = (need > 0) & ((u < need - 1e-3) | (et & (r > 0)))
        if (yeni == et).all():
            break
        et = yeni
    return np.maximum(u, need)


def yaz_glb(kaynak, hedef, yeni):
    """yalnız konum/normal/min/max değişir; `yeni`: ad -> mm konum"""
    b = open(kaynak, "rb").read()
    n = struct.unpack("<I", b[12:16])[0]
    j = json.loads(b[20:20 + n])
    v = bytearray(b[28 + n:])
    yer = lambda i: j["bufferViews"][j["accessors"][i]["bufferView"]].get("byteOffset", 0) + j["accessors"][i].get("byteOffset", 0)  # noqa: E731
    for m in j["meshes"]:
        if m["name"] not in yeni:
            continue
        assert len(m["primitives"]) == 1
        pr = m["primitives"][0]
        ia = j["accessors"][pr["indices"]]
        t = np.frombuffer(bytes(v), {5121: "u1", 5123: "<u2", 5125: "<u4"}[ia["componentType"]], ia["count"], yer(pr["indices"])).astype(np.int64).reshape(-1, 3)
        p = (yeni[m["name"]] / 1000).astype("<f4")
        a = j["accessors"][pr["attributes"]["POSITION"]]
        assert a["count"] == len(p)
        a["min"], a["max"] = [float(x) for x in p.min(0)], [float(x) for x in p.max(0)]
        nr = normaller(p.astype(float) * 1000, t).astype("<f4")
        for k, x in ((pr["attributes"]["POSITION"], p), (pr["attributes"]["NORMAL"], nr)):
            v[yer(k):yer(k) + x.nbytes] = x.tobytes()
    js = json.dumps(j, ensure_ascii=False, separators=(",", ":")).encode()
    js += b" " * (-len(js) % 4)
    open(hedef, "wb").write(b[:8] + struct.pack("<I", 28 + len(js) + len(v)) + struct.pack("<I", len(js)) + b"JSON" + js + struct.pack("<I", len(v)) + b"BIN\0" + bytes(v))


def cukur(X, c, r=6, R=18):
    """c çevresinde yerel derinlik (mm; - çukur, + kabarık): iç dairenin uç noktası, halkaya oturan düzleme göre"""
    d = np.linalg.norm(X - c, axis=1)
    h, i = X[(d > r * 1.6) & (d < R)], X[d < r]
    if len(h) < 12 or len(i) < 6:  # seyrek yer: ayrıntı yok
        return 0.0
    m = h.mean(0)
    n = np.linalg.svd(h - m, full_matrices=False)[2][2]
    x = (i - m) @ (n * np.sign(n[2]))
    return x.min() if abs(x.min()) > abs(x.max()) else x.max()


def noktalar(beden, X):
    """yayındaki deride göbek (karın önünde orta hattaki en derin çukur) ve erkekte iki meme ucu"""
    y0, y1, x0 = (900, 1010, 0) if beden == "erkek" else (120, 260, -8)
    q = X[(X[:, 1] > y0) & (X[:, 1] < y1) & (np.abs(X[:, 0] - x0) < 14) & (X[:, 2] > np.median(X[:, 2]) + 20)]
    out = [q[np.argmin([cukur(X, p) for p in q])]]
    if beden == "erkek":
        for sg in (-1, 1):
            q = X[(X[:, 1] > 1170) & (X[:, 1] < 1290) & (X[:, 0] * sg > 60) & (X[:, 0] * sg < 140) & (X[:, 2] > 120)]
            out.append(q[np.argmax([cukur(X, p) for p in q])])
    return out


def bozuk(V0, V, F):
    """ters dönen ya da başka üçgeni kesen üçgenler"""
    A, B = V0[F], V[F]
    f0, f1 = np.cross(A[:, 1] - A[:, 0], A[:, 2] - A[:, 0]), np.cross(B[:, 1] - B[:, 0], B[:, 2] - B[:, 0])
    return ((f0 * f1).sum(1) < 0.15 * np.linalg.norm(f0, axis=1) * np.linalg.norm(f1, axis=1)) & (np.linalg.norm(f0, axis=1) > 0.02) | Yuzey(V, F).kesisen()[1]


def sanal_kas():
    """Yayında OLMAYAN dış kaslar (erkek latissimus ve rectus, BodyParts3D 3.0'dan taşınmış): yalnız çekmenin biçimini belirler, modele eklenmez."""
    y = os.path.join(KOK, "data/raw/kas-tasima/tasinmis.npz")
    if not os.path.exists(y):
        return []
    Z = np.load(y)
    return [(Z[k + "_v"][:, [0, 2, 1]] * [1, 1, -1], Z[k + "_f"]) for k in ("FMA13358", "FMA13359", "FMA13377", "FMA13378")]


def main():
    beden, surum, cikti, *ek = sys.argv[1:]
    a = dict(AYAR[beden, surum], normal=14.0, itme=9.0, tur=12)
    kok = os.path.join(os.environ.get("RUSTANATOMY_MODELS") or os.path.join(KOK, "assets/models"), "female" if beden == "kadin" else "")  # aday model için başka klasör
    for e in ek:
        k, v = e.split("=")
        a[k] = type(a[k])(float(v))
    log(beden, surum, a)
    kay = os.path.join(kok, "integumentary.glb")
    parca = {k: (p.astype(float) * 1000, t) for k, p, t in glb(kay)}
    V, F = parca[DERI[beden]]
    dis = duvar(beden, V, F)
    kd = np.unique(F[dis])  # dış duvar köşeleri
    ters = np.full(len(V), -1)
    ters[kd] = np.arange(len(kd))
    G = ters[F[dis]]
    X = V[kd]
    n0 = normaller(X, G)
    L, M = laplas(X, G)
    # --- 1) çekme
    sekil = [(p.astype(float) * 1000, t) for s in ("muscular", "skeletal") for _, p, t in glb(os.path.join(kok, s + ".glb"))]
    S0 = Deri(V, F, dis)
    if beden == "erkek":
        for v, f in sanal_kas():
            s = S0.isaretli(v)[0]
            log(f"sanal kas: köşenin %{(s < 2).mean() * 100:.1f}'i deriye 2 mm'den yakın/dışında, en az {s.min():.1f} mm")
            sekil.append((v, f[(s[f] > 2).all(1)]))
    o = np.cumsum([0] + [len(p) for p, _ in sekil])
    Y = Yuzey(np.concatenate([p for p, _ in sekil]), np.concatenate([t + k for (_, t), k in zip(sekil, o)]))
    d = Y.yakin(X)[0]
    B = Bolge(beden, kok)
    W = B.agirlik(X)
    w = np.minimum.reduce(list(W.values()))
    h = np.clip((1 - a["oran"]) * np.maximum(0, d - a["taban"]), 0, a["encok"])
    Sm = coz(L, M, a["duz"] / 2)  # iki kez uygulanır
    h = Sm.solve(M * Sm.solve(M * h)) * w
    Nn = coz(L, M, a["normal"] / 2)
    ns = np.stack([Nn.solve(M * Nn.solve(M * n0[:, c])) for c in range(3)], 1)
    ns /= np.maximum(np.linalg.norm(ns, axis=1, keepdims=True), 1e-9)
    log(f"kas/kemik üstü doku ortanca {np.median(d):.1f} mm; çekme ortanca {np.median(h):.1f}, %95 {np.quantile(h, .95):.1f}, en çok {h.max():.1f} mm")
    U = -ns * h[:, None]
    # göbek ve (erkekte) meme uçları: küçük biçim bozulmasın diye çevresi tek parça gibi kayar
    ayr = noktalar(beden, X)
    for c in ayr:
        log("korunan ayrıntı", c.round().tolist(), f"{cukur(X, c):.1f} mm")
        r = np.linalg.norm(X - c, axis=1)
        k = 1 - basamak(r, 15, 34)
        hal = (r > 13) & (r < 28)
        U += k[:, None] * (np.average(U[hal], axis=0, weights=M[hal]) - U)
    # --- 2) engeller: iç yapıların yüzey noktaları ve payları
    ad = adlar()
    Q, m = [], []
    kX = cKDTree(X)
    wuc = np.minimum.reduce([W[k] for k in ("bas", "ayak", "el")])
    uc = lambda p: wuc[kX.query(p, workers=6)[1]]  # en yakın deri köşesinin bölgesi  # noqa: E731
    for s in SIS:
        for k, p, t in glb(os.path.join(kok, s + ".glb")):
            meme = beden == "kadin" and re.search("nipple|areola", k)  # ayrı parça; deri üstünü örtmezse yamalı görünür
            if not meme and (k in DOGAL or DOGAL_RE.search(k + " " + ad.get(k, k))):
                continue
            p = p.astype(float) * 1000
            uz = S0.d.yakin(p)[0]
            r = uz[t].min(1) - np.linalg.norm(p[t] - p[t].mean(1, keepdims=True), axis=2).max(1) * 2 < a["encok"] + 6
            if not r.any():
                continue
            q = np.concatenate([p[np.unique(t[r])], ornekle(p, t[r], 1.4)[0]])
            q = q[S0.goz_disi(q)]
            if len(q):
                Q.append(q.astype(np.float32))
                genis = (uc(q) > 0.02) & (np.linalg.norm(q - ayr[0], axis=1) > 22)  # göbek çukurunda küçük pay: çukur dolmasın
                m.append((PAY_UC + (PAY - PAY_UC) * genis if s in ("muscular", "skeletal") else np.full(len(q), PAY_DAMAR)).astype(np.float32))
    Q, m = np.concatenate(Q), np.concatenate(m)
    log(f"engel noktası {len(Q) / 1e6:.1f} M")
    # --- 3) itme turları
    Sn, Sn2 = coz(L, M, 4.0), coz(L, M, 8.0)
    ni = np.stack([Sn.solve(M * n0[:, c]) for c in range(3)], 1)  # itme yönü: daha az yumuşak normal (parmak, burun)
    ni /= np.maximum(np.linalg.norm(ni, axis=1, keepdims=True), 1e-9)
    canli = np.ones(len(Q), bool)
    VV = V.copy()
    for tur in range(a["tur"]):
        VV[kd] = X + U
        S = Deri(VV, F, dis)
        q = np.nonzero(canli)[0]
        s, t, _, b = S.isaretli(Q[q])
        if tur in (0, 3):
            canli[q[s > m[q] + 14]] = False
        v = (m[q] - s)
        x = (v > 0) & (t >= 0)
        log(f"tur {tur}: ihlal {int((v > 0).sum())}, dışarıda {int((s < 0).sum())}, en kötü {v.max():.2f} mm" + (f" @ {np.unique((Q[q[v > 0]] / 15).round() * 15, axis=0)[:6].astype(int).tolist()}" if (v > 0).sum() < 200 else ""))
        kotu = bozuk(X, X + U, G)
        if kotu.any() and tur < a["tur"] - 1:  # son turda yumuşatma yok, taşma bırakır; buruşan yer: kaymanın kendisi çevresiyle birlikte yumuşatılır (biçim eski deriden gelir)
            c = X[G[kotu]].mean(1)
            k = 1 - basamak(cKDTree(c).query(X)[0], 4, 12)
            yum = np.stack([Sn2.solve(M * U[:, i]) for i in range(3)], 1)
            U += k[:, None] * (yum - U)
            log(f"  buruşuk üçgen {int(kotu.sum())}: yerel yumuşatma @ {np.unique((c / 20).round() * 20, axis=0)[:6].astype(int).tolist()}")
        if not x.any() and not kotu.any():
            break
        if not x.any():
            continue
        g, vv, bb = F[t[x]], v[x], b[x]
        fn = np.cross(VV[g[:, 1]] - VV[g[:, 0]], VV[g[:, 2]] - VV[g[:, 0]])
        fn /= np.maximum(np.linalg.norm(fn, axis=1, keepdims=True), 1e-9)
        need = np.zeros(len(X))
        for k in range(3):
            j = ters[g[:, k]]
            c = np.clip((ni[j] * fn).sum(1), 0.5, 1)
            np.maximum.at(need, j, np.where(bb[:, k] > 0.02, vv / c, 0) + 0.02)
        u = it(L, M, a["itme"], np.minimum(need, 6.0))
        U += ni * u[:, None]
    # --- 4) iç duvar ve deriyle taşınan parçalar: en yakın dış duvar noktasının kaymasını alır
    Sd = Yuzey(X, G)

    def tasi(p):
        _, t, _, b = Sd.yakin(p)
        return p + (U[G[t]] * b[..., None]).sum(1)

    Z = V.copy()
    ic = np.setdiff1d(np.arange(len(V)), kd)
    if len(ic):
        Z[ic] = tasi(V[ic])
    Z[kd] = X + U
    yeni = {DERI[beden]: Z}
    for k, (p, _) in parca.items():
        if k != DERI[beden]:
            yeni[k] = tasi(p)
    yaz_glb(kay, cikti, yeni)
    log(f"yazıldı {cikti}; dış köşe kayması ortanca {np.median(np.linalg.norm(U, axis=1)):.1f}, en çok {np.linalg.norm(U, axis=1).max():.1f} mm")


if __name__ == "__main__":
    main()
