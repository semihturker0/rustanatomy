"""Taşma düzeltmesi (22 Ara 2026): kas deriden dışarı, kas kemiğin içine, kemik deriden dışarı taşmasın. Bir beden için.
  python tasma.py <beden.bin> <çıktı_klasörü> --deri <anahtar> [--ad erkek|kadin]
Girdi (cache.rs biçimi): sistemi muscular / skeletal olan parçalar ve deri (anahtar --deri).
Yöntem:
  1. 1,5 mm ızgarada deri ve kemikler (kemik kemik doldurularak) işaretli uzaklık alanı (mm): deri + içeride, kemik + dışarıda.
  2. Deri: kemik köşesi deriden `--kemik-pay` içeride değilse derinin en yakın yeri o kadar dışarı itilir; pürüzsüz alanla (coz.Alan),
     uzak deri yerinde kalır (zayıf sıfır kısıtı).
  3. Kaslar: deriden `--deri-pay` içeride, kemiğin dışında olsun; ihlal eden köşeye gereken düzeltme, öteki kas köşeleri yerinde
     (zayıf) -> TEK pürüzsüz alan bütün kaslara uygulanır (komşu kaslar birlikte kayar, yarık açılmaz). Birkaç tur; kalan küçük ihlal
     köşe başına izdüşümle kapatılır.
  4. Ölçü önce/sonra: ihlal eden köşe payı, derinlik; parça başına en kötüler.
Çıktı: <çıktı>/duzeltilmis.bin (değişen kaslar + deri; anahtarlar girdideki gibi), olcu.json.
"""
import argparse
import json
import os
import sys
import time

import numpy as np
from scipy import ndimage

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from coz import Alan, oku, yaz  # noqa: E402

T0 = time.time()


def log(*a):
    print(f"[{time.time() - T0:7.1f}s]", *a, flush=True)


