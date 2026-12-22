#!/usr/bin/env python3
"""MuscleMap yüzeylerini BT LPS mm'de `cache::write_parts` biçiminde yazar (ileri dönüşüm için `mm_aktar.rs::mm_ileri` girdisi).

Kullanım: python yerlesik_hazirla.py <dseg.nii.gz> <model.json> <çıktı .bin> [adım]
Anahtar `MM:<etiket değeri>`, sistem `skeletal` (femur, tibia, fibula, patella, ilium, sacrum) ya da `muscular`.
Yüzey `uc_boyut.yuzeyler` ile aynı (gauss 1 voksel, 0,5 eş yüzeyi, `adım` voksel; varsayılan 2).
"""
import json
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import bindir  # noqa: E402
import uc_boyut  # noqa: E402

KEMIK = {'femur', 'tibia', 'fibula', 'patella', 'ilium', 'sacrum'}


def yaz(yol, parcalar):
    with open(yol, 'wb') as f:
        f.write(b'RAFP' + struct.pack('<II', 1, len(parcalar)))
        for anahtar, sistem, pos, tri in parcalar:
            for s in (anahtar, sistem):
                b = s.encode()
                f.write(struct.pack('<I', len(b)) + b)
            f.write(struct.pack('<I', len(pos)) + pos.astype('<f4').tobytes())
            f.write(struct.pack('<I', tri.size) + tri.astype('<u4').tobytes())


def main():
    et_yol, model_yol, cikti = sys.argv[1:4]
    adim = int(sys.argv[4]) if len(sys.argv) > 4 else 2
    etiket = {int(x['value']): x for x in json.load(open(model_yol))['labels']}
    et, _, _ = bindir.nifti(et_yol)
    yz = uc_boyut.yuzeyler(et, sorted(etiket), adim)
    parcalar = [('MM:%d' % v, 'skeletal' if etiket[v]['anatomy'] in KEMIK else 'muscular', vert, tri)
                for v, (vert, tri) in sorted(yz.items())]
    yaz(cikti, parcalar)
    print(len(parcalar), 'parça', sum(len(p[2]) for p in parcalar), 'köşe ->', cikti)


if __name__ == '__main__':
    main()
