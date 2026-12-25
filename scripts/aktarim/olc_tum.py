"""Bütün sistemlerin taşma ölçümü, yayın .glb'lerinden (25 Ara 2026). Hiçbir şeyi değiştirmez.
  python olc_tum.py <models klasörü> <erkek|kadin> <çıktı.json> [--h 2.0]
Parça başına: deri dışı köşe payı ve en derin (mm); gerçek kemiğin içine 1 mm'den derin giren köşe payı ve en derin (mm).
"""
import argparse
import json
import os
import re
import struct
import sys
import time

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from tasma import Izgara  # noqa: E402

T0 = time.time()
# tasma_hazirla.py ile aynı: bağ, zar, kıkırdak, disk gerçek kemik sayılmaz.
KEMIK_DEGIL = re.compile(r"ligament|membrane|cartilage|dis[ck]|menisc|capsule|fascia|tendon|retinacul|septum|aponeuros|labrum|pulposus|syndesmos", re.I)
SIS = "skeletal muscular nervous cardiovascular respiratory digestive urinary reproductive sensory endocrine integumentary other".split()
TIP = {5121: np.uint8, 5123: np.uint16, 5125: np.uint32, 5126: np.float32}
BOY = {"SCALAR": 1, "VEC3": 3, "VEC4": 4}


def glb(p):
    b = open(p, "rb").read()
    n = struct.unpack("<I", b[12:16])[0]
    j = json.loads(b[20:20 + n])
    veri = b[28 + n:]

    def al(i):
        a = j["accessors"][i]
        v = j["bufferViews"][a["bufferView"]]
        t, k = TIP[a["componentType"]], BOY[a["type"]]
        assert v.get("byteStride", 0) in (0, np.dtype(t).itemsize * k), "aralıklı görünüm"
        x = np.frombuffer(veri, t, a["count"] * k, v.get("byteOffset", 0) + a.get("byteOffset", 0))
        return x.reshape(-1, k) if k > 1 else x

    for nd in j["nodes"]:
        assert not ({"matrix", "translation", "rotation", "scale"} & set(nd)), "düğüm dönüşümü var"
    out = []
    for m in j["meshes"]:
        P, I, o = [], [], 0
        for pr in m["primitives"]:
            q = al(pr["attributes"]["POSITION"]).astype(float)
            P.append(q)
            I.append(al(pr["indices"]).astype(np.int64) + o)
            o += len(q)
        out.append((m.get("name", "?"), np.concatenate(P), np.concatenate(I)))
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("models")
    ap.add_argument("beden")
    ap.add_argument("cikti")
    ap.add_argument("--h", type=float, default=2.0)
    o = ap.parse_args()
    kok = o.models if o.beden == "erkek" else os.path.join(o.models, "female")
    terim = json.load(open(os.path.join(o.models, "..", "terms.json")))
    ad = lambda k: (terim.get(k, {}).get("en") or {}).get("name", k)
    P = {s: glb(os.path.join(kok, s + ".glb")) for s in SIS}
    deri_k = "FMA7163" if o.beden == "erkek" else "HRA:VH_F_skin"
    print("integumentary:", [(k, ad(k), len(p)) for k, p, _ in P["integumentary"]])
    print("other:", [(k, ad(k)) for k, _, _ in P["other"]])
    deri = [(p, i) for k, p, i in P["integumentary"] if k == deri_k]
    assert deri, "deri bulunamadı"
    tum = np.concatenate([p for v in P.values() for _, p, _ in v])
    iz = Izgara(tum.min(0) - 0.02, tum.max(0) + 0.02, o.h / 1000)
    ic, _ = iz.dolu(deri, "kesit")
    ds = iz.sdf(ic)
    kemik = [(p, i) for k, p, i in P["skeletal"] if not KEMIK_DEGIL.search(ad(k) + " " + k)]
    kic, acik = iz.dolu(kemik, "3b")
    ks = iz.sdf(kic)  # + içeride
    print(f"[{time.time() - T0:.0f}s] ızgara {iz.n.tolist()} deri hacmi {ic.sum() * (o.h / 10) ** 3 / 1000:.1f} L, kemik {len(kemik)}, kapanmayan {acik}", flush=True)
    R = []
    print(f"{o.beden:14s} {'parça':>5} {'deri dışı parça':>15} {'köşe %':>7} {'en derin':>8} | {'kemik içi parça':>15} {'köşe %':>7} {'en derin':>8}")
    for s in SIS:
        S, B, nd, nb = [], [], 0, 0
        for k, p, _ in P[s]:
            if k == deri_k:
                continue
            d, b = iz.ornek(ds, p), iz.ornek(ks, p)
            r = dict(sistem=s, anahtar=k, ad=ad(k), kose=len(p), deri_disi=float((d < 0).mean() * 100), deri_mm=float(max(0, -d.min())),
                     kemik_ici=float((b > 1).mean() * 100) if s != "skeletal" else 0.0, kemik_mm=float(max(0, b.max())) if s != "skeletal" else 0.0)
            R.append(r)
            S.append(d)
            B.append(b)
            nd += r["deri_mm"] > 0
            nb += r["kemik_mm"] > 1
        if not S:
            continue
        S, B = np.concatenate(S), np.concatenate(B)
        kb = "-" if s == "skeletal" else f"{nb:15d} {(B > 1).mean() * 100:7.2f} {max(0, B.max()):8.1f}"
        print(f"{s:14s} {len(P[s]):5d} {nd:15d} {(S < 0).mean() * 100:7.2f} {max(0, -S.min()):8.1f} | {kb}")
    json.dump(R, open(o.cikti, "w"), ensure_ascii=False, indent=0)
    print("\nDERİ DIŞI en derin 25:")
    for r in sorted(R, key=lambda r: -r["deri_mm"])[:25]:
        print(f"  {r['deri_mm']:6.1f} mm %{r['deri_disi']:5.1f}  {r['sistem']:14s} {r['anahtar']} {r['ad']}")
    print("KEMİK İÇİ en derin 20 (kas hariç):")
    for r in sorted((r for r in R if r["sistem"] != "muscular"), key=lambda r: -r["kemik_mm"])[:20]:
        print(f"  {r['kemik_mm']:6.1f} mm %{r['kemik_ici']:5.1f}  {r['sistem']:14s} {r['anahtar']} {r['ad']}")
    print(f"[{time.time() - T0:.0f}s] bitti")


main()
