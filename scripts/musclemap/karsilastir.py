#!/usr/bin/env python3
"""MuscleMap segmentasyonunu NLM kas etiketleri ve hat10 kasları ile karşılaştırır (BT ızgarasında).

Kullanım: python karsilastir.py <bt.nii.gz> <dseg.nii.gz> <model.json> <parts.json> <karsilastirma klasörü>
Klasörde `mm_aktar.rs` çıktıları olmalı: nlm-ct.bin, nlm-ct-anahtar.json, hat10-ct.bin.

Çıktılar (aynı klasöre):
- tablo.tsv: MuscleMap etiketi başına MM hacmi; NLM'nin aynı kasa eşlenen etiketlerinin hacmi ve Dice'ı (yalnız NLM'nin
  kapsadığı z aralığında); hat10 köşelerinin MM kas yüzeyine uzaklığı (ortanca / %90, mm) ve MM maskesi içinde kalan oran.
- eslesme.tsv: proje anahtarı -> MuscleMap etiketi (ad kurallarıyla; eşlenmeyenler de yazılır).
- resim/*.png: seçilen eksenel düzeylerde üç pano: MuscleMap | NLM->BT | hat10 kesit çizgileri (renk MM etiketine göre).
Uzaklık: BT vokseli (0,72 mm) çözünürlüğünde, Öklid uzaklık dönüşümüyle.
"""
import json
import re
import struct
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont
from scipy import ndimage

sys.path.insert(0, str(Path(__file__).parent))
import bindir  # noqa: E402

ARALIK = np.array([0.722656, 0.722656, 1.0])

# Proje adı (küçük harf, boşluklu) -> MuscleMap anatomisi. Sıra önemli: ilk tutan kural geçerli.
KURALLAR = [
    # Alt dize tuzağı: 'spinalis thoracis' kuralı 'semispinalis thoracis' ve 'interspinalis thoracis'i de yakalıyordu (21 Ara);
    # bunların MuscleMap karşılığı yok: boş hedef = eşlenmez.
    ('semispinalis thoracis', ''),
    ('interspinalis', ''),
    ('semispinalis capitis', 'semispinalis capitis'),
    ('semispinalis cervicis', 'semispinalis cervicis and multifidus'),
    ('multifidus cervicis', 'semispinalis cervicis and multifidus'),
    ('multifidus', 'thoracolumbar multifidus'),
    ('splenius capitis', 'splenius capitis'),
    ('levator scapulae', 'levator scapulae'),
    ('sternocleidomastoid', 'sternocleidomastoid'),
    ('trapezius', 'trapezius'),
    ('longus colli', 'longus colli'),
    ('deltoid', 'deltoid'),
    ('supraspinatus', 'supraspinatus'),
    ('infraspinatus', 'infraspinatus'),
    ('subscapularis', 'subscapularis'),
    ('rhomboid', 'rhomboid'),
    ('latissimus', 'latissimus dorsi'),
    ('iliocostalis', 'erector spinae'),
    ('longissimus', 'erector spinae'),
    ('spinalis thoracis', 'erector spinae'),
    ('psoas major', 'psoas major'),
    ('quadratus lumborum', 'quadratus lumborum'),
    ('iliacus', 'iliacus'),
    ('gluteus maximus', 'gluteus maximus'),
    ('gluteus medius', 'gluteus medius'),
    ('gluteus minimus', 'gluteus minimus'),
    ('piriformis', 'piriformis'),
    ('obturator internus', 'obturator internus'),
    ('obturator externus', 'obturator externus'),
    ('gemellus', 'gemelli and quadratus femoris'),
    ('quadratus femoris', 'gemelli and quadratus femoris'),
    ('pectineus', 'pectineus'),
    ('sartorius', 'sartorius'),
    ('gracilis', 'gracilis'),
    ('adductor longus', 'adductor longus'),
    ('adductor brevis', 'adductor brevis'),
    ('adductor magnus', 'adductor magnus'),
    ('rectus femoris', 'rectus femoris'),
    ('vastus lateralis', 'vastus lateralis'),
    ('vastus medialis', 'vastus medialis'),
    ('vastus intermedius', 'vastus intermedius'),
    ('tensor fasciae latae', 'tensor fasciae latae'),
    ('semitendinosus', 'semitendinosus'),
    ('semimembranosus', 'semimembranosus'),
    ('short head of biceps femoris', 'biceps femoris short head'),
    ('biceps femoris short', 'biceps femoris short head'),
    ('long head of biceps femoris', 'biceps femoris long head'),
    ('biceps femoris long', 'biceps femoris long head'),
    ('medial head of gastrocnemius', 'medial gastrocnemius'),
    ('gastrocnemius medial', 'medial gastrocnemius'),
    ('lateral head of gastrocnemius', 'lateral gastrocnemius'),
    ('gastrocnemius lateral', 'lateral gastrocnemius'),
    ('soleus', 'soleus'),
    ('tibialis anterior', 'tibialis anterior'),
    ('tibialis posterior', 'tibialis posterior'),
    ('fibularis longus', 'peroneus longus'),
    ('peroneus longus', 'peroneus longus'),
    ('flexor digitorum longus', 'flexor digitorum longus'),
    ('flexor hallucis longus', 'flexor hallucis longus'),
    ('extensor digitorum longus', 'extensor digitorum / hallucis longus'),
    ('extensor hallucis longus', 'extensor digitorum / hallucis longus'),
    ('popliteus', 'popliteus'),
    ('plantaris', 'plantaris'),
]


