#!/usr/bin/env python3
"""MuscleMap segmentasyonunu kadının BT kesitlerine bindirip PNG çıkarır.

Kullanım: python bindir.py <bt.nii.gz> <dseg.nii.gz> <model.json> <çıktı klasörü>
Her resim: solda yalın BT (yumuşak doku penceresi), sağda renkli etiketler + sınır çizgisi + adlar.
Eksenel düzeyler etiketlere göre seçilir (o kasın en geniş kesiti); ayrıca orta koronal ve iki sagittal.
Hazırlık aracı (Python, 20 Ara kararı); nibabel gerekmez, NIfTI-1 başlığı elle okunur.
"""
import colorsys
import gzip
import hashlib
import json
import struct
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont
from scipy import ndimage

TURLER = {2: np.uint8, 4: np.int16, 8: np.int32, 16: np.float32, 64: np.float64, 256: np.int8, 512: np.uint16}


def nifti(yol):
    with gzip.open(yol) as f:
        ham = f.read()
    h = ham[:352]
    assert struct.unpack('<i', h[:4])[0] == 348, 'NIfTI-1 değil'
    dim = struct.unpack('<8h', h[40:56])
    sekil = dim[1:1 + dim[0]]
    dt = struct.unpack('<h', h[70:72])[0]
    pd = struct.unpack('<8f', h[76:108])
    ofset = int(struct.unpack('<f', h[108:112])[0])
    egim, kesisim = struct.unpack('<ff', h[112:120])
    srow = np.array(struct.unpack('<12f', h[280:328])).reshape(3, 4)
    d = np.frombuffer(ham, dtype=TURLER[dt], offset=ofset, count=int(np.prod(sekil))).reshape(sekil, order='F')
    if egim not in (0.0, 1.0) or kesisim != 0.0:
        d = d * egim + kesisim
    return d, np.array(pd[1:4]), srow


def renk(deger):
    h = int(hashlib.md5(str(deger).encode()).hexdigest()[:8], 16)
    r, g, b = colorsys.hsv_to_rgb((h % 360) / 360, 0.75, 1.0)
    return np.array([r, g, b]) * 255


def merkez(m, eksen):
    """Maskenin verilen eksendeki ağırlık merkezi (bellek dostu: tüm hacmi kayan noktaya çevirmez)."""
    diger = tuple(i for i in range(m.ndim) if i != eksen)
    say = m.sum(axis=diger, dtype=np.int64)
    return int(round((say * np.arange(len(say))).sum() / say.sum()))


KAYDIR = 0   # BT HU + KAYDIR olarak saklanmışsa (BoneHub: uint16, HU+1024)


def pencere(bt, alt=-160, ust=240):
    return (np.clip((bt.astype(np.float32) - KAYDIR - alt) / (ust - alt), 0, 1) * 255).astype(np.uint8)


def resim(bt2, et2, adlar, olcek, baslik, yol, yazi):
    """bt2, et2: (satır, sütun) gösterim yönünde. olcek: (satır mm, sütun mm) piksel boyu."""
    gri = pencere(bt2)
    rgb = np.repeat(gri[..., None], 3, axis=2).astype(np.float32)
    ust = rgb.copy()
    var = [int(v) for v in np.unique(et2) if v]
    for v in var:
        m = et2 == v
        ust[m] = ust[m] * 0.45 + renk(v) * 0.55
        sinir = m & ~ndimage.binary_erosion(m)
        ust[sinir] = renk(v)
    # Kare piksele getir (koronal/sagittalde dilim aralığı 1 mm, düzlem içi 0,72 mm)
    taban = min(olcek)
    boy = (round(bt2.shape[1] * olcek[1] / taban), round(bt2.shape[0] * olcek[0] / taban))
    sol = Image.fromarray(rgb.astype(np.uint8)).resize(boy, Image.BILINEAR)
    sag = Image.fromarray(ust.astype(np.uint8)).resize(boy, Image.NEAREST)
    sy, sx = boy[1] / bt2.shape[0], boy[0] / bt2.shape[1]
    tuval = Image.new('RGB', (boy[0] * 2 + 10, boy[1] + 30), 'black')
    tuval.paste(sol, (0, 30))
    tuval.paste(sag, (boy[0] + 10, 30))
    c = ImageDraw.Draw(tuval)
    c.text((6, 6), baslik, fill='white', font=yazi)
    for v in var:
        m = et2 == v
        if m.sum() < 40:
            continue
        lab, n = ndimage.label(m)
        en = np.argmax(ndimage.sum(m, lab, range(1, n + 1))) + 1
        y, x = ndimage.center_of_mass(lab == en)
        c.text((boy[0] + 10 + x * sx, 30 + y * sy), adlar.get(v, str(v)), fill='white', font=yazi,
               anchor='mm', stroke_width=2, stroke_fill='black')
    tuval.save(yol, optimize=True)


