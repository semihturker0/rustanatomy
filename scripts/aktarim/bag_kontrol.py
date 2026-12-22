"""Kas yapışma yerleri ve eklemler denetimi (22 Ara 2026). Erkek (BodyParts3D) başvuru, kadın (aktarım sonrası son hâl) sınanan.
  python bag_kontrol.py <disa> <kadin-son.bin> <bp3d isa_parts_list_e.txt> <çıktı.json>
<disa>: aktarim.rs çıktısı (kemik-erkek.bin, kemik-kadin.bin: çapa adıyla eşleşen kemikler; erkek.bin).
1. Yapışma: erkek kasının kemiğe `--temas` mm'den yakın köşeleri yapışma köşesidir; en yakın çapası kaydedilir. Kadında aynı köşe
   (aktarılan kas `MALE:<FMA>`, köşe sırası aynı) aynı çapanın kadın kemiğine ne kadar uzak? Kopan = `--kopuk` mm'den uzak;
   yanlış kemik = kadında en yakın çapa başka.
2. Eklem: erkekte birbirine `--eklem` mm'den yakın çapa çiftleri. Kadında aynı çiftin en kısa aralığı ve iç içe geçme (A'nın köşelerinin
   B'nin içinde kalan payı; B'nin içi ızgarada 3B doldurmayla).
Yalnız aktarılan kaslar (MALE:) denetlenir; bacak/kalça VHF kasları erkekle köşe eşleşmesi olmadığından dışarıda.
"""
import argparse
import json
import os
import sys

import numpy as np
from scipy import ndimage
from scipy.spatial import cKDTree

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from coz import oku  # noqa: E402
from tasma import yuzey_noktalari  # noqa: E402


