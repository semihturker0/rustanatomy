"""Bütün sistemlerde çakışma çözücü (25 Ara 2026), beden başına tek çözüm, GPU (torch).
  python carpisma.py <models> <terms.json> <erkek|kadin> <çıktı klasörü> [--tur 40]
Girdi yayın .glb'leri; çıktı aynı köşe sırasıyla yeni konumlar (yeni.npz: "<sistem>/<mesh sırası>"), olcu.json, istisna.json.
Algılama: A köşesi B parçasının içinde mi -> genelleştirilmiş sarım sayısı (|w| > 0,5; delikli ağa dayanıklı), derinlik = B yüzeyine
  uzaklık. Deri: köşe içeride olmalı. İtme, A ile B arasında hareketliliğe göre bölünür (kemik, diş, deri 0).
Düzenleme: köşe grafiğinde (ağ kenarları + aynı sistemde 0,7 mm'den yakın komşu parça köşeleri) L² + L yumuşatması, CG.
Beyin (kadın, Allen): önce kafatası boşluğuna tek ızgara alanıyla (coz.Alan) sığdırılır, girus komşulukları korunur.
"""
import argparse, json, os, re, struct, sys, time  # noqa: E401

import numpy as np
import torch
from scipy import ndimage
from scipy.spatial import cKDTree

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from coz import Alan  # noqa: E402

T0 = time.time()
D = "cuda" if torch.cuda.is_available() else "cpu"
SIS = "skeletal muscular nervous cardiovascular respiratory digestive urinary reproductive sensory endocrine integumentary other".split()
TIP = {5121: np.uint8, 5123: np.uint16, 5125: np.uint32, 5126: np.float32}
BAG = re.compile(r"ligament|membrane|cartilage|dis[ck]|menisc|capsule|fascia|tendon|retinacul|septum|aponeuros|labrum|pulposus|syndesmos", re.I)
# Doğal olarak deri dışında kalanlar
DISARI = re.compile(r"hair|eyebrow|eyelash|external ear|cornea|anterior chamber|iris|sclera|choroid|tarsal plate|nipple|areola|nail", re.I)
# Doğal iç içe çiftler: (sistem A, ad A, sistem B, ad B); iki yönlü. Boş = hepsi.
DOGAL = [
    ("muscular", "", "skeletal", ""),  # yapışma yerleri; ayrı ölçülür, itilmez
    ("sensory", "external ear", "skeletal", ""), ("sensory", "external ear", "muscular", ""),
    ("cardiovascular", "", "nervous", ""), ("cardiovascular", "", "respiratory", ""), ("cardiovascular", "", "sensory", ""),
    ("cardiovascular", "hepat|portal|caudate|cystic", "cardiovascular", "hepat|portal|caudate|cystic"),
    ("cardiovascular", "hepat|portal|caudate|biliary", "other", ""),
    ("nervous", "optic|ciliary|retin|ophthalm|oculomotor|nasociliary", "sensory", ""), ("muscular", "", "sensory", ""),
    ("cardiovascular", "", "other", "hepat|spleen|ventricle|segment|caudate|gland|penis|lymph|vascul"),
    ("cardiovascular", "hepat|portal|cystic|biliary", "digestive", ""), ("other", "hepat|caudate|segment", "digestive", ""),
    ("cardiovascular", "", "digestive", "liver|hepat|lobe|gallbladder|biliary|bile|pancrea"),
    ("cardiovascular", "renal|kidney|ureter|vesic|segmental artery|segmental vein|(anterior|posterior) division|interlob|arcuate", "urinary", ""), ("cardiovascular", "suprarenal|adrenal|thyroid|thymic", "endocrine", ""),
    ("cardiovascular", "", "reproductive", ""), ("urinary", "", "reproductive", ""), ("reproductive", "", "other", ""),
    ("skeletal", "tooth|teeth", "digestive", ""), ("digestive", "gingiva|ginviva|teeth|tooth|palate|mucosa", "skeletal", ""),
    ("nervous", "", "other", ""), ("muscular", "", "digestive", "tongue|pharyn|esophag|palate|mouth|mucosa|lip|anal|rectum|taenia"),
    ("muscular", "", "other", "lip|raphe|epiglottis"), ("muscular", "", "respiratory", "laryn|trachea|pharyn|nas"),
    ("digestive", "", "other", "sublingual|tonsil|lip|raphe"), ("urinary", "", "muscular", "urethra|sphincter|perine"),
    ("reproductive", "", "muscular", "perine|cavernos|spongios|sphincter"), ("skeletal", "cartilage", "respiratory", ""),
]


def log(*a):
    print(f"[{time.time() - T0:6.0f}s]", *a, flush=True)


def glb(p):
    b = open(p, "rb").read()
    n = struct.unpack("<I", b[12:16])[0]
    j = json.loads(b[20:20 + n])
    v = b[28 + n:]

    def al(i):
        a = j["accessors"][i]
        w = j["bufferViews"][a["bufferView"]]
        k = 3 if a["type"] == "VEC3" else 1
        return np.frombuffer(v, TIP[a["componentType"]], a["count"] * k, w.get("byteOffset", 0) + a.get("byteOffset", 0)).reshape(-1, k)

    for m in j["meshes"]:
        P, I, o = [], [], 0
        for pr in m["primitives"]:
            q = al(pr["attributes"]["POSITION"]).astype(np.float32)
            P.append(q)
            I.append(al(pr["indices"]).astype(np.int64).reshape(-1, 3) + o)
            o += len(q)
        yield m.get("name", "?"), np.concatenate(P), np.concatenate(I)


class Model:
    pass


def yukle(kok, terim, deri_k):
    M = Model()
    M.anahtar, M.ad, M.sis, M.sira, V, F, vb, fb = [], [], [], [], [], [], [0], [0]
    for s in SIS:
        for n, (k, p, t) in enumerate(glb(os.path.join(kok, s + ".glb"))):
            M.anahtar.append(k)
            M.ad.append((terim.get(k, {}).get("en") or {}).get("name", k) + ("" if k.startswith("FMA") else " " + k.split(":", 1)[-1]))
            M.sis.append(s)
            M.sira.append(n)
            V.append(p)
            F.append(t + vb[-1])
            vb.append(vb[-1] + len(p))
            fb.append(fb[-1] + len(t))
    M.vb, M.fb = np.array(vb), np.array(fb)
    M.X = torch.tensor(np.concatenate(V) * 1000, device=D)  # mm
    M.F = torch.tensor(np.concatenate(F), device=D)
    M.vp = torch.tensor(np.repeat(np.arange(len(V)), np.diff(M.vb)), device=D)
    M.deri = M.anahtar.index(deri_k)
    return M


