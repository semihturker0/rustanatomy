"""Anatomi aktarımı (22 Ara 2026): erkek (BodyParts3D) kas setini TEK bir hacim deformasyonuyla kadın iskeleti ve derisine
giydirir (Ali-Hamadi vd. 2013 fikri). Kaslar tek tek değil, aynı alanla taşınır: aralarında yarık açılmaz, üslup bozulmaz.

Girdi (`disa/`, `crates/anatomy-prep/src/aktarim.rs` yazar; `cache.rs` biçimi, glTF metre):
  kemik-erkek.bin, kemik-kadin.bin, benzerlik.tsv, erkek.bin; ayrıca kadin.bin (kadın derisi, meme bezleri; hazirla.py).
Yöntem:
  1. Kemik kısıtları: erkek kemik köşesi p -> S(p) (hattın ICP benzerliği) -> kadın kemiğinde en yakın nokta (sınır içinde).
  2. Alan: erkek bedeni kutusunda ızgara, yer değiştirme u; enerji  a*|Δu|^2 + b*|∇u|^2 + w*Σ|u(x_i)-d_i|^2  (u(x) üç doğrusal).
     GPU'da matrissiz eşlenik gradyan, kabadan inceye (8 -> 4 -> 2 mm).
  3. Deri kısıtları (isteğe bağlı): taşınan erkek derisi <-> kadın derisi en yakın noktalar, iki yönlü, normaller uyumlu; meme
     bezi çevresi dışarıda (yoksa pectoralis memenin içine şişer). Birkaç turda yenilenir.
  4. Kaslar alanla taşınır; ölçüler: kısıt artıkları, katlanma (det J <= 0), kas hacim oranları.
Çıktı ($CIKTI/<kip>/): aktarilmis.bin (MALE:<FMA> anahtarlı kaslar + erkek derisi + kemikler), olcu.json.
"""
import argparse
import json
import math
import os
import struct
import sys
import time

import numpy as np
from scipy.spatial import cKDTree


# ---------------------------------------------------------------- cache.rs biçimi
def oku(yol):
    with open(yol, "rb") as f:
        b = f.read()
    assert b[:4] == b"RAFP", yol
    ver, n = struct.unpack_from("<II", b, 4)
    assert ver == 1, ver
    o = 12
    out = []
    for _ in range(n):
        s = []
        for _ in range(2):
            (L,) = struct.unpack_from("<I", b, o)
            o += 4
            s.append(b[o:o + L].decode())
            o += L
        (nv,) = struct.unpack_from("<I", b, o)
        o += 4
        pos = np.frombuffer(b, "<f4", nv * 3, o).reshape(-1, 3).astype(np.float64)
        o += nv * 12
        (ni,) = struct.unpack_from("<I", b, o)
        o += 4
        idx = np.frombuffer(b, "<u4", ni, o).astype(np.int64)
        o += ni * 4
        out.append((s[0], s[1], pos, idx))
    return out


def yaz(yol, parcalar):
    body = bytearray()
    for key, sis, pos, idx in parcalar:
        for s in (key, sis):
            e = s.encode()
            body += struct.pack("<I", len(e)) + e
        p = np.ascontiguousarray(pos, "<f4")
        body += struct.pack("<I", len(p)) + p.tobytes()
        i = np.ascontiguousarray(idx, "<u4")
        body += struct.pack("<I", len(i)) + i.tobytes()
    with open(yol, "wb") as f:
        f.write(b"RAFP" + struct.pack("<II", 1, len(parcalar)) + bytes(body))


def benzerlik(yol):
    d = {}
    with open(yol) as f:
        next(f)
        for satir in f:
            a = satir.rstrip("\n").split("\t")
            x = np.array(list(map(float, a[1:])))
            d[a[0]] = (x[0], x[1:10].reshape(3, 3), x[10:13])
    return d


def normaller(pos, idx):
    t = idx.reshape(-1, 3)
    fn = np.cross(pos[t[:, 1]] - pos[t[:, 0]], pos[t[:, 2]] - pos[t[:, 0]])
    n = np.zeros_like(pos)
    for k in range(3):
        np.add.at(n, t[:, k], fn)
    return n / np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)


