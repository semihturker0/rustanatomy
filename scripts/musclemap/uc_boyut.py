#!/usr/bin/env python3
"""MuscleMap ve NLM->BT kas etiketlerinden yüzey çıkarıp tarayıcıda 3B karşılaştırma görüntüleyicisi hazırlar.

Kullanım: python uc_boyut.py <dseg.nii.gz> <model.json> <parts.json> <karsilastirma klasörü> <çıktı klasörü> [adım]
Karşılaştırma klasöründe `mm_aktar.rs` çıktıları (nlm-ct.bin, nlm-ct-anahtar.json) olmalı; NLM etiketleri
`karsilastir.py`'nin ad kurallarıyla MuscleMap etiketlerine eşlenir (aynı kas aynı renk).
Yüzey: kas maskesi hafif yumuşatılır (gauss, 1 voksel), 0,5 eş yüzeyi (marching cubes, `adım` voksel; varsayılan 2).
Koordinat: BT LPS mm -> görüntüleyici (x = sol, y = üst, z = ön); sağ elli, önden bakınca hastanın solu ekranın sağında.
Çıktı: <kaynak>.bin (f32 köşeler + u32 üçgenler, art arda) + meta.json + index.html (three.js, CDN).
"""
import json
import sys
from pathlib import Path

import numpy as np
from scipy import ndimage
from skimage.measure import marching_cubes

sys.path.insert(0, str(Path(__file__).parent))
import bindir  # noqa: E402
import karsilastir  # noqa: E402

ARALIK = np.array([0.722656, 0.722656, 1.0])


def yuzeyler(hacim, degerler, adim):
    """Etiket başına (köşeler LPS mm, üçgenler)."""
    kutular = ndimage.find_objects(hacim)
    out = {}
    for v in degerler:
        if v - 1 >= len(kutular) or kutular[v - 1] is None:
            continue
        sl = tuple(slice(max(s.start - 3, 0), s.stop + 3) for s in kutular[v - 1])
        m = (hacim[sl] == v)
        if m.sum() < 200:
            continue
        f = ndimage.gaussian_filter(m.astype(np.float32), 1.0)
        try:
            vert, tri, _, _ = marching_cubes(f, 0.5, spacing=tuple(ARALIK), step_size=adim)
        except (ValueError, RuntimeError):
            continue
        vert += np.array([s.start for s in sl]) * ARALIK
        out[v] = (vert.astype(np.float32), tri.astype(np.uint32))
    return out


def yaz(yuzey, yol, merkez):
    """LPS -> görüntüleyici (x = L, y = S, z = A = -P), merkezlenmiş."""
    parcalar, o = [], 0
    with open(yol, 'wb') as f:
        for v, (vert, tri) in sorted(yuzey.items()):
            g = np.stack([vert[:, 0], vert[:, 2], -vert[:, 1]], 1) - merkez
            g = g.astype('<f4')
            f.write(g.tobytes())
            f.write(tri.astype('<u4').tobytes())   # (x, z, -y) dönüşümünün determinantı +1: üçgen yönü korunur
            parcalar.append({'v': int(v), 'o': o, 'nv': len(g), 'nt': len(tri)})
            o += g.nbytes + tri.nbytes
    return parcalar


def main():
    et_yol, model_yol, parts_yol, karsi, cikti = sys.argv[1:6]
    adim = int(sys.argv[6]) if len(sys.argv) > 6 else 2
    karsi, cikti = Path(karsi), Path(cikti)
    cikti.mkdir(parents=True, exist_ok=True)
    fma_ad = {x['fma']: x['name'] for x in json.load(open(parts_yol))}
    mm_ad, mm_deger = {}, {}
    for x in json.load(open(model_yol))['labels']:
        v = int(x['value'])
        mm_ad[v] = x['anatomy'] + (' ' + {'left': 'L', 'right': 'R'}.get(x.get('side', ''), '')).rstrip()
        mm_deger[(x['anatomy'], x.get('side', ''))] = v
    kemik = {'femur', 'tibia', 'fibula', 'patella', 'ilium', 'sacrum'}

    et, _, _ = bindir.nifti(et_yol)
    mm = yuzeyler(et, sorted(mm_ad), adim)
    del et
    nlm = np.memmap(karsi / 'nlm-ct.bin', '<u2', 'r', shape=(673, 670, 1727), order='F')
    anahtar = json.load(open(karsi / 'nlm-ct-anahtar.json'))
    esle = np.zeros(len(anahtar) + 1, np.uint16)
    for i, k in enumerate(anahtar, 1):
        v, _ = karsilastir.mm_etiketi(k, fma_ad, mm_deger)
        esle[i] = v or 0
    nlm_mm = esle[nlm]
    del nlm
    nl = yuzeyler(nlm_mm, sorted(mm_ad), adim)
    del nlm_mm

    tum = np.concatenate([v for v, _ in mm.values()])
    merkez = (tum.min(0) + tum.max(0)) / 2
    merkez = np.array([merkez[0], merkez[2], -merkez[1]], np.float32)
    meta = {'etiket': {str(v): {'ad': mm_ad[v], 'renk': [int(c) for c in bindir.renk(v)],
                                'kemik': mm_ad[v].split(' ')[0] in kemik} for v in mm_ad},
            'kaynak': {'musclemap': yaz(mm, cikti / 'musclemap.bin', merkez),
                       'nlm': yaz(nl, cikti / 'nlm.bin', merkez)}}
    (cikti / 'meta.json').write_text(json.dumps(meta, ensure_ascii=False))
    for k, s in meta['kaynak'].items():
        print(k, len(s), 'parça', sum(p['nt'] for p in s), 'üçgen')


if __name__ == '__main__':
    main()
