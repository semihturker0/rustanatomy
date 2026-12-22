"""Kadın iskeletinde eklem çakışmalarını açar (22 Ara 2026): üstteki kemik sabit, çocuk kemik ve ona bağlı zincir en kısa yönde ötelenir.
  python eklem_ac.py <female-parts.bin> <çıktı.tsv> [--pay 0.5]
Çıktı: hattın `RUSTANATOMY_KEMIK_DUZELT` dosyası (anahtar dx dy dz, metre). Yalnız öteleme (dönme yok): çakışmalar 2-5 mm.
Dokunulmayan: atlas-kafatası (kafatası beyin/göz organlarını taşır; atlas aşağı inerse C1-C2 çakışır) -> raporda.
"""
import argparse
import os
import sys

import numpy as np
from scipy import ndimage

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from coz import oku  # noqa: E402
from tasma import yuzey_noktalari  # noqa: E402

EL = ["CAPITATE", "HAMATE", "LUNATE", "PISIFORM", "SCAPHOID", "TRAPEZIUM", "TRAPEZOID", "TRIQUETRUM"] + \
     [f"METACARPAL_{i}" for i in range(1, 6)] + [f"PHALANGE_HAND_{i}" for i in range(1, 6)]


class Ic:
    """Kapalı kemiğin içi: derinlik alanı (mm, içeride +) ve dışa yön."""

    def __init__(self, pos, idx, h=0.0005):
        self.h = h
        self.lo = pos.min(0) - 0.01
        n = np.ceil((pos.max(0) + 0.01 - self.lo) / h).astype(int) + 1
        c = np.floor((yuzey_noktalari(pos, idx, h * 0.5) - self.lo) / h).astype(int)
        g = np.zeros(n, bool)
        g[tuple(c.T)] = True
        g = ndimage.binary_fill_holes(g)
        self.d = (ndimage.distance_transform_edt(g) * h * 1000).astype(np.float32)
        self.n = n

    def ornek(self, p):
        q = ((p - self.lo) / self.h).T
        return ndimage.map_coordinates(self.d, q, order=1, mode="constant", cval=0.0)

    def disa(self, p):
        e = self.h
        g = np.stack([self.ornek(p - e * np.eye(3)[i]) - self.ornek(p + e * np.eye(3)[i]) for i in range(3)], 1)
        return g / np.maximum(np.linalg.norm(g, axis=1, keepdims=True), 1e-9)


def ac(ic, cocuk, pay):
    """cocuk köşeleri ic'nin dışına çıkana dek öteleme (m)."""
    t = np.zeros(3)
    once = ic.ornek(cocuk)
    for _ in range(60):
        d = ic.ornek(cocuk + t)
        v = d > ic.h * 1000 * 0.75  # kabuk hücresi hoşgörüsü
        if not v.any():
            break
        n = ic.disa(cocuk[v] + t)
        adim = (n * ((d[v] + pay) / 1000)[:, None]).mean(0)
        t += adim * 0.5
    sonra = ic.ornek(cocuk + t)
    return t, float(once.max()), int((once > ic.h * 750).sum()), float(sonra.max()), int((sonra > ic.h * 750).sum())