def hacim(pos, idx):
    t = idx.reshape(-1, 3)
    return float(np.einsum("ij,ij->i", pos[t[:, 0]], np.cross(pos[t[:, 1]], pos[t[:, 2]])).sum() / 6.0)


# ---------------------------------------------------------------- kısıtlar
def kemik_kisitlari(km, kf, S, sinir):
    """Erkek kemik köşesi -> (kaynak, hedef). Hedef: S(p)'ye kadın kemiğinde en yakın nokta; uzaksa S(p)."""
    src, dst, kac, rap = [], [], 0, {}
    for (ad, _, pm, _), (ad2, _, pf, _) in zip(km, kf):
        assert ad == ad2
        if ad == "gövde":  # omurga+sakrum toplu çapası: aynı kemikler kendi çapalarında var
            continue
        if len(pm) == 0 or len(pf) == 0:
            rap[ad] = "boş"
            continue
        s, R, t = S[ad]
        q = s * pm @ R.T + t
        d, j = cKDTree(pf).query(q)
        yakin = d < sinir
        hedef = np.where(yakin[:, None], pf[j], q)
        kac += int((~yakin).sum())
        rap[ad] = float(np.median(d) * 1000)
        src.append(pm)
        dst.append(hedef)
    return np.concatenate(src), np.concatenate(dst), kac, rap


def deri_kisitlari(m_src, m_now, m_nrm, f_pos, f_nrm, sinir, dislanan):
    """İki yönlü en yakın nokta. Dönüş: kaynak (erkek uzayı), hedef (kadın uzayı)."""
    tf = cKDTree(f_pos)
    d, j = tf.query(m_now)
    ok = (d < sinir) & ((m_nrm * f_nrm[j]).sum(1) > 0.5) & ~dislanan[j]
    src = [m_src[ok]]
    dst = [f_pos[j[ok]]]
    tm = cKDTree(m_now)
    d2, i2 = tm.query(f_pos)
    ok2 = (d2 < sinir) & ((f_nrm * m_nrm[i2]).sum(1) > 0.5) & ~dislanan
    src.append(m_src[i2[ok2]])
    dst.append(f_pos[ok2])
    return np.concatenate(src), np.concatenate(dst), float(np.median(d[ok]) * 1000) if ok.any() else -1.0