def proje_adi(anahtar, fma_ad):
    """Anahtar -> (küçük harf ad, taraf 'left'/'right'/None)."""
    on, _, govde = anahtar.partition(':')
    if on == 'VHF':
        m = re.match(r'(Left|Right)_Muscle_(.+)', govde)
        if not m:
            return govde.lower(), None
        ad = re.sub(r'(?<!^)([A-Z])', r' \1', m.group(2)).lower()
        return ad, m.group(1).lower()
    fma = re.search(r'FMA\d+', govde)
    ad = fma_ad.get(fma.group(0), govde) if fma else govde
    ad = ad.lower()
    taraf = 'left' if re.search(r'\bleft\b', ad) else 'right' if re.search(r'\bright\b', ad) else None
    return ad, taraf


def mm_etiketi(anahtar, fma_ad, mm_deger):
    ad, taraf = proje_adi(anahtar, fma_ad)
    for k, mm in KURALLAR:
        if k in ad and taraf:
            return mm_deger.get((mm, taraf)), ad
    return None, ad


def parcalar_oku(yol):
    b = open(yol, 'rb').read()
    assert b[:4] == b'RAFP'
    o = 8
    n = struct.unpack_from('<I', b, o)[0]
    o += 4
    out = []
    for _ in range(n):
        s = []
        for _ in range(2):
            ln = struct.unpack_from('<I', b, o)[0]
            s.append(b[o + 4:o + 4 + ln].decode())
            o += 4 + ln
        nv = struct.unpack_from('<I', b, o)[0]
        pos = np.frombuffer(b, '<f4', nv * 3, o + 4).reshape(-1, 3)
        o += 4 + nv * 12
        ni = struct.unpack_from('<I', b, o)[0]
        idx = np.frombuffer(b, '<u4', ni, o + 4).reshape(-1, 3)
        o += 4 + ni * 4
        iyi = np.isfinite(pos).all(1)          # dönüşümün sayı üretemediği köşeler (NaN) ve onlara bağlı üçgenler atılır
        if not iyi.all():
            idx = idx[iyi[idx].all(1)]
            yeni = np.cumsum(iyi) - 1
            pos, idx = pos[iyi], yeni[idx].astype(np.uint32)
        out.append((s[0], s[1], pos, idx))
    return out


def kesit_cizgileri(pos, idx, z):
    """Üçgen ağının z = sabit (LPS mm) düzlemiyle kesişim doğru parçaları, LPS mm (x, y)."""
    tri = pos[idx]                       # (n, 3, 3)
    d = tri[:, :, 2] - z
    alt, ust = (d < 0).sum(1), (d >= 0).sum(1)
    sec = (alt > 0) & (ust > 0)
    tri, d = tri[sec], d[sec]
    parcalar = []
    for t, dd in zip(tri, d):
        pts = []
        for a, b in ((0, 1), (1, 2), (2, 0)):
            if (dd[a] < 0) != (dd[b] < 0):
                s = dd[a] / (dd[a] - dd[b])
                pts.append(t[a, :2] + s * (t[b, :2] - t[a, :2]))
        if len(pts) == 2:
            parcalar.append(pts)
    return parcalar


