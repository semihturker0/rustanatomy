#!/usr/bin/env python3
"""Seçilen MuscleMap kaslarından, hattın NLM kas yoluna verilecek HEDEF etiket hacmini hazırlar (BT ızgarasında).

Akış (altyapı, 21 Ara 2026): hedef_hazirla.py (bu) -> `mm_aktar.rs::mm_hedef` (hedefi NLM ızgarasına çekip yeni labels.bin klasörü
yazar) -> `RUSTANATOMY_NLM_DIR=<o klasör> scripts/atolye/dene.sh <FMA...>` (hat kodu değişmez; erkek şablonu hedefe uydurulur).

Kullanım:
  python hedef_hazirla.py --secim "sternocleidomastoid:right,levator scapulae:left" --cikti <klasör>
      [--dseg ...] [--model ...] [--eslesme scripts/musclemap/eslesme.tsv] [--nlm-ct <karsilastirma>/nlm-ct.bin]
      [--sigma-xy 1.0] [--sigma-z 1.5]
Seçim: `anatomi:taraf` (model.json'daki yazımla; taraf left/right/'no side'), virgülle. `hepsi-boyun`, `hepsi-sirt` kısaltmaları:
bkz. GRUPLAR.

- Yumuşatma: kas maskesi 3B gauss (voksel cinsinden sigma; z'de daha geniş: 2B modelin kesitten kesite basamağı) sonra 0,5 eşiği.
- Bire-çok (eslesme.tsv'de bir MM etiketine birden çok anahtar, ör. erector spinae, trapez, rhomboid major/minor): MM bölgesi,
  mevcut NLM etiketleri (nlm-ct.bin, BT ızgarasında) tohum alınıp en yakın tohuma göre anahtarlara bölünür: dış sınır MuscleMap'ten,
  iç bölünme NLM'den. Tohumu olmayan anahtar HATA verir (sessizce atlanmaz).
Çıktı: hedef-ct.bin (u16, BT ızgarası, x en hızlı; 0 yok, i -> hedef-anahtar.json[i-1]), hedef-anahtar.json, hedef-bilgi.json.
"""
import argparse
import json
import sys
from pathlib import Path

import numpy as np
from scipy import ndimage

sys.path.insert(0, str(Path(__file__).parent))
import bindir  # noqa: E402

KOK = Path(__file__).resolve().parents[2]
SEKIL = (673, 670, 1727)
ARALIK = np.array([0.722656, 0.722656, 1.0])
GRUPLAR = {
    'hepsi-boyun': ['sternocleidomastoid', 'levator scapulae', 'splenius capitis', 'semispinalis capitis',
                    'semispinalis cervicis and multifidus', 'longus colli'],
    'hepsi-sirt': ['erector spinae', 'rhomboid', 'trapezius'],
}


def eslesme_oku(yol):
    tablo = {}
    for satir in open(yol, encoding='utf-8'):
        if satir.startswith('#') or satir.startswith('mm_deger') or not satir.strip():
            continue
        d, an, taraf, anahtar, _ = satir.rstrip('\n').split('\t')
        tablo.setdefault(int(d), []).append(anahtar)
    return tablo


