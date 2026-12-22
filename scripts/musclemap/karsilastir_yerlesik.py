#!/usr/bin/env python3
"""MuscleMap'i hat10'un yerleştirilmiş çerçevesine taşıyıp hat10 kaslarıyla karşılaştırır (ileri yön; ters çözüm yok).

Kullanım: python karsilastir_yerlesik.py <karsilastirma klasörü> <model.json> <parts.json> <assets/debug> <görüntüleyici çıktı klasörü>
Girdi (karşılaştırma klasöründe): mm-ct.bin (BT LPS mm, yerlesik_hazirla.py), mm-yerlesik.bin (frames ile ileri dönüşüm, metre;
`mm_aktar.rs::mm_ileri`). assets/debug: female-kaslar-son.bin (hat10 kasları), female-parts.bin (hat10 kemikleri).

Taşıma:
- Boyun, omuz, göğüs, karın bölgesi etiketleri: `frames::ct_to_placed` sonucu (mm-yerlesik.bin) olduğu gibi.
- Pelvis, uyluk, bacak: hattın çerçevesi bu kemikleri içermediği için (kalça/bacak `vhf.rs` ile yerleşir) parça başına rijit ICP:
  MuscleMap kemiği (BT, ham eksenlere çevrilmiş) -> hat10 kemiği. Pelvis: MM ilium L/R (bütün kalça kemiği) + sacrum -> HRA
  ilium + iskium + pubis (kompakt) L/R + sacrum; femur L/R -> VHF femur; tibia + fibula L/R -> VHF tibia + fibula. Kas, bölgesine ve tarafına göre bir kemik parçasının
  dönüşümünü alır (pelvis bölgesi -> pelvis, uyluk -> femur, bacak -> tibia+fibula; femur etiketi femur, patella femur).
Ölçü (mm): hat10 köşelerinin MM yüzeyine uzaklığı ve tersi (en yakın köşe; MM yüzeyi ~1,4 mm aralıklı, hata < ~0,7 mm),
ağırlık merkezi kayması. Çıktı: tablo-yerlesik.tsv, icp.tsv; görüntüleyici klasörüne meta.json + musclemap.bin + hat10.bin.
"""
import json
import sys
from pathlib import Path

import numpy as np
from scipy.spatial import cKDTree

sys.path.insert(0, str(Path(__file__).parent))
import bindir  # noqa: E402
import karsilastir  # noqa: E402

BOLGE_ICP = {'pelvis', 'thigh', 'leg'}
GECIS = 40.0   # mm: frames -> pelvis karışım bandı (sakrum tepesi çevresi)
# MuscleMap 'ilium' etiketi bütün kalça kemiği (~205 mm); HRA ilium/iskium/pubisi ayrı tutar: hepsi hedef (21 Ara: RMS 9,7 -> 3,6 mm).
KALCA_HEDEF = tuple('HRA:VH_F_%s_compact_bone_%s' % (k, t) for k in ('ilium', 'ischium', 'pubis') for t in 'LR') + ('HRA:VH_F_sacrum',)


def lps_to_ham(p_mm):
    """ct.rs::lps_mm_to_raw: (x, z, -y) / 1000."""
    return np.stack([p_mm[:, 0], p_mm[:, 2], -p_mm[:, 1]], 1) / 1000.0


def kabsch(a, b):
    ca, cb = a.mean(0), b.mean(0)
    u, _, vt = np.linalg.svd((a - ca).T @ (b - cb))
    d = np.sign(np.linalg.det(vt.T @ u.T))
    r = vt.T @ np.diag([1, 1, d]) @ u.T
    return r, cb - r @ ca


def icp(kaynak, hedef, tur=60):
    """Rijit ICP (nokta-nokta, uzak çiftler budanır). Dönüş: (R, t, rms_mm, eşleşen oran)."""
    rng = np.random.default_rng(0)
    ks = kaynak[rng.choice(len(kaynak), min(len(kaynak), 20000), replace=False)]
    agac = cKDTree(hedef)
    r, t = np.eye(3), hedef.mean(0) - ks.mean(0)
    for i in range(tur):
        p = ks @ r.T + t
        d, j = agac.query(p)
        esik = max(np.percentile(d, 80), 0.002)
        m = d <= esik
        r2, t2 = kabsch(p[m], hedef[j[m]])
        r, t = r2 @ r, r2 @ t + t2
    d, _ = agac.query(ks @ r.T + t)
    return r, t, float(np.sqrt(np.mean(np.minimum(d, 0.02) ** 2)) * 1000), float(np.mean(d < 0.003))