def ic_mi(pos, idx, q, h=0.0015):
    """q noktaları (pos, idx) kapalı yüzeyinin içinde mi (3B doldurma, yerel ızgara)."""
    lo = pos.min(0) - 2 * h
    n = np.ceil((pos.max(0) + 2 * h - lo) / h).astype(int) + 1
    c = np.floor((yuzey_noktalari(pos, idx, h * 0.5) - lo) / h).astype(int)
    g = np.zeros(n, bool)
    g[tuple(c.T)] = True
    g = ndimage.binary_fill_holes(g)
    # yüzey hücresi içeri sayılmasın: bir hücre aşındır (kabuk ~ h)
    g = ndimage.binary_erosion(g)
    k = np.floor((q - lo) / h).astype(int)
    ok = (k >= 0).all(1) & (k < n).all(1)
    out = np.zeros(len(q), bool)
    out[ok] = g[tuple(k[ok].T)]
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("disa")
    ap.add_argument("kadin")
    ap.add_argument("liste")
    ap.add_argument("cikti")
    ap.add_argument("--temas", type=float, default=2.0)
    ap.add_argument("--kopuk", type=float, default=4.0)
    ap.add_argument("--eklem", type=float, default=3.0)
    o = ap.parse_args()
    ad = {}
    for l in open(o.liste, encoding="utf-8"):
        a = l.rstrip("\n").split("\t")
        ad.setdefault(a[0], a[-1])
    # Toplu çapalar (gövde: omurga+sakrum, el: bütün el kemikleri) tek tek çapalarla çakışır: dışarıda.
    grup = {"gövde", "left hand", "right hand"}
    km = {k: (p, i) for k, _, p, i in oku(os.path.join(o.disa, "kemik-erkek.bin")) if k not in grup and len(p)}
    kf = {k: (p, i) for k, _, p, i in oku(os.path.join(o.disa, "kemik-kadin.bin")) if k not in grup and len(p)}
    capalar = sorted(set(km) & set(kf))
    erkek = {k: (p, i) for k, s, p, i in oku(os.path.join(o.disa, "erkek.bin")) if s == "muscular"}
    kadin = {k: (p, i) for k, s, p, i in oku(o.kadin)}

    def agac(D):
        P = np.concatenate([D[c][0] for c in capalar])
        L = np.concatenate([np.full(len(D[c][0]), j) for j, c in enumerate(capalar)])
        return cKDTree(P), L

    tm, lm = agac(km)
    tf, lf = agac(kf)
    tek = {c: cKDTree(kf[c][0]) for c in capalar}

    # 1. yapışma
    kas_rap = []
    tum_d, tum_yanlis, tum_n = [], 0, 0
    for fma, (pm, _) in erkek.items():
        key = "MALE:" + fma
        if key not in kadin:
            continue
        pf = kadin[key][0]
        if len(pf) != len(pm):
            kas_rap.append({"kas": ad.get(fma, fma), "fma": fma, "hata": "köşe sayısı farklı"})
            continue
        d, j = tm.query(pm, distance_upper_bound=o.temas / 1000)
        yap = np.isfinite(d)
        if not yap.any():
            continue
        capa = lm[j[yap]]
        q = pf[yap]
        df = np.empty(len(q))
        for c in np.unique(capa):
            s = capa == c
            df[s] = tek[capalar[c]].query(q[s])[0]
        _, jf = tf.query(q)
        yanlis = lf[jf] != capa
        kopuk = df * 1000 > o.kopuk
        tum_d.append(df)
        tum_yanlis += int(yanlis.sum())
        tum_n += len(q)
        capa_adlari = sorted({capalar[c] for c in np.unique(capa)})
        kas_rap.append({
            "kas": ad.get(fma, fma), "fma": fma, "yapisma_kose": int(yap.sum()), "kemikler": capa_adlari,
            "ort_mm": round(float(np.median(df) * 1000), 2), "p95_mm": round(float(np.quantile(df, .95) * 1000), 2),
            "kopuk_yuzde": round(float(kopuk.mean() * 100), 1), "yanlis_kemik_yuzde": round(float(yanlis.mean() * 100), 1),
        })
    D = np.concatenate(tum_d) * 1000
    ozet = {
        "denetlenen_kas": len([k for k in kas_rap if "hata" not in k]),
        "yapisma_kose": tum_n,
        "uzaklik_mm": {"ort": float(np.median(D)), "p90": float(np.quantile(D, .9)), "p99": float(np.quantile(D, .99))},
        "kopuk_yuzde": float((D > o.kopuk).mean() * 100),
        "yanlis_kemik_yuzde": tum_yanlis / max(tum_n, 1) * 100,
    }
    kotu = sorted([k for k in kas_rap if "hata" not in k], key=lambda k: -(k["kopuk_yuzde"] + k["yanlis_kemik_yuzde"]))
    print("yapışma:", json.dumps(ozet, ensure_ascii=False))
    for k in kotu[:20]:
        print("  ", k)

    # 2. eklem
    eklem = []
    for a_i, a in enumerate(capalar):
        ta = cKDTree(km[a][0])
        for b in capalar[a_i + 1:]:
            d, _ = ta.query(km[b][0], distance_upper_bound=o.eklem / 1000)
            if not np.isfinite(d).any():
                continue
            m_ara = float(np.nanmin(np.where(np.isfinite(d), d, np.nan)) * 1000)
            dfb, _ = tek[a].query(kf[b][0])
            f_ara = float(dfb.min() * 1000)
            # iç içe: B'nin A'ya 1 cm'den yakın köşelerinden A'nın içinde kalan pay (ve tersi)
            yakin_b = kf[b][0][dfb < 0.01]
            ic_ba = ic_mi(*kf[a], yakin_b).mean() if len(yakin_b) else 0.0
            dfa, _ = tek[b].query(kf[a][0])
            yakin_a = kf[a][0][dfa < 0.01]
            ic_ab = ic_mi(*kf[b], yakin_a).mean() if len(yakin_a) else 0.0
            # erkekte aynı ölçü (başvuru: BodyParts3D'nin kendi iç içeliği)
            dmb, _ = ta.query(km[b][0])
            mb = km[b][0][dmb < 0.01]
            e_ba = ic_mi(*km[a], mb).sum() if len(mb) else 0
            dma, _ = cKDTree(km[b][0]).query(km[a][0])
            ma = km[a][0][dma < 0.01]
            e_ab = ic_mi(*km[b], ma).sum() if len(ma) else 0
            eklem.append({"a": a, "b": b, "erkek_ara_mm": round(m_ara, 2), "kadin_ara_mm": round(f_ara, 2),
                          "ic_ice_yuzde": round(float(max(ic_ba, ic_ab) * 100), 1),
                          "ic_ice_kose": int(max(ic_ba * len(yakin_b), ic_ab * len(yakin_a))),
                          "erkek_ic_ice_kose": int(max(e_ba, e_ab))})
    sorunlu = [e for e in eklem if (e["ic_ice_kose"] > 20 and e["ic_ice_kose"] > 2 * e["erkek_ic_ice_kose"])
               or e["kadin_ara_mm"] > max(5.0, 3 * e["erkek_ara_mm"] + 2)]
    print(f"eklem: {len(eklem)} çift, sorunlu {len(sorunlu)}")
    for e in sorted(sorunlu, key=lambda e: -e["ic_ice_kose"])[:25]:
        print("  ", e)
    with open(o.cikti, "w") as f:
        json.dump({"yapisma_ozet": ozet, "kaslar": kotu, "eklemler": eklem, "sorunlu_eklemler": sorunlu}, f, indent=1, ensure_ascii=False)


if __name__ == "__main__":
    main()