def main():
    a = argparse.ArgumentParser()
    a.add_argument('--secim', required=True)
    a.add_argument('--cikti', required=True)
    a.add_argument('--dseg', default=str(KOK / 'data/raw/musclemap/sonuc/cikti/02_Female_dseg.nii.gz'))
    a.add_argument('--model', default=str(KOK / 'data/raw/musclemap/sonuc/cikti/model.json'))
    a.add_argument('--eslesme', default=str(KOK / 'scripts/musclemap/eslesme.tsv'))
    a.add_argument('--nlm-ct', default=str(KOK / 'data/raw/musclemap/karsilastirma/nlm-ct.bin'))
    a.add_argument('--sigma-xy', type=float, default=1.0)
    a.add_argument('--sigma-z', type=float, default=1.5)
    a.add_argument('--kip', choices=['mm', 'birlesim'], default='mm',
                   help='mm: hedef yalnız MuscleMap; birlesim: MuscleMap ∪ mevcut NLM etiketi (MM kasın bir kısmını eksik '
                        'bıraktığında, ör. trapez dar şerit; 21 Ara)')
    g = a.parse_args()
    cikti = Path(g.cikti)
    cikti.mkdir(parents=True, exist_ok=True)

    etiket = {(x['anatomy'], x.get('side', '')): int(x['value']) for x in json.load(open(g.model))['labels']}
    tablo = eslesme_oku(g.eslesme)
    secim = []
    for s in g.secim.split(','):
        s = s.strip()
        if s in GRUPLAR:
            secim += [(an, t) for an in GRUPLAR[s] for t in ('left', 'right') if (an, t) in etiket]
            continue
        an, _, taraf = s.partition(':')
        if (an, taraf) not in etiket:
            sys.exit('model.json\'da yok: %r (yazım model.json\'daki gibi olmalı)' % s)
        secim.append((an, taraf))
    nlm_anahtar = json.load(open(Path(g.nlm_ct).with_name('nlm-ct-anahtar.json')))
    anahtar_no = {k: i for i, k in enumerate(nlm_anahtar, 1)}

    et, _, _ = bindir.nifti(g.dseg)
    nlm = np.memmap(g.nlm_ct, '<u2', 'r', shape=SEKIL, order='F')
    kutular = ndimage.find_objects(et)
    hedef = np.zeros(SEKIL, np.uint16, order='F')
    anahtarlar, bilgi = [], {'kip': g.kip, 'secim': ['%s:%s' % s for s in secim], 'sigma_voksel': [g.sigma_xy, g.sigma_xy, g.sigma_z],
                              'kaslar': {}}
    vml = float(np.prod(ARALIK)) / 1000
    for an, taraf in secim:
        v = etiket[(an, taraf)]
        keys = tablo.get(v)
        if not keys:
            sys.exit('eslesme.tsv\'de karşılığı yok: %s:%s (%d)' % (an, taraf, v))
        if v - 1 >= len(kutular) or kutular[v - 1] is None:
            sys.exit('MuscleMap sonucunda bu etiket boş: %s:%s' % (an, taraf))
        pad = 30 if len(keys) > 1 else 6   # bire-çokta tohumlar MM sınırının biraz dışında da olabilir
        sl = tuple(slice(max(k.start - pad, 0), min(k.stop + pad, SEKIL[i])) for i, k in enumerate(kutular[v - 1]))
        f = ndimage.gaussian_filter((et[sl] == v).astype(np.float32), (g.sigma_xy, g.sigma_xy, g.sigma_z))
        mk = f >= 0.5
        if g.kip == 'birlesim':
            mk |= np.isin(np.asarray(nlm[sl]), [anahtar_no[k] for k in keys if k in anahtar_no])
        for k in keys:
            if k not in anahtarlar:
                anahtarlar.append(k)
        idx = np.array([anahtarlar.index(k) + 1 for k in keys], np.uint16)
        if len(keys) == 1:
            atanan = np.where(mk, idx[0], 0).astype(np.uint16)
        else:
            n = np.asarray(nlm[sl])
            tohum = np.zeros(n.shape, np.int16)
            for j, k in enumerate(keys):
                if k not in anahtar_no:
                    sys.exit('NLM etiketlerinde yok (tohum alınamaz): %s' % k)
                tohum[n == anahtar_no[k]] = j + 1
            eksik = [keys[j] for j in range(len(keys)) if not (tohum == j + 1).any()]
            if eksik:
                sys.exit('%s:%s için tohumu olmayan anahtar(lar): %s — eslesme.tsv\'den çıkar ya da tohum ekle' % (an, taraf, eksik))
            en_yakin = ndimage.distance_transform_edt(tohum == 0, sampling=ARALIK, return_distances=False,
                                                      return_indices=True)
            parca = tohum[tuple(en_yakin)]
            atanan = np.where(mk, idx[parca - 1], 0).astype(np.uint16)
            del en_yakin, parca, n, tohum
        h = hedef[sl]
        cakisan = int(((h > 0) & (atanan > 0)).sum())
        h[atanan > 0] = atanan[atanan > 0]
        bilgi['kaslar']['%s:%s' % (an, taraf)] = {
            'mm_deger': v, 'anahtarlar': keys, 'mm_cm3': round(float((et[sl] == v).sum()) * vml, 1),
            'yumusak_cm3': round(float(mk.sum()) * vml, 1), 'baska_secimle_cakisan_voksel': cakisan,
            'anahtar_cm3': {k: round(float((atanan == idx[j]).sum()) * vml, 1) for j, k in enumerate(keys)}}
        print('%-40s %s' % ('%s:%s' % (an, taraf), bilgi['kaslar']['%s:%s' % (an, taraf)]['anahtar_cm3']), flush=True)
    hedef.ravel(order='F').astype('<u2').tofile(cikti / 'hedef-ct.bin')
    (cikti / 'hedef-anahtar.json').write_text(json.dumps(anahtarlar, indent=1))
    (cikti / 'hedef-bilgi.json').write_text(json.dumps(bilgi, indent=1, ensure_ascii=False))
    print(len(anahtarlar), 'anahtar ->', cikti)


if __name__ == '__main__':
    main()