def yuzey_noktalari(pos, idx, aralik):
    """Üçgenleri `aralik`tan sık örnekler (barisentrik ızgara)."""
    t = idx.reshape(-1, 3)
    A, B, C = pos[t[:, 0]], pos[t[:, 1]], pos[t[:, 2]]
    L = np.maximum.reduce([np.linalg.norm(A - B, axis=1), np.linalg.norm(B - C, axis=1), np.linalg.norm(C - A, axis=1)])
    n = np.clip(np.ceil(L / aralik).astype(int), 1, 64)
    out = [pos]
    for k in np.unique(n):
        sec = np.nonzero(n == k)[0]
        ij = np.array([(i, j) for i in range(k + 1) for j in range(k + 1 - i)], float) / k
        a, b = ij[:, 0], ij[:, 1]
        c = 1 - a - b
        for s in range(0, len(sec), max(1, 4_000_000 // len(ij))):
            q = sec[s:s + max(1, 4_000_000 // len(ij))]
            P = A[q, None] * a[None, :, None] + B[q, None] * b[None, :, None] + C[q, None] * c[None, :, None]
            out.append(P.reshape(-1, 3))
    return np.concatenate(out)


def bilesenler(pos, idx):
    """Ağı bağlı bileşenlerine ayırır (çakışan köşeler birleştirilerek)."""
    from scipy.sparse import coo_matrix
    from scipy.sparse.csgraph import connected_components

    _, inv = np.unique(np.round(pos * 1e5).astype(np.int64), axis=0, return_inverse=True)
    inv = inv.ravel()
    t = inv[idx.reshape(-1, 3)]
    n = inv.max() + 1
    e = np.concatenate([t[:, [0, 1]], t[:, [1, 2]]])
    k, lab = connected_components(coo_matrix((np.ones(len(e)), (e[:, 0], e[:, 1])), shape=(n, n)), directed=False)
    if k == 1:
        return [(pos, idx)]
    fl = lab[t[:, 0]]
    out = []
    for j in range(k):
        tt = idx.reshape(-1, 3)[fl == j]
        if len(tt):
            out.append((pos, tt.ravel()))
    return out


def deri_doldur(g):
    """Deri içi: küçük açıklıkları (burun, kulak yolu, ağdaki delik) kapatma (closing) ile mühürle, sonra 3B doldur; kapatma artırılarak
    denenir. Kesit kesit oylama baş içini dışarı sayıyordu (22 Ara denemesi: sfenoid "deri dışında")."""
    for k in (0, 1, 2, 3, 4, 6):
        if k:
            pad = np.pad(g, k + 1)
            c = ndimage.binary_closing(pad, iterations=k)[k + 1:-(k + 1), k + 1:-(k + 1), k + 1:-(k + 1)] | g
        else:
            c = g
        dol = ndimage.binary_fill_holes(c)
        if dol.sum() > c.sum() * 1.5:
            log(f"  deri doldurma: kapatma {k}")
            return dol
    log("  deri doldurma: 3B başarısız, kesit oylaması")
    return doldur(g)


def doldur(g):
    """İç doldurma: üç eksende kesit kesit (2B) doldurma, en az ikisinde içeride olan hücre içeride. Ağdaki küçük bir delik
    3B doldurmayı bütünüyle bozar (dış boşluk sızar); kesit kesitte yalnız deliğin geçtiği kesitler bozulur, oyla düzelir."""
    oy = np.zeros(g.shape, np.uint8)
    for ax in range(3):
        st = np.zeros((3, 3, 3), bool)
        st[1, 1, 1] = True
        for e in range(3):
            if e != ax:
                i = [1, 1, 1]
                for k in (0, 2):
                    i[e] = k
                    st[tuple(i)] = True
                i[e] = 1
        oy += ndimage.binary_fill_holes(g, structure=st)
    return (oy >= 2) | g


class Izgara:
    def __init__(self, lo, hi, h):
        self.lo, self.h = lo, h
        self.n = np.ceil((hi - lo) / h).astype(int) + 1

    def hucre(self, p):
        return np.floor((p - self.lo) / self.h).astype(np.int64)

    def dolu(self, parcalar, kip):
        """Parça parça: yüzeyi işaretle, yerel kutuda içini doldur, birleşime ekle. Döner: bool ızgara, kapanmayan sayısı.
        kip 'kesit': `doldur` (deri: küçük deliğe dayanıklı). kip '3b': bağlı bileşen başına gerçek 3B doldurma (kemik: oluk ve
        çıkıntı arası dolmasın); sızan (kapalı olmayan) bileşen yalnız kabuk olarak kalır."""
        g = np.zeros(self.n, bool)
        kapanmayan = 0
        for pos, idx in parcalar:
            for ppos, pidx in (bilesenler(pos, idx) if kip == "3b" else [(pos, idx)]):
                c = self.hucre(yuzey_noktalari(ppos, pidx, self.h * 0.5))
                c = c[(c >= 0).all(1) & (c < self.n).all(1)]
                if len(c) == 0:
                    continue
                a = np.maximum(c.min(0) - 1, 0)
                b = np.minimum(c.max(0) + 2, self.n)
                yerel = np.zeros(b - a, bool)
                yerel[tuple((c - a).T)] = True
                if kip == "3b":
                    dol = ndimage.binary_fill_holes(yerel)
                    # sızma denetimi: kapalı yüzeyin içi en az kabuk kadar olmalı (çok ince parçada kabuk zaten içi sayılır)
                    if dol.sum() == yerel.sum() and yerel.sum() > 400:
                        kapanmayan += 1
                else:
                    dol = deri_doldur(yerel)
                sl = tuple(slice(a[i], b[i]) for i in range(3))
                g[sl] |= dol
        return g, kapanmayan

    def sdf(self, ic):
        """+ içeride (mm)."""
        d_in = ndimage.distance_transform_edt(ic).astype(np.float32)
        d_out = ndimage.distance_transform_edt(~ic).astype(np.float32)
        return (d_in - d_out - np.where(ic, 0.5, -0.5).astype(np.float32)) * (self.h * 1000)

    def ornek(self, f, p):
        q = ((p - self.lo) / self.h).T
        return ndimage.map_coordinates(f, q, order=1, mode="nearest")

    def egim(self, f, p):
        e = self.h * 0.5
        g = np.stack([self.ornek(f, p + e * np.eye(3)[i]) - self.ornek(f, p - e * np.eye(3)[i]) for i in range(3)], 1)
        return g / np.maximum(np.linalg.norm(g, axis=1, keepdims=True), 1e-9)


def olc(ad, kaslar, kemikler, deri_sdf, kemik_sdf, iz, deri_pay):
    rap = {}
    tum_s, tum_b = [], []
    kotu = []
    for k, pos, _ in kaslar:
        s = iz.ornek(deri_sdf, pos)
        b = iz.ornek(kemik_sdf, pos)
        tum_s.append(s)
        tum_b.append(b)
        disari = (s < 0).mean()
        icine = (b < -1.0).mean()
        if disari > 0.01 or icine > 0.02:
            kotu.append((k, round(float(disari) * 100, 1), round(float(icine) * 100, 1), round(float(-s.min()), 1), round(float(-b.min()), 1)))
    s = np.concatenate(tum_s)
    b = np.concatenate(tum_b)
    kb = np.concatenate([p for _, p, _ in kemikler])
    ks = iz.ornek(deri_sdf, kb)
    rap["kas_deri_disi_yuzde"] = float((s < 0).mean() * 100)
    rap["kas_deri_disi_1mm_yuzde"] = float((s < -1).mean() * 100)
    rap["kas_deri_payi_altinda_yuzde"] = float((s < deri_pay).mean() * 100)
    rap["kas_deri_en_derin_mm"] = float(-s.min())
    rap["kas_kemik_ici_1mm_yuzde"] = float((b < -1).mean() * 100)
    rap["kas_kemik_ici_en_derin_mm"] = float(-b.min())
    rap["kemik_deri_disi_yuzde"] = float((ks < 0).mean() * 100)
    rap["kemik_deri_disi_en_derin_mm"] = float(-ks.min())
    kotu.sort(key=lambda x: -(x[1] + x[2]))
    rap["kotu_parcalar(ad, deri_disi%, kemik_ici%, en_derin_deri_mm, en_derin_kemik_mm)"] = kotu[:40]
    rap["kotu_parca_sayisi"] = len(kotu)
    log(ad, json.dumps({k: v for k, v in rap.items() if not k.startswith("kotu_p")}, ensure_ascii=False), "kötü parça", len(kotu))
    return rap


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("girdi")
    ap.add_argument("cikti")
    ap.add_argument("--deri", required=True)
    ap.add_argument("--h", type=float, default=1.5, help="mm")
    ap.add_argument("--deri-pay", type=float, default=1.0, help="mm: kas deriden en az bu kadar içeride")
    ap.add_argument("--kemik-pay", type=float, default=1.5, help="mm: kemik deriden en az bu kadar içeride")
    ap.add_argument("--kas-kemik-pay", type=float, default=0.0, help="mm: kas kemik yüzeyinden en az bu kadar dışarıda")
    ap.add_argument("--tur", type=int, default=4)
    ap.add_argument("--tumsek", type=float, default=12.0, help="mm: deri tümseği yarıçapı")
    ap.add_argument("--w0", type=float, default=0.3, help="ihlal etmeyen köşenin yerinde kalma ağırlığı")
    ap.add_argument("--a", type=float, default=1.0)
    ap.add_argument("--b", type=float, default=0.05)
    ap.add_argument("--sadece-olc", action="store_true")
    ap.add_argument("--genislet", default="", help="anahtar listesi dosyası: bu kaslar için kas değil deri yer değiştirir")
    ap.add_argument("--sadece-deri", action="store_true", help="deneme: deri adımından sonra dur")
    ap.add_argument("--kemik-duzelt", type=int, default=1, help="0: kasın kemiğe giren kısmına dokunma (yalnız deri)")
    o = ap.parse_args()
    try:
        import torch

        dev = "cuda" if torch.cuda.is_available() else "cpu"
    except ImportError:
        torch, dev = None, "yok"
    os.makedirs(o.cikti, exist_ok=True)
    P = oku(o.girdi)
    kaslar = [(k, p, i) for k, s, p, i in P if s == "muscular"]
    kemikler = [(k, p, i) for k, s, p, i in P if s == "skeletal"]
    deri = [(k, p, i) for k, s, p, i in P if k == o.deri]
    assert deri, f"deri yok: {o.deri}"
    _, dpos, didx = deri[0]
    log(f"{len(kaslar)} kas, {len(kemikler)} kemik, deri {len(dpos)} köşe; aygıt {dev}")
    tum = np.concatenate([p for _, p, _ in kaslar + kemikler] + [dpos])
    lo, hi = tum.min(0) - 0.02, tum.max(0) + 0.02
    iz = Izgara(lo, hi, o.h / 1000)
    log(f"ızgara {iz.n.tolist()} = {iz.n.prod() / 1e6:.0f} M")
    kemik_ic, kapanmayan = iz.dolu([(p, i) for _, p, i in kemikler], "3b")
    kemik_sdf = -iz.sdf(kemik_ic)  # + dışarıda
    del kemik_ic
    log(f"kemik alanı; kapanmayan kemik {kapanmayan}")
    deri_ic, _ = iz.dolu([(dpos, didx)], "kesit")
    deri_sdf = iz.sdf(deri_ic)
    del deri_ic
    log("deri alanı")
    olcu = {"once": olc("önce", kaslar, kemikler, deri_sdf, kemik_sdf, iz, o.deri_pay), "kapanmayan_kemik": kapanmayan}
    if o.sadece_olc:
        with open(os.path.join(o.cikti, "olcu.json"), "w") as f:
            json.dump(olcu, f, indent=1, ensure_ascii=False)
        return

    # 2. deri: kemiği (ve `--genislet` kaslarını) içine alsın. 23 Ara 2026: bacak/ayak kasları (VHF gerçek veri + ayak kasları, kirişler)
    # deriye sıkıştırılınca %30-40 inceliyordu; bunlar için deri genişler.
    kb = np.concatenate([p for _, p, _ in kemikler])
    if o.genislet:
        gk = {l.strip() for l in open(o.genislet) if l.strip()}
        ek = [p for k, p, _ in kaslar if k in gk]
        log(f"deri genişletme: {len(ek)} kas ({sum(len(p) for p in ek)} köşe) kemik gibi")
        if ek:
            kb = np.concatenate([kb] + ek)
    s = iz.ornek(deri_sdf, kb)
    v = s < o.kemik_pay
    if v.any():
        x = kb[v]
        g = iz.egim(deri_sdf, x)  # içe
        y = x - (s[v] / 1000)[:, None] * g  # derinin en yakın yeri
        d = ((s[v] - o.kemik_pay) / 1000)[:, None] * g  # dışa
        src = np.concatenate([y, dpos])
        dst = np.concatenate([y + d, dpos])
        # derinin kendi köşeleri: ihlal yakınında olanlar serbest (kısıt yok), uzakta olanlar yerinde
        from scipy.spatial import cKDTree

        yakin = cKDTree(y).query(dpos, distance_upper_bound=0.03)[0] < 0.03
        w = np.concatenate([np.ones(len(y)), np.where(yakin, 0.0, o.w0)])
        keep = w > 0
        alan = None
        if torch is not None:
            for h in (0.006, 0.003):
                alan = Alan(lo, hi, h, dev) if alan is None else alan.incelt(h)
                r = alan.coz(src[keep], dst[keep], w[keep], o.a, o.b, 1500)
                log(f"deri alanı {h * 1000:.0f} mm", r)
        dpos2 = dpos + alan.ornek(dpos) if alan is not None else dpos.copy()
        # Kalan ihlal (dar, sivri taşma: pürüzsüz alan oluşturamaz): ihlal eden kemik köşesinin çevresindeki deri, gereken kadar
        # dışa, uzaklıkla sönen (r = --tumsek mm) yumuşak bir tümsekle itilir. Birkaç tur.
        from scipy.spatial import cKDTree as _KD

        for _ in range(4):
            dic, _k = iz.dolu([(dpos2, didx)], "kesit")
            dsdf = iz.sdf(dic)
            del dic
            s2 = iz.ornek(dsdf, kb)
            v2 = s2 < o.kemik_pay
            if not v2.any():
                break
            x = kb[v2]
            g = iz.egim(dsdf, x)
            y = x - (s2[v2] / 1000)[:, None] * g
            need = (o.kemik_pay - s2[v2]) / 1000  # m, dışa
            r = o.tumsek / 1000
            t = _KD(dpos2)
            push = np.zeros_like(dpos2)
            wsum = np.zeros(len(dpos2))
            for j, nb in enumerate(t.query_ball_point(y, r)):
                if not nb:
                    continue
                nb = np.asarray(nb)
                dd = np.linalg.norm(dpos2[nb] - y[j], axis=1)
                f = np.clip(1 - dd / r, 0, 1) ** 2 * (3 - 2 * np.clip(1 - dd / r, 0, 1))  # smoothstep
                cand = -g[j] * need[j] * f[:, None]
                # aynı köşeye birden çok ihlal: en büyük itmeyi al
                big = np.linalg.norm(cand, axis=1) > np.linalg.norm(push[nb], axis=1)
                push[nb[big]] = cand[big]
            dpos2 = dpos2 + push * 1.1
            log(f"  deri tümseği: {int(v2.sum())} ihlal, en derin {-s2.min():.1f} mm")
            del dsdf
        log(f"deri: {int(v.sum())} kemik köşesi ihlal; deri köşesi en çok {np.linalg.norm(dpos2 - dpos, axis=1).max() * 1000:.1f} mm kaydı")
        dpos = dpos2
        deri_ic, _ = iz.dolu([(dpos, didx)], "kesit")
        deri_sdf = iz.sdf(deri_ic)
        del deri_ic, alan
        if dev == "cuda":
            torch.cuda.empty_cache()
    if o.sadece_deri:
        log("sadece deri: bitti")
        return

    # 3. kaslar
    K = [p.copy() for _, p, _ in kaslar]
    bol = np.cumsum([0] + [len(p) for p in K])
    X0 = np.concatenate(K)
    X = X0.copy()
    for tur in range(o.tur):
        s = iz.ornek(deri_sdf, X)
        b = iz.ornek(kemik_sdf, X)
        d = np.zeros_like(X)
        vs = s < o.deri_pay
        vb = (b < o.kas_kemik_pay - 0.5) & bool(o.kemik_duzelt)  # kemik_sdf + dışarıda; 0,5 mm ızgara hoşgörüsü
        if vs.any():
            d[vs] += ((o.deri_pay - s[vs]) / 1000)[:, None] * iz.egim(deri_sdf, X[vs])
        if vb.any():
            d[vb] += ((o.kas_kemik_pay - b[vb]) / 1000)[:, None] * iz.egim(kemik_sdf, X[vb])
        v = vs | vb
        log(f"kas turu {tur}: deri ihlali {int(vs.sum())}, kemik ihlali {int(vb.sum())}")
        if not v.any():
            break
        w = np.where(v, 1.0, o.w0)
        alan = None
        for h in (0.006, 0.003):
            alan = Alan(lo, hi, h, dev) if alan is None else alan.incelt(h)
            r = alan.coz(X, X + d, w, o.a, o.b, 1500)
        log(f"  alan {r}")
        X = X + alan.ornek(X)
        del alan
        if dev == "cuda":
            torch.cuda.empty_cache()
    # kalan ihlal: köşe başına izdüşüm (küçük)
    s = iz.ornek(deri_sdf, X)
    vs = s < o.deri_pay
    if vs.any():
        X[vs] += ((o.deri_pay - s[vs]) / 1000)[:, None] * iz.egim(deri_sdf, X[vs])
    b = iz.ornek(kemik_sdf, X)
    vb = (b < o.kas_kemik_pay - 0.5) & bool(o.kemik_duzelt)
    if vb.any():
        X[vb] += ((o.kas_kemik_pay - b[vb]) / 1000)[:, None] * iz.egim(kemik_sdf, X[vb])
    log(f"son izdüşüm: deri {int(vs.sum())}, kemik {int(vb.sum())} köşe; kas köşesi kayması ortanca "
        f"{np.median(np.linalg.norm(X - X0, axis=1)) * 1000:.2f} mm, %99 {np.quantile(np.linalg.norm(X - X0, axis=1), .99) * 1000:.1f} mm, "
        f"en çok {np.linalg.norm(X - X0, axis=1).max() * 1000:.1f} mm")
    yeni = [(k, X[bol[j]:bol[j + 1]], i) for j, (k, _, i) in enumerate(kaslar)]
    olcu["sonra"] = olc("sonra", yeni, kemikler, deri_sdf, kemik_sdf, iz, o.deri_pay)
    kay = np.linalg.norm(X - X0, axis=1) * 1000
    olcu["kas_kayma_mm"] = {"ort": float(np.median(kay)), "p99": float(np.quantile(kay, .99)), "en_cok": float(kay.max())}
    out = []
    for j, (k, p, i) in enumerate(yeni):
        sis = "muscular"
        out.append((k, sis, p, i))
    out.append((o.deri, "integumentary", dpos, didx))
    yaz(os.path.join(o.cikti, "duzeltilmis.bin"), out)
    with open(os.path.join(o.cikti, "olcu.json"), "w") as f:
        json.dump(olcu, f, indent=1, ensure_ascii=False)
    log("bitti")


if __name__ == "__main__":
    main()
