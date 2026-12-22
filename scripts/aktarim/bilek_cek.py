"""Ayak bileğinde kemikten uzak düşen kirişleri kemiğe yaklaştırır (23 Ara 2026, kullanıcı: "ayak bileğindeki parçaya bak").
  python bilek_cek.py <duzeltilmis.bin> <female-parts.bin> <çıktı.bin> [--sinir 5]
Sorun: erkekten aktarılan flexor digitorum longus ve tibialis posterior kirişleri iç topuzun 7-14 mm dışından geçiyordu (gerçekte
topuzun arkasındaki olukta); erkekten gelen fibularis brevis/tertius solda yassı yaprak gibi dışa taşıyordu. Ayak bileği bandında
(fibula alt ucunun 3 cm altı - 8 cm üstü) bu kasların kemikten `--sinir` mm'den uzak köşeleri kemiğe doğru o sınıra çekilir; yer
değiştirme kas ağı üzerinde yumuşatılır, bant kenarında söner. Yalnız taşma düzeltmesi çıktısındaki kas konumları değişir.
"""
import argparse
import os
import sys

import numpy as np
from scipy.spatial import cKDTree

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from coz import oku, yaz  # noqa: E402

# (yan, FMA): flexor digitorum longus, tibialis posterior, fibularis brevis, fibularis tertius
KASLAR = {
    "Right": ["FMA65016", "FMA65018", "FMA22554", "FMA22550"],
    "Left": ["FMA65017", "FMA65019", "FMA22555", "FMA22551"],
}


def komsu(idx, n):
    t = idx.reshape(-1, 3)
    e = np.concatenate([t[:, [0, 1]], t[:, [1, 2]], t[:, [2, 0]]])
    e = np.concatenate([e, e[:, ::-1]])
    return e


def yumusat(d, e, n, tur):
    for _ in range(tur):
        s = np.zeros_like(d)
        c = np.zeros(n)
        np.add.at(s, e[:, 0], d[e[:, 1]])
        np.add.at(c, e[:, 0], 1)
        d = (d + s) / (1 + c)[:, None]
    return d


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("girdi")
    ap.add_argument("parcalar")
    ap.add_argument("cikti")
    ap.add_argument("--sinir", type=float, default=5.0)
    o = ap.parse_args()
    B = {k: p for k, s, p, i in oku(o.parcalar) if s == "skeletal"}
    P = list(oku(o.girdi))
    out = []
    for k, s, p, i in P:
        yan = next((y for y, L in KASLAR.items() if any(k == "MALE:" + f for f in L)), None)
        if yan is None:
            out.append((k, s, p, i))
            continue
        S = "LEFT" if yan == "Left" else "RIGHT"
        fib = B[f"VHF:{yan}_Bone_Fibula"]
        alt = fib[:, 1].min()
        kemik = np.concatenate([B[f"VHF:{yan}_Bone_Tibia"], fib] + [q for kk, q in B.items() if kk.startswith("BH:") and kk.endswith(S)])
        t = cKDTree(kemik)
        d, j = t.query(p)
        # bant ağırlığı: [alt-3cm, alt+8cm] içinde 1, 2 cm'lik geçişle 0
        y = p[:, 1]
        w = np.clip(np.minimum((y - (alt - 0.05)) / 0.02, ((alt + 0.10) - y) / 0.02), 0, 1)
        fazla = np.maximum(d - o.sinir / 1000, 0)
        yon = (kemik[j] - p) / np.maximum(d, 1e-9)[:, None]
        disp = yon * (fazla * w)[:, None]
        e = komsu(i, len(p))
        disp = yumusat(disp, e, len(p), 8)
        q = p + disp
        d2, _ = t.query(q)
        m = w > 0.5
        print(f"{k}: bantta en uzak {d[m].max() * 1000:.1f} -> {d2[m].max() * 1000:.1f} mm, en çok kayma {np.linalg.norm(disp, axis=1).max() * 1000:.1f} mm")
        out.append((k, s, q, i))
    yaz(o.cikti, out)


if __name__ == "__main__":
    main()