def main():
    bt_yol, et_yol, model_yol, cikti = sys.argv[1:5]
    cikti = Path(cikti)
    cikti.mkdir(parents=True, exist_ok=True)
    bt, pd, srow = nifti(bt_yol)
    et, pd2, srow2 = nifti(et_yol)
    assert bt.shape == et.shape and np.allclose(srow, srow2, atol=1e-2), 'BT ve segmentasyon aynı ızgarada değil'
    global KAYDIR
    KAYDIR = 1024 if bt.min() >= 0 else 0   # işaretsiz BT: hava 0, su 1024
    print('HU kaydırma', KAYDIR)
    print('şekil', bt.shape, 'piksel', pd, '\nsrow\n', np.round(srow, 3))
    adlar = {}
    for x in json.load(open(model_yol))['labels']:
        kisa = {'left': 'L', 'right': 'R'}.get(x.get('side', ''), '')
        adlar[int(x['value'])] = (x['anatomy'] + (' ' + kisa if kisa else '')).strip()
    try:
        yazi = ImageFont.truetype('DejaVuSans.ttf', 13)
    except OSError:
        yazi = ImageFont.load_default()

    # Görüntü yönü: srow köşegeni işaretinden (RAS+). Ön yukarı / baş yukarı; ekranın solu HASTANIN SOLU (radyolojik değil).
    sx, sy, sz = np.sign(np.diag(srow[:, :3]))

    def eksenel(z):
        b, e = bt[:, :, z], et[:, :, z]            # (x, y)
        b, e = b.T, e.T                              # satır = y, sütun = x
        if sy > 0:                                   # +y anterior ise ön yukarı gelsin diye ters çevir
            b, e = b[::-1], e[::-1]
        if sx < 0:                                   # sütun soldan sağa: hastanın sağından soluna
            b, e = b[:, ::-1], e[:, ::-1]
        return b, e

    def koronal(y):
        b, e = bt[:, y, :].T, et[:, y, :].T          # satır = z, sütun = x
        if sz > 0:
            b, e = b[::-1], e[::-1]                  # baş yukarı
        if sx < 0:
            b, e = b[:, ::-1], e[:, ::-1]
        return b, e

    def sagittal(x):
        b, e = bt[x, :, :].T, et[x, :, :].T          # satır = z, sütun = y
        if sz > 0:
            b, e = b[::-1], e[::-1]
        if sy < 0:
            b, e = b[:, ::-1], e[:, ::-1]            # ön solda
        return b, e

    # Eksenel düzeyler: her hedef kasın en geniş kesiti
    ad_deger = {v: k for k, v in adlar.items()}
    hedefler = ['sternocleidomastoid R', 'levator scapulae R', 'supraspinatus R', 'deltoid R', 'infraspinatus R',
                'rhomboid R', 'latissimus dorsi R', 'quadratus lumborum R', 'psoas major R', 'gluteus maximus R',
                'obturator internus R', 'adductor magnus R', 'vastus lateralis R', 'popliteus R', 'medial gastrocnemius R',
                'tibialis anterior R']
    yapilan = []
    for i, h in enumerate(hedefler):
        v = ad_deger.get(h)
        if v is None:
            print('modelde yok, atlandı:', h)
            continue
        say = (et == v).sum(axis=(0, 1))
        if not say.any():
            print('segmentasyonda yok, atlandı:', h)
            continue
        z = int(np.argmax(say))
        b, e = eksenel(z)
        ad = '%02d_eksenel_z%04d_%s.png' % (i, z, h.replace(' ', '_'))
        resim(b, e, adlar, (pd[1], pd[0]), 'eksenel z=%d (%s en geniş)  sol: BT  sağ: MuscleMap  [ekranın solu = hastanın solu]' % (z, h),
              cikti / ad, yazi)
        yapilan.append(ad)
    # Koronal: gövdenin orta-arkası (erector spinae ağırlık merkezi) ve ortası
    es = np.isin(et, [ad_deger[k] for k in ('erector spinae L', 'erector spinae R') if k in ad_deger])
    y_es = merkez(es, 1) if es.any() else bt.shape[1] // 2
    del es
    for etiket, y in (('orta', bt.shape[1] // 2), ('sirt', y_es)):
        b, e = koronal(y)
        ad = '50_koronal_%s_y%04d.png' % (etiket, y)
        resim(b, e, adlar, (pd[2], pd[0]), 'koronal y=%d (%s)' % (y, etiket), cikti / ad, yazi)
        yapilan.append(ad)
    # Sagittal: orta hat ve sağ uyluk ekseni (femur R ağırlık merkezi)
    fr = et == ad_deger.get('femur R', -1)
    x_f = merkez(fr, 0) if fr.any() else bt.shape[0] // 3
    del fr
    for etiket, x in (('orta', bt.shape[0] // 2), ('sag_uyluk', x_f)):
        b, e = sagittal(x)
        ad = '60_sagittal_%s_x%04d.png' % (etiket, x)
        resim(b, e, adlar, (pd[2], pd[1]), 'sagittal x=%d (%s)' % (x, etiket), cikti / ad, yazi)
        yapilan.append(ad)
    print('\n'.join(yapilan))


if __name__ == '__main__':
    main()
