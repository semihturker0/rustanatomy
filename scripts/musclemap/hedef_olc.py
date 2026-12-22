#!/usr/bin/env python3
"""dene.sh çıktısındaki kasları (once.glb / sonra.glb) yerleştirilmiş çerçevede MuscleMap yüzeyine uzaklıkla ölçer.

Kullanım: python hedef_olc.py <dene çıktı klasörü> <karsilastirma klasörü> <FMA ...>
MuscleMap yüzeyi: karsilastirma/mm-yerlesik.bin (frames ile ileri dönüşüm; boyun/omuz/sırt için geçerli; pelvis ve bacakta GEÇERSİZ:
orada karsilastir_yerlesik.py'nin kemik ICP'si gerekir). Eşleme: eslesme.tsv (FMA -> MM etiketi).
Yazar: hat10 (once) ve yeni (sonra) için hat->MM ve MM->hat ortanca / %90 (mm), hacim; bire-çok etiketlerde (erector, trapez)
MM tarafı yalnız seçilen FMA'ların birleşimiyle değil bütün MM kasıyla ölçülür: MM->hat değerleri o durumda yalnız bilgi amaçlıdır.
"""
import json
import struct
import sys
from pathlib import Path

import numpy as np
from scipy.spatial import cKDTree

sys.path.insert(0, str(Path(__file__).parent))
import karsilastir  # noqa: E402
import hedef_hazirla  # noqa: E402


def glb_oku(yol):
    """Düğüm adı -> (köşeler, üçgenler) (metre). Yalnız bu projenin glb.rs çıktısı için (tek tampon, üçgen listesi)."""
    b = Path(yol).read_bytes()
    assert b[:4] == b'glTF'
    n = struct.unpack_from('<I', b, 12)[0]
    j = json.loads(b[20:20 + n])
    o = 20 + n
    bn = struct.unpack_from('<I', b, o)[0]
    ikili = b[o + 8:o + 8 + bn]
    T = {5126: ('<f4', 4), 5125: ('<u4', 4), 5123: ('<u2', 2)}
    say = {'SCALAR': 1, 'VEC3': 3, 'VEC2': 2, 'VEC4': 4}

    def acc(i):
        a = j['accessors'][i]
        v = j['bufferViews'][a['bufferView']]
        dt, sz = T[a['componentType']]
        k = say[a['type']]
        bas = v.get('byteOffset', 0) + a.get('byteOffset', 0)
        return np.frombuffer(ikili, dt, a['count'] * k, bas).reshape(-1, k) if k > 1 else \
            np.frombuffer(ikili, dt, a['count'], bas)

    out = {}
    for nd in j['nodes']:
        if 'mesh' not in nd:
            continue
        P, I, off = [], [], 0
        for pr in j['meshes'][nd['mesh']]['primitives']:
            p = acc(pr['attributes']['POSITION']).astype(np.float64)
            P.append(p)
            I.append(acc(pr['indices']).astype(np.int64) + off)
            off += len(p)
        out[nd.get('name', '')] = (np.concatenate(P), np.concatenate(I).reshape(-1, 3))
    return out


def hacim(P, I):
    a, b, c = P[I[:, 0]], P[I[:, 1]], P[I[:, 2]]
    return abs(np.einsum('ij,ij->i', a, np.cross(b, c)).sum() / 6) * 1e6


def main():
    dene, karsi, fmalar = Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3:]
    tablo = hedef_hazirla.eslesme_oku(Path(__file__).with_name('eslesme.tsv'))
    fma_mm = {k.split(':')[1]: v for v, ks in tablo.items() for k in ks}
    mm = {int(k[3:]): p.astype(np.float64) for k, _, p, _ in karsilastir.parcalar_oku(karsi / 'mm-yerlesik.bin')}
    once, sonra = glb_oku(dene / 'once.glb'), glb_oku(dene / 'sonra.glb')

    def bul(d, fma):
        k = [n for n in d if n.split(':')[-1] == fma]
        return d[k[0]] if k else None

    print('FMA        MM   hal    hat->MM ort/p90   MM->hat ort/p90   cm³')
    for f in fmalar:
        f = f if f.startswith('FMA') else 'FMA' + f
        v = fma_mm.get(f)
        if v is None or v not in mm:
            print(f, 'MuscleMap karşılığı yok')
            continue
        A = mm[v]
        agac = cKDTree(A)
        for ad, d in (('once', once), ('sonra', sonra)):
            m = bul(d, f)
            if m is None:
                print(f, ad, 'glb\'de yok')
                continue
            P, I = m
            d1, _ = agac.query(P)
            d2, _ = cKDTree(P).query(A)
            print('%-10s %-4d %-6s %6.1f / %-6.1f  %6.1f / %-6.1f  %5.1f' % (
                f, v, ad, np.median(d1) * 1e3, np.percentile(d1, 90) * 1e3, np.median(d2) * 1e3,
                np.percentile(d2, 90) * 1e3, hacim(P, I)))


if __name__ == '__main__':
    main()