def sarim(Q, A, B, C, blok=6e7):
    """|genelleştirilmiş sarım sayısı|; Q nokta, üçgen köşeleri."""
    out = torch.zeros(len(Q), device=D)
    n = max(1, int(blok // max(1, len(A))))
    for i in range(0, len(Q), n):
        q = Q[i:i + n, None]
        a, b, c = A[None] - q, B[None] - q, C[None] - q
        la, lb, lc = a.norm(dim=2), b.norm(dim=2), c.norm(dim=2)
        num = (a * torch.cross(b, c, dim=2)).sum(2)
        den = la * lb * lc + (a * b).sum(2) * lc + (b * c).sum(2) * la + (c * a).sum(2) * lb
        out[i:i + n] = torch.atan2(num, den).sum(1) / (2 * np.pi)
    return out.abs()


def kume(A, B, C, m=32):
    """Üçgenleri Morton sırasıyla m'lik kümelere ayır: merkez, alan vektörü, yarıçap."""
    c = (A + B + C) / 3
    q = ((c - c.amin(0)) / (c.amax(0) - c.amin(0)).amax().clamp_min(1e-6) * 1023).long()

    def yay(x):
        x = (x | (x << 16)) & 0x030000FF
        x = (x | (x << 8)) & 0x0300F00F
        x = (x | (x << 4)) & 0x030C30C3
        return (x | (x << 2)) & 0x09249249
    o = (yay(q[:, 0]) | (yay(q[:, 1]) << 1) | (yay(q[:, 2]) << 2)).argsort()
    k = -len(o) % m
    dolgu = torch.cat([torch.ones(len(o), device=D), torch.zeros(k, device=D)]).reshape(-1, m)
    o = torch.cat([o, o[-1:].expand(k)]).reshape(-1, m)
    al = 0.5 * torch.cross(B[o] - A[o], C[o] - A[o], dim=2) * dolgu[..., None]
    ag = al.norm(dim=2) + 1e-9 * dolgu
    mer = (c[o] * ag[..., None]).sum(1) / ag.sum(1, keepdim=True)
    yar = torch.stack([(P[o] - mer[:, None]).norm(dim=2).amax(1) for P in (A, B, C)]).amax(0)
    return o, dolgu, mer, al.sum(1), yar


def sarim_k(Q, A, B, C, blok=4e7):
    if len(A) < 400:
        return sarim(Q, A, B, C)
    o, dol, mer, al, yar = kume(A, B, C)
    out = torch.zeros(len(Q), device=D)
    n = max(1, int(blok // len(mer)))
    for i in range(0, len(Q), n):
        q = Q[i:i + n]
        v = mer[None] - q[:, None]
        u = v.norm(dim=2)
        yakin = u < 2.5 * yar[None] + 0.5
        dip = torch.where(yakin, 0.0, (v * al[None]).sum(2) / u.clamp_min(1e-3) ** 3)
        t = dip.sum(1) / (4 * np.pi)
        iq, ik = yakin.nonzero(as_tuple=True)
        for z in range(0, len(iq), 1_500_000):
            a_, b_ = iq[z:z + 1_500_000], ik[z:z + 1_500_000]
            oo = o[b_]
            qq = q[a_][:, None]
            a, b, c = A[oo] - qq, B[oo] - qq, C[oo] - qq
            la, lb, lc = a.norm(dim=2), b.norm(dim=2), c.norm(dim=2)
            num = (a * torch.cross(b, c, dim=2)).sum(2)
            den = la * lb * lc + (a * b).sum(2) * lc + (b * c).sum(2) * la + (c * a).sum(2) * lb
            t.index_add_(0, a_, (torch.atan2(num, den) * dol[b_]).sum(1) / (2 * np.pi))
        out[i:i + n] = t
    return out.abs()


class Sabit:
    """Yer değiştirmeyen kemik ve deri: 1 mm ızgarada bir kez kurulan işaretli uzaklık (mm)."""

    def __init__(self, M):
        from tasma import Izgara
        X = M.X.cpu().numpy().astype(float) / 1000
        f = M.F.cpu().numpy()
        par = lambda i: (X[M.vb[i]:M.vb[i + 1]], (f[M.fb[i]:M.fb[i + 1]] - M.vb[i]).ravel())  # noqa: E731
        self.lo = X.min(0) - 0.01
        self.iz = iz = Izgara(self.lo, X.max(0) + 0.01, 0.001)
        ic = self._deri(iz, *par(M.deri))
        log(f"deri içi {ic.sum() / 1e6:.1f} L")
        self.deri = torch.tensor(self._sdf(ic), device=D)  # + içeride
        kem = [i for i in range(len(M.ad)) if M.sis[i] == "skeletal" and not BAG.search(M.ad[i])]
        ic, acik = iz.dolu([par(i) for i in kem], "3b")
        # delikli ağlı kemik 3B doldurmada boş kabuk kalıyordu (26 Ara: sağ tibia; damarlar içinde görünmedi): sarım sayısıyla doldur
        n0, L = int(ic.sum()), torch.tensor(self.lo * 1000, device=D, dtype=torch.float32)
        for i in kem:
            v, t = M.X[M.vb[i]:M.vb[i + 1]], M.F[M.fb[i]:M.fb[i + 1]]
            a = ((v.amin(0) - L).floor().long()).clamp_min(0).tolist()
            b = ((v.amax(0) - L).ceil().long() + 1).tolist()
            sl = tuple(slice(a[k], min(b[k], ic.shape[k])) for k in range(3))
            bos = np.argwhere(~ic[sl])
            if len(bos) == 0:
                continue
            q = torch.tensor(bos + np.array([x.start for x in sl]), device=D, dtype=torch.float32) + L + 0.5
            m = (sarim_k(q, M.X[t[:, 0]], M.X[t[:, 1]], M.X[t[:, 2]]) > 0.5).cpu().numpy()
            g = ic[sl]
            g[tuple(bos[m].T)] = True
        log(f"kemik doldurma: {n0 / 1000:.0f} -> {ic.sum() / 1000:.0f} mL (sarım)")
        self.kemik = torch.tensor(-self._sdf(ic), device=D)  # + dışarıda
        log(f"sabit alanlar: ızgara {iz.n.tolist()}, kemik {len(kem)}, kapanmayan {acik}")

    @staticmethod
    def _deri(iz, p, i):
        """2 mm'de kapatıp doldur (açıklıklar mühürlü), 1 mm yüzeyle keskinleştir."""
        from tasma import yuzey_noktalari, deri_doldur
        c = iz.hucre(yuzey_noktalari(p, i, 0.0005))
        g = np.zeros(iz.n, bool)
        g[tuple(c.T)] = True
        m = [-(k % 2) % 2 for k in iz.n]
        G = np.pad(g, [(0, k) for k in m])
        k = G.reshape(G.shape[0] // 2, 2, G.shape[1] // 2, 2, G.shape[2] // 2, 2).any((1, 3, 5))
        dol = deri_doldur(k).repeat(2, 0).repeat(2, 1).repeat(2, 2)[:g.shape[0], :g.shape[1], :g.shape[2]]
        dis = ndimage.binary_dilation(~dol, mask=~g, iterations=8)  # kapatmanın doldurduğu dış oyuklar geri açılır
        return ~dis | g

    @staticmethod
    def _sdf(ic):
        a = ndimage.distance_transform_edt(ic).astype(np.float16)
        b = ndimage.distance_transform_edt(~ic).astype(np.float16)
        return (a - b - np.where(ic, 0.5, -0.5)).astype(np.float16)

    def ornek(self, F, X):
        g = X - torch.tensor(self.lo * 1000, device=D, dtype=torch.float32)
        n = torch.tensor(F.shape, device=D)
        g = torch.minimum(g.clamp_min(0), n - 1.001)
        i = g.long()
        f = g - i
        t = 0
        for dx in (0, 1):
            for dy in (0, 1):
                for dz in (0, 1):
                    w = (f[:, 0] if dx else 1 - f[:, 0]) * (f[:, 1] if dy else 1 - f[:, 1]) * (f[:, 2] if dz else 1 - f[:, 2])
                    t = t + w * F[i[:, 0] + dx, i[:, 1] + dy, i[:, 2] + dz].float()
        return t

    def egim(self, F, X, e=1.0):
        E = torch.eye(3, device=D) * e
        g = torch.stack([self.ornek(F, X + E[k]) - self.ornek(F, X - E[k]) for k in range(3)], 1)
        return g / g.norm(dim=1, keepdim=True).clamp_min(1e-6)


def en_yakin(Q, A, B, C, blok=3e7):
    """En yakın yüzey noktası, üçgen sırası, barisentrik (Ericson)."""
    P, J, W = [], [], []
    n = max(1, int(blok // max(1, len(A))))
    e = 1e-12
    for i in range(0, len(Q), n):
        q = Q[i:i + n, None]
        ab, ac, ap = (B - A)[None], (C - A)[None], q - A[None]
        bp, cp = q - B[None], q - C[None]
        d1, d2 = (ab * ap).sum(2), (ac * ap).sum(2)
        d3, d4 = (ab * bp).sum(2), (ac * bp).sum(2)
        d5, d6 = (ab * cp).sum(2), (ac * cp).sum(2)
        va, vb, vc = d3 * d6 - d5 * d4, d5 * d2 - d1 * d6, d1 * d4 - d3 * d2
        s = 1 / (va + vb + vc).clamp_min(e)
        v, w = vb * s, vc * s
        z = torch.zeros_like(v)
        k = (va <= 0) & (d4 - d3 >= 0) & (d5 - d6 >= 0)
        t = ((d4 - d3) / ((d4 - d3) + (d5 - d6)).clamp_min(e))
        v, w = torch.where(k, 1 - t, v), torch.where(k, t, w)
        k = (vb <= 0) & (d2 >= 0) & (d6 <= 0)
        v, w = torch.where(k, z, v), torch.where(k, d2 / (d2 - d6).clamp_min(e), w)
        k = (vc <= 0) & (d1 >= 0) & (d3 <= 0)
        v, w = torch.where(k, d1 / (d1 - d3).clamp_min(e), v), torch.where(k, z, w)
        k = (d6 >= 0) & (d5 <= d6)
        v, w = torch.where(k, z, v), torch.where(k, z + 1, w)
        k = (d3 >= 0) & (d4 <= d3)
        v, w = torch.where(k, z + 1, v), torch.where(k, z, w)
        k = (d1 <= 0) & (d2 <= 0)
        v, w = torch.where(k, z, v), torch.where(k, z, w)
        r = ap - v[..., None] * ab - w[..., None] * ac
        j = (r * r).sum(2).argmin(1)
        g = torch.arange(len(j), device=D)
        v, w = v[g, j], w[g, j]
        P.append(A[j] + v[:, None] * (B - A)[j] + w[:, None] * (C - A)[j])
        J.append(j)
        W.append(torch.stack([1 - v - w, v, w], 1))
    return torch.cat(P), torch.cat(J), torch.cat(W)


def kurallar(M):
    n = len(M.ad)
    izin = np.zeros((n, n), bool)  # A köşesi B içinde OLMAMALI
    s = np.array(M.sis)
    izin[:] = s[:, None] != s[None]
    izin[s == "integumentary"] = False
    izin[:, s == "integumentary"] = False
    adlar = M.ad
    # aynı sistem: kas-kas (aynı kasın başları/kirişleri hariç) ve atardamar-toplardamar
    KIRIS = re.compile(r"tendon|aponeuros|fascia|linea alba|tract|raphe|galea|ligament|sheath|ring|retinacul", re.I)
    kok_ = [re.sub(r"^.* of (?=(left|right) )|^.* of (?!(left|right|hand|foot|thumb|neck))", "", re.sub(r" (FMA|VH_F|VHF)\S*.*$", "", y)).strip() for y in adlar]
    kas = np.array([x == "muscular" and not KIRIS.search(y) for x, y in zip(s, adlar)])
    izin |= kas[:, None] & kas[None] & (np.array(kok_)[:, None] != np.array(kok_)[None])
    at = np.array([x == "cardiovascular" and bool(re.search(r"arter|aort", y, re.I)) and not re.search("vein|venous", y, re.I) for x, y in zip(s, adlar)])
    ve = np.array([x == "cardiovascular" and bool(re.search(r"vein|vena|venous", y, re.I)) and not re.search("arter", y, re.I) for x, y in zip(s, adlar)])
    izin |= (at[:, None] & ve[None]) | (ve[:, None] & at[None])
    np.fill_diagonal(izin, False)
    for sa, ra, sb, rb in DOGAL:
        a = np.array([x == sa and bool(re.search(ra, y, re.I)) for x, y in zip(s, adlar)])
        b = np.array([x == sb and bool(re.search(rb, y, re.I)) for x, y in zip(s, adlar)])
        izin[np.ix_(a, b)] = False
        izin[np.ix_(b, a)] = False
    har = np.array([{"skeletal": 0.0, "muscular": 0.3, "integumentary": 0.0, "cardiovascular": 1.0, "nervous": 0.8}.get(x, 0.6) for x in s])
    for i, (x, y) in enumerate(zip(s, adlar)):
        if x == "skeletal" and BAG.search(y):
            har[i] = 0.15 if re.search("nasal|alar", y, re.I) else 0.0
        if re.search("external ear", y, re.I):
            har[i] = 0.0
        if x == "endocrine" and re.search("thym", y, re.I):
            har[i] = 0.4
        if re.search("omentum|mesocolon|mesentery", y, re.I):
            har[i] = 1.0
        if re.search("oblique|transversus abdominis|rectus abdominis|linea alba|diaphragm", y, re.I) and x == "muscular" and "capitis" not in y:
            har[i] = 0.06  # görünen karın duvarı yerinde kalsın, altındaki çekilsin (c6: duvar açıldı)
        if re.search("linea alba", y, re.I):
            har[i] = 0.3
        if x == "reproductive" and re.search(r"fat|lactif|mammary|lobul", y, re.I):
            har[i] = 1.0
        if x == "muscular" and re.search("pectoralis|rectus|serratus anterior", y, re.I):
            har[i] = 0.1
        if re.search(r"ventric|atri(um|al)|heart|septum", y, re.I) and x == "cardiovascular":
            har[i] = 0.3
        if re.search(r"tooth|teeth", y, re.I):
            har[i] = 0.0
    dis = np.array([bool(DISARI.search(y)) or x in ("integumentary", "sensory") or "rectus" in y and "ligament" in y for x, y in zip(s, adlar)])
    return izin, har, dis


def rapor(rap, ap, der, b, esik):
    u, t = torch.unique(ap, return_inverse=True)
    n = torch.zeros(len(u), device=D).index_add_(0, t, (der > esik).float())
    m = torch.zeros(len(u), device=D).scatter_reduce_(0, t, der, "amax")
    rap += [(int(a), b, int(c), float(d)) for a, c, d in zip(u.tolist(), n.tolist(), m.tolist())]


def yon_hazirla(M):
    """Duvarın doğru tarafı: gövde organı içe (gövde eksenine), meme dokusu dışa. Eksen: y dilimi başına gövde derisinin ortası."""
    P = M.X[M.vb[M.deri]:M.vb[M.deri + 1]]
    P = P[P[:, 0].abs() < 170]
    y0, y1 = float(P[:, 1].min()), float(P[:, 1].max())
    n = int((y1 - y0) / 20) + 1
    k = ((P[:, 1] - y0) / 20).long()
    M.ek_y0 = y0
    lo = torch.full((n, 3), 1e9, device=D).scatter_reduce_(0, k[:, None].expand(-1, 3), P, "amin")
    hi = torch.full((n, 3), -1e9, device=D).scatter_reduce_(0, k[:, None].expand(-1, 3), P, "amax")
    M.eksen = (lo + hi) / 2
    y = [M.X[M.vb[i]:M.vb[i + 1], 1] for i in range(len(M.ad))]
    kab = [i for i in range(len(M.ad)) if M.sis[i] == "skeletal" and re.search(r"rib\b|RIB_|costal|vertebra|sacrum|ilium", M.ad[i], re.I)]
    a, b = min(float(y[i].min()) for i in kab), max(float(y[i].max()) for i in kab if re.search("rib|RIB_|costal", M.ad[i], re.I))
    t = np.zeros(len(M.ad))
    for i in range(len(M.ad)):
        m = float(y[i].mean())
        if M.sis[i] in ("respiratory", "digestive") and a < m < b:  # böbrek/üreter omurga yanında: en yakın yüzey doğru
            t[i] = 1
        if M.sis[i] == "reproductive" and re.search("fat|lactif|mammary|lobul|nipple|areol", M.ad[i], re.I) and M.anahtar[i].startswith("HRA"):
            t[i] = -1
    M.taraf = torch.tensor(t, device=D, dtype=torch.float32)
    duv = [bool(re.search("oblique|transversus abdominis|rectus abdominis|linea alba|intercostal|subcostal|transversus thoracis|iliacus|psoas|quadratus lumborum|serratus|pectoralis|latissimus", y_, re.I)) or
           s_ == "skeletal" for y_, s_ in zip(M.ad, M.sis)]
    M.duvar = duv
    # akciğer: her yan kendi ortasına (omurgaya değil)
    ax_ = np.zeros(len(M.ad))
    for i in range(len(M.ad)):
        if M.sis[i] == "respiratory":
            m = float(M.X[M.vb[i]:M.vb[i + 1], 0].mean())
            ax_[i] = np.sign(m) * 70 if abs(m) > 25 else 0
    M.eksen_x = torch.tensor(ax_, device=D, dtype=torch.float32)
    log(f"yön kuralı: içe {int((t > 0).sum())} organ, dışa {int((t < 0).sum())} parça, duvar {sum(duv)}")


def yon_duzelt(M, Q, ap, yon):
    t = M.taraf[ap]
    e = M.eksen[((Q[:, 1] - M.ek_y0) / 20).long().clamp(0, len(M.eksen) - 1)]
    ic = torch.stack([e[:, 0] + M.eksen_x[ap] - Q[:, 0], torch.zeros(len(Q), device=D), e[:, 2] - Q[:, 2]], 1)
    ic = ic / ic.norm(dim=1, keepdim=True).clamp_min(1e-6) * t[:, None]
    ters = (t != 0) & ((ic * yon).sum(1) < 0)
    return torch.where(ters[:, None], ic, yon)


def algila(M, X, izin, har, dis, pay=0.4, topla=True):
    """Dönüş: itme toplamı, ağırlık, rapor listesi (A, B, sayı, en derin)."""
    N = len(X)
    itme = torch.zeros((N, 3), device=D)
    enb = torch.zeros(N, device=D)
    rap = []
    izt = torch.tensor(izin, device=D)
    h = torch.tensor(har, device=D, dtype=torch.float32)
    lo = torch.stack([X[M.vb[i]:M.vb[i + 1]].amin(0) for i in range(len(M.ad))])
    hi = torch.stack([X[M.vb[i]:M.vb[i + 1]].amax(0) for i in range(len(M.ad))])

    def ekle(ix, d):  # köşe başına en büyük itme
        b = d.norm(dim=1)
        m = b > enb[ix]
        itme[ix[m]] = d[m]
        enb[ix[m]] = b[m]

    for b in range(len(M.ad)):
        if M.kemik[b]:
            continue
        aday = izt[:, b] & (lo < hi[b]).all(1) & (hi > lo[b]).all(1)
        if not bool(aday.any()):
            continue
        ix = torch.cat([torch.arange(M.vb[a], M.vb[a + 1], device=D) for a in aday.nonzero()[:, 0].tolist()])
        q = X[ix]
        ix = ix[((q > lo[b]) & (q < hi[b])).all(1)]
        if len(ix) == 0:
            continue
        f = M.F[M.fb[b]:M.fb[b + 1]]
        A, B, C = X[f[:, 0]], X[f[:, 1]], X[f[:, 2]]
        ix = ix[sarim_k(X[ix], A, B, C) > 0.5]
        if len(ix) == 0:
            continue
        p, j, w = en_yakin(X[ix], A, B, C)
        d = p - X[ix]
        der = d.norm(dim=1)
        ap = M.vp[ix]
        rapor(rap, ap, der, b, 0.5)
        if topla:
            yon = d / der[:, None].clamp_min(1e-6)
            if M.duvar[b]:
                yon = yon_duzelt(M, X[ix], ap, yon)
            tam = yon * (der + pay)[:, None]
            pa = h[ap] / (h[ap] + h[b]).clamp_min(1e-6)
            ekle(ix, tam * pa[:, None])
            if har[b] > 0:
                for c in range(3):
                    t = -tam * (1 - pa)[:, None]
                    m = w[:, c] > 0.2
                    # aynı köşeye birden çok itme: en büyüğü (sırala, sonuncu kazanır)
                    v, tt = f[j[m], c], t[m]
                    o = tt.norm(dim=1).argsort()
                    u, ters = torch.unique(v[o], return_inverse=True)
                    son = torch.zeros((len(u), 3), device=D)
                    en = torch.zeros(len(u), device=D, dtype=torch.long).scatter_reduce_(0, ters, torch.arange(len(ters), device=D), "amax", include_self=False)
                    son = tt[o][en]
                    ekle(u, son)
    # sabit alanlar: gerçek kemik (yapışan/doğal çiftler hariç) ve deri
    if getattr(M, "sabit_atla", False):
        return itme, enb, rap
    S = M.sabit
    kizin = torch.tensor(izin[:, M.kemik].any(1), device=D)[M.vp]
    bx = getattr(M, "beyin_ix", None)
    if bx is not None:  # beyin: kemik yerine kafatası boşluğunun içinde kalma (ince kemikten yanlış tarafa çıkmasın)
        kizin = kizin.clone()
        kizin[bx] = False
        g = ((X[bx] - M.bos_lo)).clamp_min(0)
        g = torch.minimum(g, torch.tensor(M.bos_i.shape[:3], device=D) - 1).round().long()
        h = M.bos_i[g[:, 0], g[:, 1], g[:, 2]].float() + M.bos_lo
        dv = h - X[bx]
        der = dv.norm(dim=1)
        m = der > 1.2
        if bool(m.any()):
            rapor(rap, M.vp[bx[m]], der[m] - 0.7, -3, 0.5)
            if topla:
                ekle(bx[m], dv[m])
    for F, sec, kod, esik in ((S.kemik, kizin, -2, 0.5), (S.deri, ~torch.tensor(dis, device=D)[M.vp], -1, 0.5)):
        ix = sec.nonzero()[:, 0]
        u = S.ornek(F, X[ix])
        m = u < 0
        ix, der = ix[m], -u[m]
        if len(ix) == 0:
            continue
        rapor(rap, M.vp[ix], der, kod, esik)
        if topla:
            yn = S.egim(F, X[ix])
            if kod == -2:
                yn = yon_duzelt(M, X[ix], M.vp[ix], yn)
            ekle(ix, yn * (der + pay)[:, None])
    return itme, enb, rap


def grafik(M, X0):
    """Kenarlar: ağ + iç destek (karşı duvardaki en yakın köşe; boru ve organ ezilmesin) + aynı sistemde komşu parça bağı."""
    X = X0.cpu().numpy().astype(np.float64)
    f = M.F.cpu().numpy()
    vp = M.vp.cpu().numpy()
    N = len(X)
    ag = np.concatenate([f[:, [0, 1]], f[:, [1, 2]], f[:, [2, 0]]])
    fn = np.cross(X[f[:, 1]] - X[f[:, 0]], X[f[:, 2]] - X[f[:, 0]])
    nr = np.stack([sum(np.bincount(f[:, k], fn[:, c], N) for k in range(3)) for c in range(3)], 1)
    nr /= np.maximum(np.linalg.norm(nr, axis=1, keepdims=True), 1e-12)
    des = []
    for i in range(len(M.ad)):
        if M.kemik[i] or i == M.deri:
            continue
        a, b = M.vb[i], M.vb[i + 1]
        P, n = X[a:b], nr[a:b]
        t = cKDTree(P)
        kal = np.arange(b - a)
        kok = (P.max(0) - P.min(0)).max()
        # normal boyunca iki yöne artan uzaklıkta: karşı duvarda (normali ters) en yakın köşe
        for u in (1, 2, 3, 5, 8, 12, 18, 27, 40):
            if len(kal) == 0 or u > kok:
                break
            for yon in (-1, 1):
                d, j = t.query(P[kal] + yon * u * n[kal], distance_upper_bound=max(0.8, 0.35 * u))
                ok = np.isfinite(d)
                ok[ok] &= (n[kal[ok]] * n[j[ok]]).sum(1) < -0.4
                des.append(np.stack([kal[ok] + a, j[ok] + a], 1))
                kal = kal[~ok]
                if len(kal) == 0:
                    break
    des = np.concatenate(des)
    s = np.array([SIS.index(x) for x in M.sis])[vp]
    ek = []
    for k in range(len(SIS)):
        i = np.nonzero(s == k)[0]
        kk, uz = (12, 2.5) if SIS[k] in ("muscular", "digestive") else (6, 1.0)  # kas levhaları birbirinden ayrılmasın
        dd, c = cKDTree(X[i]).query(X[i], k=kk, distance_upper_bound=uz, workers=-1)
        c = i[np.stack([np.repeat(np.arange(len(i)), kk), c.ravel()], 1)[np.isfinite(dd).ravel()]]
        ek.append(c[(vp[c[:, 0]] != vp[c[:, 1]]) | (dd[np.isfinite(dd)] < 0.02)])
    ek = np.concatenate(ek)
    e = np.concatenate([ag, des, ek])
    w = np.concatenate([np.full(len(ag), 0.5), np.where(np.array([SIS.index(x) for x in M.sis])[vp[des[:, 0]]] == 1, 6.0, 2.0), np.full(len(ek), 6.0)]).astype(np.float32)
    # ince örtü, timus, akciğer, kalp: bütün olarak kaysın, yerel delinip yarılmasın
    sert = np.ones(len(M.ad), np.float32)
    for i, (x, y) in enumerate(zip(M.sis, M.ad)):
        if re.search("omentum|mesocolon|mesentery|thymus|esophagus", y, re.I):
            sert[i] = 10
        elif x == "respiratory" or (x == "cardiovascular" and re.search(r"ventric|atri(um|al)|heart|septum", y, re.I)):
            sert[i] = 5
        elif x in ("cardiovascular", "nervous") and "Allen" not in M.anahtar[i]:
            sert[i] = 12  # boru: ezilip şerit olmasın, bütün kesit kaysın (c13: femoral ven buruştu)
        elif re.search("subscapularis|semispinalis|serratus posterior|transversus thoracis", y, re.I):
            sert[i] = 3
    w = w * np.sqrt(sert[vp[e[:, 0]]] * sert[vp[e[:, 1]]])
    m = e[:, 0] != e[:, 1]
    e, w = e[m], w[m]
    i = np.concatenate([e[:, 0], e[:, 1]])
    j = np.concatenate([e[:, 1], e[:, 0]])
    w = np.concatenate([w, w])
    W = torch.sparse_coo_tensor(torch.tensor(np.stack([i, j]), device=D), torch.tensor(w, device=D), (N, N)).coalesce()
    M.ei, M.ej = W.indices()
    M.ew = W.values()
    M.W = W.to_sparse_csr()
    M.dg = torch.zeros(N, device=D).index_add_(0, M.ei, M.ew)
    M.R = torch.eye(3, device=D).expand(N, 3, 3).clone()
    log(f"grafik: {N} köşe, {len(M.ei) // 2} kenar; iç destek {len(des)}, parça bağı {len(ek)}")


def don(M, X, X0, it=4):
    """Köşe başına yerel dönme (Müller 2016, önceki turdan sürer)."""
    dx, d0 = X[M.ej] - X[M.ei], X0[M.ej] - X0[M.ei]
    S = torch.zeros((len(X), 9), device=D).index_add_(0, M.ei, (dx[:, :, None] * d0[:, None, :] * M.ew[:, None, None]).reshape(-1, 9)).reshape(-1, 3, 3)
    R = M.R
    for _ in range(it):
        o = torch.cross(R, S, dim=1).sum(2) / ((R * S).sum((1, 2)).abs()[:, None] + 1e-6)
        a = o.norm(dim=1, keepdim=True)
        k = o / a.clamp_min(1e-9)
        c, sn = torch.cos(a)[..., None], torch.sin(a)[..., None]
        kx = torch.cross(k[:, :, None].expand(-1, 3, 3), R, dim=1)
        kk = k[:, :, None] * (k[:, None, :] @ R)
        R = R * c + kx * sn + kk * (1 - c)
    M.R = R


def arap(M, X, X0, hedef, w, lam, it=50, ic=2):
    for _ in range(ic):
        don(M, X, X0)
        d0 = X0[M.ei] - X0[M.ej]
        Rd = (0.5 * (M.R[M.ei] + M.R[M.ej]) @ d0[:, :, None])[:, :, 0]
        rhs = w[:, None] * hedef + lam * torch.zeros_like(X).index_add_(0, M.ei, Rd * M.ew[:, None])
        dg = w + lam * M.dg
        A = lambda u: dg[:, None] * u - lam * (M.W @ u)  # noqa: E731
        r = rhs - A(X)
        z = r / dg[:, None]
        p = z.clone()
        rz = (r * z).sum()
        for _k in range(it):
            Ap = A(p)
            al = rz / (p * Ap).sum().clamp_min(1e-20)
            X = X + al * p
            r = r - al * Ap
            z = r / dg[:, None]
            rn = (r * z).sum()
            p = z + rn / rz.clamp_min(1e-30) * p
            rz = rn
    return X


def beyin(M, X):
    """Allen beynini kafatası boşluğuna sığdır (tek pürüzsüz alan)."""
    g = [i for i, k in enumerate(M.anahtar) if "Allen" in k]
    if not g:
        return X
    ix = torch.cat([torch.arange(M.vb[i], M.vb[i + 1], device=D) for i in g])
    p = X[ix].cpu().numpy().astype(float)
    lo, hi = p.min(0) - 25, p.max(0) + 25
    n = np.ceil(hi - lo).astype(int)
    kem = np.zeros(n, bool)
    izg = torch.tensor(np.stack(np.meshgrid(*[np.arange(k) for k in n], indexing="ij"), -1).reshape(-1, 3) + lo, dtype=torch.float32, device=D)
    for i in range(len(M.ad)):
        if M.sis[i] != "skeletal" or BAG.search(M.ad[i]):
            continue
        v = X[M.vb[i]:M.vb[i + 1]]
        a, b = v.amin(0), v.amax(0)
        m = ((izg > a) & (izg < b)).all(1).nonzero()[:, 0]
        if len(m) == 0:
            continue
        f = M.F[M.fb[i]:M.fb[i + 1]]
        ic = m[sarim(izg[m], X[f[:, 0]], X[f[:, 1]], X[f[:, 2]]) > 0.5]
        kem.reshape(-1)[ic.cpu().numpy()] = True
    # boşluk: kemikten 3 mm uzak, beynin ağırlık merkezini içeren bileşen, geri büyütülmüş
    uz = ndimage.distance_transform_edt(~kem)
    t = np.zeros(n, bool)
    q = np.clip((p - lo).astype(int), 0, n - 1)
    t[tuple(q.T)] = True
    t = ndimage.binary_closing(t, iterations=6) | t
    t = ndimage.binary_fill_holes(t)  # beyin hacmi
    lab, k = ndimage.label((uz > 3) & t)
    boy = np.bincount(lab.ravel())
    boy[0] = 0
    cek = lab == boy.argmax()
    bos = (ndimage.distance_transform_edt(~cek) < 2.6) & ~kem
    log(f"beyin: {len(g)} parça, beyin hacmi {t.sum() / 1000:.0f} mL, uygun boşluk {bos.sum() / 1000:.0f} mL, bileşen {k}")
    di, ind = ndimage.distance_transform_edt(~bos, return_indices=True)
    M.bos_i = torch.tensor(np.stack(ind, -1).astype(np.int16), device=D)
    M.bos_lo = torch.tensor(lo, device=D, dtype=torch.float32)
    Y = p.copy()
    for tur in range(60):  # bütün beyin için tek afin (konum + eksen başına ölçek)
        c = [np.clip((Y - lo)[:, k], 0, n[k] - 1.001) for k in range(3)]
        dd = ndimage.map_coordinates(di, c, order=1)
        v = dd > 0.3
        if v.mean() < 0.035:
            break
        ci = np.round(np.stack(c, 1)).astype(int)
        h = np.stack([ind[k][tuple(ci.T)] for k in range(3)], 1) + lo
        w = np.where(v, 1.0, 0.03)
        G = np.concatenate([Y, np.ones((len(Y), 1))], 1)
        T = np.where(v[:, None], h, Y)
        Y = G @ np.linalg.solve((G * w[:, None]).T @ G, (G * w[:, None]).T @ T)
    Af = np.linalg.lstsq(np.concatenate([p, np.ones((len(p), 1))], 1), Y, rcond=None)[0]
    log(f"  beyin afin: {tur} tur, tekil ölçekler {np.round(np.linalg.svd(Af[:3])[1], 3).tolist()}, hacim oranı {abs(np.linalg.det(Af[:3])):.2f}, dışarıda %{v.mean() * 100:.1f} en derin {dd.max():.1f} mm")
    M.beyin_ix, M.beyin_rest = ix, torch.tensor(Y, dtype=torch.float32, device=D)
    for tur in range(10):
        c = [np.clip((Y - lo)[:, k], 0, n[k] - 1.001) for k in range(3)]
        dd = ndimage.map_coordinates(di, c, order=1)
        v = dd > 0.3
        log(f"  beyin turu {tur}: boşluk dışı köşe %{v.mean() * 100:.1f}, en derin {dd.max():.1f} mm")
        if v.mean() < 0.002:
            break
        ci = np.round(np.stack(c, 1)).astype(int)
        h = np.stack([ind[k][tuple(ci.T)] for k in range(3)], 1) + lo
        d = np.where(v[:, None], h - Y, 0)
        al = Alan(lo / 1000, hi / 1000, 0.006, D)
        al.coz(Y / 1000, (Y + d) / 1000, np.where(v, 1.0, 0.15), 1.0, 0.05, 600)
        al = al.incelt(0.003)
        al.coz(Y / 1000, (Y + d) / 1000, np.where(v, 1.0, 0.15), 1.0, 0.05, 600)
        Y = Y + al.ornek(Y / 1000) * 1000
    X = X.clone()
    X[ix] = torch.tensor(Y, dtype=torch.float32, device=D)
    return X


ADK = {-1: "DERİ", -2: "KEMİK", -3: "KAFATASI DIŞI"}


def ozet(M, rap):
    c = {}
    for a, b, n, d in rap:
        if n == 0:
            continue
        k = (M.sis[a], ADK.get(b) or M.sis[b])
        x = c.setdefault(k, [0, 0, 0.0, ""])
        x[0] += 1
        x[1] += n
        if d > x[2]:
            x[2], x[3] = d, f"{M.ad[a]} / {ADK.get(b) or M.ad[b]}"
    return c


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("models")
    ap.add_argument("terms")
    ap.add_argument("beden")
    ap.add_argument("cikti")
    ap.add_argument("--tur", type=int, default=80)
    ap.add_argument("--basla", default="", help="önceki yeni.npz: oradan sürdür")
    ap.add_argument("--a", type=float, default=2.0)
    ap.add_argument("--b", type=float, default=0.1)
    ap.add_argument("--w0", type=float, default=0.02)
    o = ap.parse_args()
    os.makedirs(o.cikti, exist_ok=True)
    kadin = o.beden == "kadin"
    M = yukle(os.path.join(o.models, "female") if kadin else o.models, json.load(open(o.terms)), "HRA:VH_F_skin" if kadin else "FMA7163")
    izin, har, dis = kurallar(M)
    json.dump({"deri_disi_dogal": [M.ad[i] for i in np.nonzero(dis)[0]], "dogal_ciftler": DOGAL}, open(os.path.join(o.cikti, "istisna.json"), "w"), ensure_ascii=False, indent=1)
    X = M.X.clone()
    X0 = M.X
    M.kemik = np.array([x == "skeletal" and not BAG.search(y) for x, y in zip(M.sis, M.ad)])
    log(f"{o.beden}: {len(M.ad)} parça, {len(X)} köşe, {len(M.F)} üçgen")
    import hashlib
    import pickle
    onb = f"/content/onbellek/{hashlib.sha256(M.X.cpu().numpy().tobytes()).hexdigest()[:16]}-v2.pkl"
    if os.path.exists(onb):
        lo_, de_, ke_ = pickle.load(open(onb, "rb"))
        M.sabit = Sabit.__new__(Sabit)
        M.sabit.lo, M.sabit.deri, M.sabit.kemik = lo_, torch.tensor(de_, device=D), torch.tensor(ke_, device=D)
        log("sabit alanlar önbellekten")
    else:
        M.sabit = Sabit(M)
        try:
            os.makedirs("/content/onbellek", exist_ok=True)
            pickle.dump((M.sabit.lo, M.sabit.deri.cpu().numpy(), M.sabit.kemik.cpu().numpy()), open(onb, "wb"), protocol=4)
        except OSError as e:
            log("önbellek yazılamadı", e)
    yon_hazirla(M)
    _, _, rap = algila(M, X, izin, har, dis, topla=False)
    once = ozet(M, rap)
    log("ÖNCE " + "; ".join(f"{a}->{b}: {x[0]} çift {x[1]} köşe {x[2]:.1f} mm" for (a, b), x in sorted(once.items(), key=lambda t: -t[1][1])))
    if kadin:
        X = beyin(M, X)
    X0 = M.X.clone()
    if getattr(M, "beyin_ix", None) is not None:
        X0[M.beyin_ix] = M.beyin_rest  # beynin asıl şekli = afin oturtulmuş hâli
    grafik(M, X0)
    if o.basla:
        z = np.load(o.basla)
        X = torch.tensor(np.concatenate([z[f"{M.sis[i]}/{M.sira[i]}"] for i in range(len(M.ad))]) * 1000, device=D, dtype=torch.float32)
        X[M.vb[M.deri]:M.vb[M.deri + 1]] = M.X[M.vb[M.deri]:M.vb[M.deri + 1]]
    yon_hazirla(M)
    M.kas_v = torch.tensor(np.array(M.sis) == "muscular", device=D)[M.vp]
    hafiza = torch.zeros(len(X), device=D)
    hv = torch.tensor(har, device=D, dtype=torch.float32)[M.vp]
    sabit = hv == 0
    eniyi = (1e18, X.clone(), [])
    for tur in range(o.tur + 1):
        itme, enb, rap = algila(M, X, izin, har, dis)
        n = sum(r[2] for r in rap)
        dm = max([r[3] for r in rap if r[2]] or [0])
        if tur % 5 == 0 or tur == o.tur:
            log(f"tur {tur}: {sum(r[2] > 0 for r in rap)} çift, {n} köşe, en derin {dm:.1f} mm")
        if n < eniyi[0]:
            eniyi = (n, X.clone(), rap)
        if n == 0 or tur == o.tur:
            break
        # şekil koruyan adım (ARAP): başta sert, sonda ihlalleri kapatacak kadar yumuşak
        o_ = tur / o.tur
        lam = (3.0 if o_ < 0.12 else 1.0 if o_ < 0.25 else 0.3 if o_ < 0.4 else 0.1 if o_ < 0.5 else 0.05 if o_ < 0.62 else 0.025 if o_ < 0.76 else 0.012 if o_ < 0.9 else 0.008) if not o.basla else (0.1 if o_ < 0.15 else 0.03 if o_ < 0.45 else 0.015 if o_ < 0.75 else 0.008)
        v = enb > 0
        # temas hafızası: çakışmadan yeni çıkan köşe birkaç tur yerinde tutulur (esneyip geri girmesin)
        hafiza = torch.where(v, 1.0, hafiza * 0.9)
        w = hafiza.clamp_min(o.w0)
        w = torch.where(sabit, 1e4, w)
        hedef = X + itme * v[:, None]
        # ihlali olmayan kas köşesi asıl yerine döner; güç sertlikle birlikte azalır (düşük sertlikte basamak yapmasın)
        don_ = M.kas_v & (hafiza < 0.3)
        hedef = torch.where(don_[:, None], X0, hedef)
        w = torch.where(don_, torch.full_like(w, 0.03 * min(1.0, lam)), w)
        w = torch.where(~don_ & (hafiza < o.w0), torch.full_like(w, o.w0 * min(1.0, lam * 3)), w)
        w = torch.where(sabit, 1e4, w)
        hedef[sabit] = X0[sabit]
        Y = arap(M, X, X0, hedef, w, lam)
        u = Y - X
        u = u * (5.0 / u.norm(dim=1, keepdim=True).clamp_min(5.0))
        u[sabit] = 0
        X = X + u
    n, X, rap = eniyi
    # yalnız denetim: aynı sistem içindeki çiftler (itilmez)
    s_ = np.array(M.sis)
    ayni = (s_[:, None] == s_[None]) & ~np.eye(len(s_), dtype=bool)
    ayni[s_ == "integumentary"] = False
    kem, M.kemik = M.kemik, np.zeros(len(s_), bool)
    ic = {}
    for ad_, Q in (("once", M.X), ("sonra", X)):
        M.sabit_atla = True
        _, _, q = algila(M, Q, ayni, har, dis, topla=False)
        ic[ad_] = [(M.sis[a], M.ad[a], M.ad[b], c, d) for a, b, c, d in q if c]
        oz = {}
        for x in ic[ad_]:
            o2 = oz.setdefault(x[0], [0, 0, 0.0])
            o2[0] += 1; o2[1] += x[3]; o2[2] = max(o2[2], round(x[4], 1))  # noqa: E702
        log("AYNI SİSTEM", ad_, "(çift, köşe, en derin):", oz)
    M.kemik, M.sabit_atla = kem, False
    json.dump(ic, open(os.path.join(o.cikti, "ayni-sistem.json"), "w"), ensure_ascii=False)
    son = ozet(M, rap)
    kay = (X - M.X).norm(dim=1)
    log("SONRA " + "; ".join(f"{a}->{b}: {x[0]} çift {x[1]} köşe {x[2]:.1f} mm ({x[3]})" for (a, b), x in sorted(son.items(), key=lambda t: -t[1][1])))
    R = []
    XX, X00 = X.cpu().numpy(), M.X.cpu().numpy()
    F = M.F.cpu().numpy()
    hac = lambda P, t: abs(np.einsum("ij,ij->i", P[t[:, 0]] - P[t[0, 0]], np.cross(P[t[:, 1]] - P[t[0, 0]], P[t[:, 2]] - P[t[0, 0]])).sum() / 6000)  # noqa: E731
    k = kay.cpu().numpy()
    for i in range(len(M.ad)):
        t = F[M.fb[i]:M.fb[i + 1]]
        q = k[M.vb[i]:M.vb[i + 1]]
        a, b = hac(X00.astype(float), t), hac(XX.astype(float), t)
        R.append(dict(sistem=M.sis[i], anahtar=M.anahtar[i], ad=M.ad[i], kayma_ort=float(q.mean()), kayma_max=float(q.max()), hacim_once=a, hacim_oran=b / a if a > 1e-6 else 1.0))
    for s in SIS:
        q = np.concatenate([k[M.vb[i]:M.vb[i + 1]] for i in range(len(M.ad)) if M.sis[i] == s])
        r = np.array([x["hacim_oran"] for x in R if x["sistem"] == s and x["hacim_once"] > 0.5] or [1])
        log(f"  {s:15s} kayma ort {q.mean():.2f} %99 {np.quantile(q, .99):.1f} en çok {q.max():.1f} mm | hacim oranı p5 {np.quantile(r, .05):.2f} ortanca {np.median(r):.2f} p95 {np.quantile(r, .95):.2f}")
    np.savez(os.path.join(o.cikti, "yeni.npz"), **{f"{M.sis[i]}/{M.sira[i]}": XX[M.vb[i]:M.vb[i + 1]] / 1000 for i in range(len(M.ad))})
    duz = lambda c: {f"{a}->{b}": x for (a, b), x in c.items()}  # noqa: E731
    json.dump({"once": duz(once), "sonra": duz(son), "kalan": [(M.ad[a], ADK.get(b) or M.ad[b], M.sis[a], n, d) for a, b, n, d in sorted(rap, key=lambda r: -r[3]) if n], "parca": R},
              open(os.path.join(o.cikti, "olcu.json"), "w"), ensure_ascii=False)
    log("bitti")


if __name__ == "__main__":
    main()