def main():
    klasor, model_yol, parts_yol, dbg, gor = map(Path, sys.argv[1:6])
    gor.mkdir(parents=True, exist_ok=True)
    etiket = {int(x['value']): x for x in json.load(open(model_yol))['labels']}
    mm_ad = {v: x['anatomy'] + (' ' + {'left': 'L', 'right': 'R'}.get(x.get('side', ''), '')).rstrip() for v, x in etiket.items()}
    mm_deger = {(x['anatomy'], x.get('side', '')): v for v, x in etiket.items()}
    fma_ad = {x['fma']: x['name'] for x in json.load(open(parts_yol))}

    mm_ct = {int(k[3:]): (p, i) for k, _, p, i in karsilastir.parcalar_oku(klasor / 'mm-ct.bin')}
    mm_fr = {int(k[3:]): (p.astype(np.float64), i) for k, _, p, i in karsilastir.parcalar_oku(klasor / 'mm-yerlesik.bin')}
    hat_kemik = {k: p.astype(np.float64) for k, s, p, _ in karsilastir.parcalar_oku(dbg / 'female-parts.bin')
                 if s == 'skeletal' and (k.startswith('VHF:') or k in KALCA_HEDEF)}

    def mmk(*adlar):
        eksik = [a for a in adlar if a not in mm_deger or mm_deger[a] not in mm_ct]
        assert not eksik, 'MuscleMap kemiği yok: %s' % eksik
        return np.concatenate([lps_to_ham(mm_ct[mm_deger[a]][0].astype(np.float64)) for a in adlar])

    def hk(*adlar):
        return np.concatenate([hat_kemik[a] for a in adlar])

    parcalar = {
        'pelvis': (mmk(('ilium', 'left'), ('ilium', 'right'), ('sacrum', 'no side')), hk(*KALCA_HEDEF)),
    }
    for taraf, T in (('left', 'Left'), ('right', 'Right')):
        parcalar['femur_' + taraf] = (mmk(('femur', taraf)), hk('VHF:%s_Bone_Femur' % T))
        parcalar['tibia_' + taraf] = (mmk(('tibia', taraf), ('fibula', taraf)),
                                      hk('VHF:%s_Bone_Tibia' % T, 'VHF:%s_Bone_Fibula' % T))
    donusum = {}
    satir = ['parca\trms_mm\t3mm_icinde_oran\taci_derece\tkayma_mm']
    for ad, (a, b) in parcalar.items():
        r, t, rms, oran = icp(a, b)
        aci = float(np.degrees(np.arccos(np.clip((np.trace(r) - 1) / 2, -1, 1))))
        donusum[ad] = (r, t)
        satir.append('%s\t%.1f\t%.2f\t%.1f\t%.0f' % (ad, rms, oran, aci, np.linalg.norm(t) * 1000))
    (klasor / 'icp.tsv').write_text('\n'.join(satir) + '\n')
    print('\n'.join(satir))

    def parca_sec(v):
        x = etiket[v]
        bolge, taraf, an = x['region'], x.get('side', ''), x['anatomy']
        if bolge not in BOLGE_ICP:
            return None
        if an in ('ilium', 'sacrum') or (bolge == 'pelvis' and an != 'femur'):
            return 'pelvis'
        if an in ('tibia', 'fibula') or bolge == 'leg':
            return 'tibia_' + taraf
        return 'femur_' + taraf

    # frames ile taşınan kasların pelvise inen kısmı (psoas, erector/multifidus alt ucu) pelvis ICP'siyle taşınır:
    # sakrum tepesinin (BT z, mm) GECIS/2 altı tamamen pelvis, GECIS/2 üstü tamamen frames, arası doğrusal karışım.
    # (21 Ara: önce yalnız frames kullanılıyordu; psoasın alt ucu kalçadan yana çubuk gibi sapıyordu.)
    z_sakrum = float(mm_ct[mm_deger[('sacrum', 'no side')]][0][:, 2].max())
    r_p, t_p = donusum['pelvis']
    mm_yer = {}
    for v, (p_ct, tri) in mm_ct.items():
        s = parca_sec(v)
        if s is None:
            z = p_ct[:, 2].astype(np.float64)
            w = np.clip((z_sakrum + GECIS / 2 - z) / GECIS, 0, 1)[:, None]   # 1 = pelvis
            pel = lps_to_ham(p_ct.astype(np.float64)) @ r_p.T + t_p
            mm_yer[v] = (mm_fr[v][0] * (1 - w) + pel * w, tri)
        else:
            r, t = donusum[s]
            mm_yer[v] = (lps_to_ham(p_ct.astype(np.float64)) @ r.T + t, tri)

    # hat10 kasları, MM etiketine eşlenerek
    hat = {}
    for k, s, p, i in karsilastir.parcalar_oku(dbg / 'female-kaslar-son.bin'):
        if s != 'muscular':
            continue
        v, _ = karsilastir.mm_etiketi(k, fma_ad, mm_deger)
        if v:
            hat.setdefault(v, []).append((k, p.astype(np.float64), i))

    tablo = ['musclemap\tbolge\ttasima\that10_parca\that10_kaynak\that10_to_mm_ort_mm\that10_to_mm_p90_mm\t'
             'mm_to_hat10_ort_mm\tmm_to_hat10_p90_mm\tmerkez_kayma_mm']
    for v in sorted(mm_yer):
        if v not in hat or etiket[v]['anatomy'] in karsilastir_kemik():
            continue
        A = mm_yer[v][0]
        B = np.concatenate([p for _, p, _ in hat[v]])
        d1, _ = cKDTree(A).query(B)
        d2, _ = cKDTree(B).query(A)
        kay = np.linalg.norm(A.mean(0) - B.mean(0))
        tablo.append('%s\t%s\t%s\t%d\t%s\t%.1f\t%.1f\t%.1f\t%.1f\t%.1f' % (
            mm_ad[v], etiket[v]['region'], parca_sec(v) or 'frames', len(hat[v]),
            ','.join(sorted({k.split(':')[0] for k, _, _ in hat[v]})),
            np.median(d1) * 1000, np.percentile(d1, 90) * 1000, np.median(d2) * 1000, np.percentile(d2, 90) * 1000, kay * 1000))
    (klasor / 'tablo-yerlesik.tsv').write_text('\n'.join(tablo) + '\n')
    print('\n'.join(tablo))

    # Görüntüleyici / Blender girdisi: yerleştirilmiş (x = sol, y = üst, z = ön, metre) -> mm, merkezlenmiş
    tum = np.concatenate([p for p, _ in mm_yer.values()]) * 1000
    merkez = ((tum.min(0) + tum.max(0)) / 2).astype(np.float32)

    def yaz(ad, parcalar_v):
        out, o = [], 0
        with open(gor / (ad + '.bin'), 'wb') as f:
            for v, (pos, tri) in sorted(parcalar_v.items()):
                g = (pos * 1000 - merkez).astype('<f4')
                t = np.asarray(tri, '<u4').reshape(-1)
                f.write(g.tobytes())
                f.write(t.tobytes())
                out.append({'v': int(v), 'o': o, 'nv': len(g), 'nt': len(t) // 3})
                o += g.nbytes + t.nbytes
        return out

    hat_birlesik = {}
    for v, liste in hat.items():
        P, T, n = [], [], 0
        for _, p, i in liste:
            P.append(p)
            T.append(np.asarray(i).reshape(-1) + n)
            n += len(p)
        hat_birlesik[v] = (np.concatenate(P), np.concatenate(T))
    meta = {'etiket': {str(v): {'ad': mm_ad[v], 'renk': [int(c) for c in bindir.renk(v)],
                                'kemik': etiket[v]['anatomy'] in karsilastir_kemik()} for v in mm_ad},
            'adlar': {'musclemap': 'MuscleMap', 'hat10': 'hat10 (yayındaki model)'},
            'kaynak': {'musclemap': yaz('musclemap', mm_yer), 'hat10': yaz('hat10', hat_birlesik)}}
    (gor / 'meta.json').write_text(json.dumps(meta, ensure_ascii=False))
    print('görüntüleyici:', gor)


def karsilastir_kemik():
    return {'femur', 'tibia', 'fibula', 'patella', 'ilium', 'sacrum'}


if __name__ == '__main__':
    main()