def main():
    bt_yol, et_yol, model_yol, parts_yol, klasor = sys.argv[1:6]
    klasor = Path(klasor)
    (klasor / 'resim').mkdir(exist_ok=True)
    fma_ad = {x['fma']: x['name'] for x in json.load(open(parts_yol))}
    mm_ad, mm_deger = {}, {}
    for x in json.load(open(model_yol))['labels']:
        v = int(x['value'])
        mm_ad[v] = x['anatomy'] + (' ' + {'left': 'L', 'right': 'R'}.get(x.get('side', ''), '')).rstrip()
        mm_deger[(x['anatomy'], x.get('side', ''))] = v

    et, _, _ = bindir.nifti(et_yol)
    sekil = et.shape
    nlm = np.memmap(klasor / 'nlm-ct.bin', '<u2', 'r', shape=sekil, order='F')   # dosyadan; bellek dostu
    nlm_anahtar = json.load(open(klasor / 'nlm-ct-anahtar.json'))
    print('MM', sekil, 'NLM dolu voksel', int((nlm > 0).sum()))

    # Eşleme
    satirlar = ['kaynak\tanahtar\tproje_adi\tmusclemap']
    nlm_esle = np.zeros(len(nlm_anahtar) + 1, np.uint16)
    for i, k in enumerate(nlm_anahtar, 1):
        v, ad = mm_etiketi(k, fma_ad, mm_deger)
        nlm_esle[i] = v or 0
        satirlar.append('NLM\t%s\t%s\t%s' % (k, ad, mm_ad.get(v, '-')))
    hat = parcalar_oku(klasor / 'hat10-ct.bin') if (klasor / 'hat10-ct.bin').exists() else []
    if not hat:
        print('hat10-ct.bin yok: yalnız NLM karşılaştırması')
    hat_esle = {}
    for k, sistem, pos, idx in hat:
        if sistem != 'muscular':
            continue
        v, ad = mm_etiketi(k, fma_ad, mm_deger)
        satirlar.append('hat10\t%s\t%s\t%s' % (k, ad, mm_ad.get(v, '-')))
        if v:
            hat_esle.setdefault(v, []).append((k, pos, idx))
    (klasor / 'eslesme.tsv').write_text('\n'.join(satirlar) + '\n')

    # NLM'yi MM etiketlerine çevir; NLM'nin kapsadığı z aralığı
    nlm_mm = nlm_esle[nlm]
    del nlm
    zler = np.nonzero(nlm_mm.any(axis=(0, 1)))[0]
    z0, z1 = int(zler.min()), int(zler.max())
    print('NLM z aralığı (eşlenen kaslar):', z0, z1)
    vml = float(np.prod(ARALIK)) / 1000

    tablo = ['musclemap\tmm_cm3\tmm_cm3_nlm_araliginda\tnlm_cm3\tdice_nlm\that10_parca\that10_kaynak\t'
             'hat10_ort_mm\that10_p90_mm\that10_mm_icinde_oran']
    kutu_mm = ndimage.find_objects(et)
    kutu_nlm = ndimage.find_objects(nlm_mm)
    kutu = lambda L, v: L[v - 1] if v - 1 < len(L) else None
    pad = 40
    for v in sorted(mm_ad):
        km, kn = kutu(kutu_mm, v), kutu(kutu_nlm, v)
        parcalar = hat_esle.get(v, [])
        if km is None and kn is None and not parcalar:
            continue
        kutular = [k for k in (km, kn) if k is not None]
        if parcalar:
            P = np.concatenate([p for _, p, _ in parcalar]) / ARALIK
            if km is None:   # MuscleMap'te bu kas yoksa uzaklık ölçülmez; kutu yalnız NLM'den
                parcalar = []
        if not kutular:   # yalnız hat10'da var (MM ve NLM'de yok): ölçülecek bir şey yok
            tablo.append('%s\t0.0\t0.0\t0.0\tnan\t%d\t\tnan\tnan\tnan' % (mm_ad[v], len(hat_esle.get(v, []))))
            continue
        sl = tuple(slice(max(min(k[i].start for k in kutular) - pad, 0), min(max(k[i].stop for k in kutular) + pad, sekil[i]))
                   for i in range(3))
        m = et[sl] == v
        n = nlm_mm[sl] == v
        n_mm = int(m.sum())
        zz = np.arange(sl[2].start, sl[2].stop)
        ar = (zz >= z0) & (zz <= z1)
        a, b = int(m[:, :, ar].sum()), int(n[:, :, ar].sum())
        dice = 2 * int((m[:, :, ar] & n[:, :, ar]).sum()) / (a + b) if b else float('nan')
        h_ort = h_p90 = h_ic = float('nan')
        kaynak = ''
        if parcalar and n_mm:
            ic = ndimage.distance_transform_edt(m, sampling=ARALIK)
            dis = ndimage.distance_transform_edt(~m, sampling=ARALIK)
            uz = np.where(m, ic, dis)          # kas yüzeyine uzaklık (yaklaşık, voksel çözünürlüğünde)
            I = np.round(P).astype(int) - np.array([q.start for q in sl])
            ic_kutu = np.all((I >= 0) & (I < np.array(m.shape)), axis=1)
            d = np.full(len(I), np.inf)          # kutu dışı (MM kasından ~29 mm'den uzak): sonsuz sayılır
            d[ic_kutu] = uz[tuple(I[ic_kutu].T)]
            h_ort, h_p90 = float(np.median(d)), float(np.percentile(d, 90))
            h_ic = float(np.mean(m[tuple(I[ic_kutu].T)])) * ic_kutu.mean() if ic_kutu.any() else 0.0
            kaynak = ','.join(sorted({k.split(':')[0] for k, _, _ in parcalar}))
        tablo.append('%s\t%.1f\t%.1f\t%.1f\t%.3f\t%d\t%s\t%.1f\t%.1f\t%.2f' % (
            mm_ad[v], n_mm * vml, a * vml, b * vml, dice, len(parcalar), kaynak, h_ort, h_p90, h_ic))
    (klasor / 'tablo.tsv').write_text('\n'.join(tablo) + '\n')
    print('\n'.join(tablo))

    # Resimler: eksenel düzeyler
    bt, _, srow = bindir.nifti(bt_yol)
    bindir.KAYDIR = 1024 if bt.min() >= 0 else 0
    try:
        yazi = ImageFont.truetype('DejaVuSans.ttf', 13)
    except OSError:
        yazi = ImageFont.load_default()
    W = sekil[0]
    hedefler = ['sternocleidomastoid R', 'levator scapulae R', 'deltoid R', 'infraspinatus R', 'rhomboid R',
                'latissimus dorsi R', 'erector spinae R', 'quadratus lumborum R', 'psoas major R', 'gluteus maximus R',
                'gluteus medius R', 'adductor magnus R', 'vastus lateralis R']
    ters = {a: v for v, a in mm_ad.items()}
    for i, h in enumerate(hedefler):
        v = ters.get(h)
        if v is None:
            continue
        km = kutu(kutu_mm, v)
        if km is None:
            continue
        say = (et[km] == v).sum(axis=(0, 1))
        z = km[2].start + int(np.argmax(say))
        gri = bindir.pencere(bt[:, :, z].T[:, ::-1])          # satır y (ön yukarı), sütun ters x (hastanın solu solda)
        taban = np.repeat(gri[..., None], 3, 2).astype(np.float32)
        panolar = []
        for kaynak in ('mm', 'nlm'):
            e2 = (et[:, :, z] if kaynak == 'mm' else nlm_mm[:, :, z]).T[:, ::-1]
            p = taban.copy()
            for u in np.unique(e2):
                if not u:
                    continue
                mk = e2 == u
                p[mk] = p[mk] * 0.45 + bindir.renk(int(u)) * 0.55
                s = mk & ~ndimage.binary_erosion(mk)
                p[s] = bindir.renk(int(u))
            panolar.append(Image.fromarray(p.astype(np.uint8)))
        hp = Image.fromarray(taban.astype(np.uint8))
        c = ImageDraw.Draw(hp)
        for u, parcalar in hat_esle.items():
            for k, pos, idx in parcalar:
                for a, b in kesit_cizgileri(pos, idx, z * ARALIK[2]):
                    pa = (W - 1 - a[0] / ARALIK[0], a[1] / ARALIK[1])
                    pb = (W - 1 - b[0] / ARALIK[0], b[1] / ARALIK[1])
                    c.line([pa, pb], fill=tuple(int(x) for x in bindir.renk(u)), width=2)
        panolar.append(hp)
        g, y = panolar[0].size
        tuval = Image.new('RGB', (g * 3 + 20, y + 30), 'black')
        for j, p in enumerate(panolar):
            tuval.paste(p, (j * (g + 10), 30))
        d = ImageDraw.Draw(tuval)
        nlm_var = z0 <= z <= z1
        d.text((6, 6), 'z=%d (%s en geniş)   MuscleMap  |  NLM->BT%s  |  hat10 kesit çizgisi   [ekranın solu = hastanın solu]'
               % (z, h, '' if nlm_var else ' (bu düzeyde NLM yok)'), fill='white', font=yazi)
        tuval.save(klasor / 'resim' / ('%02d_z%04d_%s.png' % (i, z, h.replace(' ', '_'))), optimize=True)
    print('resimler yazıldı')


if __name__ == '__main__':
    main()