# ---------------------------------------------------------------- ızgara alanı (torch)
class Alan:
    def __init__(self, lo, hi, h, dev):
        import torch

        self.t = torch
        self.h = h
        self.lo = np.asarray(lo, np.float64)
        self.n = np.ceil((np.asarray(hi) - self.lo) / h).astype(int) + 1  # x, y, z
        self.dev = dev
        self.u = torch.zeros((3, self.n[2], self.n[1], self.n[0]), device=dev, dtype=torch.float32)

    def _w(self, x):
        t = self.t
        g = (x - self.lo) / self.h
        g = np.clip(g, 0, self.n - 1.0001)
        i0 = np.floor(g).astype(np.int64)
        f = g - i0
        idx, wt = [], []
        for dz in (0, 1):
            for dy in (0, 1):
                for dx in (0, 1):
                    ii = i0 + np.array([dx, dy, dz])
                    w = (f[:, 0] if dx else 1 - f[:, 0]) * (f[:, 1] if dy else 1 - f[:, 1]) * (f[:, 2] if dz else 1 - f[:, 2])
                    idx.append((ii[:, 2] * self.n[1] + ii[:, 1]) * self.n[0] + ii[:, 0])
                    wt.append(w)
        return (t.tensor(np.stack(idx, 1), device=self.dev), t.tensor(np.stack(wt, 1), device=self.dev, dtype=t.float32))

    def ornek(self, x, u=None):
        u = self.u if u is None else u
        idx, wt = self._w(x)
        flat = u.reshape(3, -1)
        v = (flat[:, idx] * wt[None]).sum(-1)  # 3 x N
        return v.T.double().cpu().numpy()

    def _K(self, u):
        """-Δ (7 nokta, Neumann: kenar dışı = kendisi)."""
        t = self.t
        p = t.nn.functional.pad(u[None], (1, 1, 1, 1, 1, 1), mode="replicate")[0]
        return 6 * u - (p[:, 2:, 1:-1, 1:-1] + p[:, :-2, 1:-1, 1:-1] + p[:, 1:-1, 2:, 1:-1] + p[:, 1:-1, :-2, 1:-1]
                        + p[:, 1:-1, 1:-1, 2:] + p[:, 1:-1, 1:-1, :-2])

    def coz(self, src, dst, wts, a, b, iters, tol=1e-6):
        """min a/h_mm*|K u|^2 + b*h_mm*|K^½ u|^2 + Σ w|P u - d|^2 ; CG, başlangıç self.u."""
        t = self.t
        hm = self.h * 1000.0
        idx, wt = self._w(src)
        d = t.tensor((dst - src) * 1000.0, device=self.dev, dtype=t.float32)  # mm
        cw = t.tensor(wts, device=self.dev, dtype=t.float32)
        N = idx.shape[0]
        sh = self.u.shape
        nflat = self.u[0].numel()

        def P(u):
            return (u.reshape(3, -1)[:, idx] * wt[None]).sum(-1)  # 3 x N

        def PT(r):  # r: 3 x N
            out = t.zeros((3, nflat), device=self.dev, dtype=t.float32)
            v = r[:, :, None] * wt[None]
            for c in range(3):
                out[c].index_add_(0, idx.reshape(-1), v[c].reshape(-1))
            return out.reshape(sh)

        aa, bb = a / hm, b * hm

        def A(u):
            k = self._K(u)
            return aa * self._K(k) + bb * k + PT(P(u) * cw) + 1e-8 * u

        u = self.u * 1000.0  # mm
        rhs = PT(d.T * cw)
        r = rhs - A(u)
        z = r.clone()
        rr = (r * r).sum()
        r0 = float(t.sqrt((rhs * rhs).sum()))
        for k in range(iters):
            Az = A(z)
            al = rr / (z * Az).sum()
            u = u + al * z
            r = r - al * Az
            rn = (r * r).sum()
            if float(t.sqrt(rn)) < tol * r0:
                break
            z = r + (rn / rr) * z
            rr = rn
        self.u = u / 1000.0
        res = (P(u) - d.T).norm(dim=0)
        return k + 1, float(t.sqrt(rn)) / max(r0, 1e-30), float(res.median()), float(t.quantile(res[:min(N, 10_000_000)], 0.95))

    def incelt(self, h):
        """Alanı yeni (ince) ızgaraya üç doğrusal örnekle taşı."""
        t = self.t
        yeni = Alan(self.lo, self.lo + (self.n - 1) * self.h, h, self.dev)
        zs, ys, xs = [np.arange(k) * h for k in yeni.n[::-1]]
        out = t.zeros_like(yeni.u)
        for zi in range(yeni.n[2]):
            X, Y = np.meshgrid(xs, ys, indexing="xy")
            p = np.stack([X.ravel(), Y.ravel(), np.full(X.size, zs[zi])], 1) + self.lo
            v = self.ornek(p)
            out[:, zi] = t.tensor(v.T.reshape(3, yeni.n[1], yeni.n[0]), device=self.dev, dtype=t.float32)
        yeni.u = out
        return yeni

    def katlanma(self):
        """det(I + ∇u) dağılımı (merkezi fark)."""
        t = self.t
        u = self.u
        g = []
        for ax in (3, 2, 1):  # x, y, z
            g.append((t.roll(u, -1, ax) - t.roll(u, 1, ax)) / (2 * self.h))
        J = t.stack(g, -1)  # 3(bileşen) x Z x Y x X x 3(türev)
        J = J[:, 1:-1, 1:-1, 1:-1].permute(1, 2, 3, 0, 4) + t.eye(3, device=self.dev)
        det = t.linalg.det(J.reshape(-1, 3, 3))
        del J
        q = det[:: max(1, det.numel() // 8_000_000)]  # torch.quantile 16 M öğe sınırı
        return float(det.min()), float((det <= 0).float().mean()), float(q.quantile(0.001)), float(q.quantile(0.999))


# ---------------------------------------------------------------- ana akış
def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("girdi")
    ap.add_argument("cikti")
    ap.add_argument("--kip", default="kemik+deri", help="kemik | kemik+deri")
    ap.add_argument("--izgara", default="8,4,2", help="mm, kabadan inceye")
    ap.add_argument("--a", type=float, default=1.0, help="|Δu|^2 ağırlığı")
    ap.add_argument("--b", type=float, default=0.05, help="|∇u|^2 ağırlığı")
    ap.add_argument("--deri-w", type=float, default=0.5)
    ap.add_argument("--deri-tur", type=int, default=3)
    ap.add_argument("--kemik-sinir", type=float, default=0.010, help="m")
    ap.add_argument("--deri-sinir", default="0.06,0.04,0.025", help="m, tur başına")
    ap.add_argument("--meme-pay", type=float, default=0.03, help="m: meme bezine bu kadar yakın kadın derisi dışarıda")
    ap.add_argument("--iter", default="3000,1500,600")
    ap.add_argument("--cpu", action="store_true")
    ap.add_argument("--yapisma", type=float, default=2.0, help="mm; 0: yapışma kısıtı yok")
    ap.add_argument("--yapisma-w", type=float, default=1.0)
    o = ap.parse_args()
    import torch

    dev = "cpu" if o.cpu or not torch.cuda.is_available() else "cuda"
    os.makedirs(o.cikti, exist_ok=True)
    T0 = time.time()
    log = lambda *a: print(f"[{time.time() - T0:7.1f}s]", *a, flush=True)
    km = oku(os.path.join(o.girdi, "kemik-erkek.bin"))
    kf = oku(os.path.join(o.girdi, "kemik-kadin.bin"))
    S = benzerlik(os.path.join(o.girdi, "benzerlik.tsv"))
    erkek = oku(os.path.join(o.girdi, "erkek.bin"))
    kadin = {k: (p, i) for k, _, p, i in oku(os.path.join(o.girdi, "kadin.bin"))}
    log(f"çapa {len(km)}, erkek parça {len(erkek)}, kadın {sorted(kadin)}; aygıt {dev}")

    bs, bd, kac, krap = kemik_kisitlari(km, kf, S, o.kemik_sinir)
    log(f"kemik kısıtı {len(bs)} nokta, {kac} tanesi sınır dışı (S(p) kullanıldı); çapa başına ortanca uzaklık mm: "
        + ", ".join(f"{k} {v:.1f}" if isinstance(v, float) else f"{k} {v}" for k, v in list(krap.items())[:8]) + " ...")

    if o.yapisma > 0:
        # Yapışma kısıtı (22 Ara 2026): kemiğe `--yapisma` mm'den yakın kas köşesi, en yakın kemik kısıt noktasının yer değiştirmesini
        # alır (kas ucu kemikle birlikte taşınır; denetimde 4 mm'den kopuk %4,7 idi: pronator quadratus, pubococcygeus, interspinales).
        kas = np.concatenate([e[2] for e in erkek if e[1] == "muscular"])
        d, j = cKDTree(bs).query(kas, distance_upper_bound=o.yapisma / 1000)
        y = np.isfinite(d)
        ys, yd = kas[y], kas[y] + (bd[j[y]] - bs[j[y]])
        log(f"yapışma kısıtı: {int(y.sum())} kas köşesi (ağırlık {o.yapisma_w})")
    else:
        ys = yd = np.zeros((0, 3))
    bs = np.concatenate([bs, ys])
    bd = np.concatenate([bd, yd])
    bw = np.concatenate([np.ones(len(bs) - len(ys)), np.full(len(ys), o.yapisma_w)])

    deri = [e for e in erkek if e[0] == "FMA7163"]
    assert deri, "erkek derisi (FMA7163) yok"
    m_deri, m_idx = deri[0][2], deri[0][3]
    m_nrm = normaller(m_deri, m_idx)
    f_deri, f_idx = kadin["HRA:VH_F_skin"]
    f_nrm = normaller(f_deri, f_idx)
    meme = [kadin[k][0] for k in kadin if "mammary" in k]
    dislanan = np.zeros(len(f_deri), bool)
    if meme:
        d, _ = cKDTree(np.concatenate(meme)).query(f_deri)
        dislanan = d < o.meme_pay
    log(f"erkek derisi {len(m_deri)} köşe, kadın derisi {len(f_deri)} köşe, meme çevresinde dışarıda {int(dislanan.sum())}")

    tum = np.concatenate([e[2] for e in erkek])
    lo, hi = tum.min(0) - 0.05, tum.max(0) + 0.05
    hs = [float(x) / 1000 for x in o.izgara.split(",")]
    its = [int(x) for x in o.iter.split(",")]
    sin = [float(x) for x in o.deri_sinir.split(",")]
    alan = None
    olcu = {"kip": o.kip, "a": o.a, "b": o.b, "deri_w": o.deri_w, "seviyeler": []}
    for li, (h, it) in enumerate(zip(hs, its)):
        alan = Alan(lo, hi, h, dev) if alan is None else alan.incelt(h)
        log(f"ızgara {h * 1000:.0f} mm: {alan.n.tolist()} = {alan.n.prod() / 1e6:.1f} M hücre")
        turlar = o.deri_tur if (o.kip == "kemik+deri") else 1
        for tur in range(turlar):
            src, dst, w = bs, bd, bw
            dmed = None
            if o.kip == "kemik+deri" and (li > 0 or tur > 0):
                now = m_deri + alan.ornek(m_deri)
                s2, d2, dmed = deri_kisitlari(m_deri, now, normaller(now, m_idx), f_deri, f_nrm, sin[min(tur, len(sin) - 1)], dislanan)
                src, dst, w = np.concatenate([bs, s2]), np.concatenate([bd, d2]), np.concatenate([w, np.full(len(s2), o.deri_w)])
            k, rel, med, p95 = alan.coz(src, dst, w, o.a, o.b, it)
            sat = {"h_mm": h * 1000, "tur": tur, "cg": k, "goreli_artik": rel, "kisit_ort_mm": med, "kisit_p95_mm": p95,
                   "deri_once_mm": dmed, "kisit": len(src)}
            olcu["seviyeler"].append(sat)
            log(json.dumps(sat))
            if dev == "cuda":
                torch.cuda.empty_cache()

    # ölçüler
    bk = bs + alan.ornek(bs)
    olcu["kemik_artik_mm"] = {q: float(np.quantile(np.linalg.norm(bk - bd, axis=1) * 1000, p)) for q, p in (("ort", .5), ("p95", .95))}
    now = m_deri + alan.ornek(m_deri)
    d, _ = cKDTree(f_deri).query(now)
    olcu["deri_uzaklik_mm"] = {q: float(np.quantile(d * 1000, p)) for q, p in (("ort", .5), ("p90", .9), ("p99", .99))}
    mn, frac, q0, q1 = alan.katlanma()
    olcu["detJ"] = {"en_kucuk": mn, "katlanan_oran": frac, "q0.001": q0, "q0.999": q1}
    log("ölçü", json.dumps({k: olcu[k] for k in ("kemik_artik_mm", "deri_uzaklik_mm", "detJ")}))

    out, oran = [], []
    for key, sis, pos, idx in erkek:
        yeni = pos + alan.ornek(pos)
        if sis == "muscular":
            v0, v1 = hacim(pos, idx), hacim(yeni, idx)
            if abs(v0) > 1e-9:
                oran.append((key, v1 / v0))
        out.append(("MALE:" + key, sis, yeni, idx))
    r = np.array([x[1] for x in oran])
    olcu["kas_hacim_orani"] = {"ort": float(np.median(r)), "p05": float(np.quantile(r, .05)), "p95": float(np.quantile(r, .95)),
                               "en_kotu": sorted(oran, key=lambda x: -abs(math.log(max(x[1], 1e-6))))[:15]}
    yaz(os.path.join(o.cikti, "aktarilmis.bin"), out)
    with open(os.path.join(o.cikti, "olcu.json"), "w") as f:
        json.dump(olcu, f, indent=1, ensure_ascii=False)
    log("bitti", json.dumps(olcu["kas_hacim_orani"], ensure_ascii=False)[:400])


if __name__ == "__main__":
    main()