def ac_eksen(ic, cocuk, ebeveyn_merkez, pay):
    """Çocuk kemiği kendi uzun ekseni boyunca (ebeveynden uzağa) öteler: dirsekte en kısa yön ulnayı geriye, kasların dışına
    itiyordu (23 Ara 2026, kullanıcı: ulna arkada şerit). Çakışma kalkana dek en küçük öteleme (ikiye bölme)."""
    c = cocuk.mean(0)
    _, _, vt = np.linalg.svd(cocuk - c, full_matrices=False)
    d = vt[0] if np.dot(vt[0], c - ebeveyn_merkez) > 0 else -vt[0]
    sinir = ic.h * 750
    once = ic.ornek(cocuk)
    n0 = int((once > sinir).sum())
    if n0 == 0:
        return np.zeros(3), float(once.max()), 0, float(once.max()), 0
    lo, hi = 0.0, 0.02
    if (ic.ornek(cocuk + hi * d) > sinir).sum() > 0:
        hi = 0.03
    for _ in range(25):
        m = (lo + hi) / 2
        if (ic.ornek(cocuk + m * d) > sinir).sum() > 0:
            lo = m
        else:
            hi = m
    t = d * (hi + pay / 1000)
    sonra = ic.ornek(cocuk + t)
    return t, float(once.max()), n0, float(sonra.max()), int((sonra > sinir).sum())


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("girdi")
    ap.add_argument("cikti")
    ap.add_argument("--pay", type=float, default=0.5, help="mm: eklem aralığı payı")
    ap.add_argument("--dirsek", type=int, default=0, help="1: dirsek ve radius-ulna da (önerilmez, bkz. adimlar)")
    o = ap.parse_args()
    K = {k: (p.copy(), i) for k, s, p, i in oku(o.girdi) if s == "skeletal" and k.startswith("BH:")}
    oteleme = {k: np.zeros(3) for k in K}

    def tasi(keys, t):
        for k in keys:
            if k in K:
                K[k][0][:] += t
                oteleme[k] += t

    adimlar = [("BH:SKULL_CRANIAL_MAXILLA", "BH:SKULL_MANDIBLE", ["BH:SKULL_MANDIBLE"])]
    for S in ("LEFT", "RIGHT"):
        el = [f"BH:{b}_{S}" for b in EL]
        adimlar.append((f"BH:SCAPULA_{S}", f"BH:HUMERUS_{S}", [f"BH:HUMERUS_{S}", f"BH:ULNA_{S}", f"BH:RADIUS_{S}"] + el))
        # Dirsek ve radius-ulna (23 Ara 2026): çakışma eklem içinde, kaslar örtüyor, görünmez. En kısa yönde öteleme ulnayı geriye
        # itip ön kolun arkasında kemik şeridi açtı (kullanıcı); eksen boyunca öteleme 21-23 mm uzatıyordu (olecranon kanca). Yapılmaz.
        if o.dirsek:
            adimlar += [
                (f"BH:HUMERUS_{S}", f"BH:ULNA_{S}", [f"BH:ULNA_{S}", f"BH:RADIUS_{S}"] + el),
                (f"BH:HUMERUS_{S}", f"BH:RADIUS_{S}", [f"BH:RADIUS_{S}"] + el),
                (f"BH:ULNA_{S}", f"BH:RADIUS_{S}", [f"BH:RADIUS_{S}"]),
            ]
    for ebeveyn, cocuk, zincir in adimlar:
        if ebeveyn not in K or cocuk not in K:
            print("yok:", ebeveyn, cocuk)
            continue
        ic = Ic(*K[ebeveyn])
        if "HUMERUS" in ebeveyn and ("ULNA" in cocuk or "RADIUS" in cocuk):
            t, d0, n0, d1, n1 = ac_eksen(ic, K[cocuk][0], K[ebeveyn][0].mean(0), o.pay)
        else:
            t, d0, n0, d1, n1 = ac(ic, K[cocuk][0], o.pay)
        print(f"{cocuk} <- {ebeveyn}: önce en derin {d0:.1f} mm ({n0} köşe), öteleme {np.linalg.norm(t) * 1000:.1f} mm "
              f"{np.round(t * 1000, 1).tolist()}, sonra en derin {d1:.1f} mm ({n1} köşe)")
        if n0 and n1 < 0.5 * n0:
            tasi(zincir, t)
        elif n0:
            print("   iyileşmedi, ötelenmedi (çene: büyük olasılıkla dişler kapalı ağızda iç içe; eklem değil)")
    # yan etki denetimi: ötelenen kemiklerin komşularıyla yeni çakışma
    oteli = [k for k, t in oteleme.items() if np.linalg.norm(t) > 0]
    for a in oteli:
        for b in K:
            if b == a or b in oteli and b < a:
                continue
            pa, pb = K[a][0], K[b][0]
            if (pa.min(0) > pb.max(0) + 0.002).any() or (pb.min(0) > pa.max(0) + 0.002).any():
                continue
            ic = Ic(*K[b])
            d = ic.ornek(pa)
            n = int((d > ic.h * 750).sum())
            if n > 10:
                print(f"  denetim: {a} -> {b} içinde {n} köşe, en derin {d.max():.1f} mm")
    with open(o.cikti, "w") as f:
        f.write("# eklem_ac.py: anahtar\tdx\tdy\tdz (m)\n")
        for k in sorted(oteli):
            t = oteleme[k]
            f.write(f"{k}\t{t[0]:.6f}\t{t[1]:.6f}\t{t[2]:.6f}\n")
    print(f"{len(oteli)} kemik ötelendi -> {o.cikti}")


if __name__ == "__main__":
    main()
