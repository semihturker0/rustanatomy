"""carpisma.py sonucunu .glb'lere işler: köşe sırası aynı, konum + normal + min/max yenilenir; renk, üçgen, ad değişmez.
  python glb_yaz.py <kaynak assets> <yeni assets> <erkek yeni.npz|-> <kadin yeni.npz|->
Kaynak assets'e dokunmaz; yeni klasör var olmamalı. parts.json sınır kutuları da yenilenir.
"""
import json, os, shutil, struct, sys  # noqa: E401
import numpy as np

kay, yeni, ne, nk = sys.argv[1:5]
assert not os.path.exists(yeni), "hedef var: " + yeni
shutil.copytree(kay, yeni, ignore=shutil.ignore_patterns("debug"))
SIS = "skeletal muscular nervous cardiovascular respiratory digestive urinary reproductive sensory endocrine integumentary other".split()
kutu = {}
for beden, npz in (("", ne), ("female", nk)):
    if npz == "-":
        continue
    N = np.load(npz)
    for s in SIS:
        yol = os.path.join(yeni, "models", beden, s + ".glb")
        b = open(yol, "rb").read()
        n = struct.unpack("<I", b[12:16])[0]
        j = json.loads(b[20:20 + n])
        veri = bytearray(b[28 + n:])

        def yer(i):
            a = j["accessors"][i]
            v = j["bufferViews"][a["bufferView"]]
            return a, v.get("byteOffset", 0) + a.get("byteOffset", 0)

        for sira, m in enumerate(j["meshes"]):
            P = N[f"{s}/{sira}"].astype("<f4")
            o = 0
            for pr in m["primitives"]:
                a, bas = yer(pr["attributes"]["POSITION"])
                p = P[o:o + a["count"]]
                o += a["count"]
                veri[bas:bas + p.nbytes] = p.tobytes()
                a["min"], a["max"] = [float(x) for x in p.min(0)], [float(x) for x in p.max(0)]
                ia, ib = yer(pr["indices"])
                tip = {5121: "u1", 5123: "<u2", 5125: "<u4"}[ia["componentType"]]
                t = np.frombuffer(bytes(veri[ib:ib + ia["count"] * np.dtype(tip).itemsize]), tip).astype(np.int64).reshape(-1, 3)
                q = p.astype(float)
                fn = np.cross(q[t[:, 1]] - q[t[:, 0]], q[t[:, 2]] - q[t[:, 0]])
                nr = np.zeros_like(q)
                for k in range(3):
                    np.add.at(nr, t[:, k], fn)
                L = np.linalg.norm(nr, axis=1, keepdims=True)
                na, nb = yer(pr["attributes"]["NORMAL"])
                eski = np.frombuffer(bytes(veri[nb:nb + na["count"] * 12]), "<f4").reshape(-1, 3)
                nr = np.where(L > 1e-15, nr / np.maximum(L, 1e-15), eski).astype("<f4")
                veri[nb:nb + nr.nbytes] = nr.tobytes()
            assert o == len(P)
            kutu[(beden or "male", m["name"])] = (P.min(0), P.max(0))
        js = json.dumps(j, ensure_ascii=False, separators=(",", ":")).encode()
        js += b" " * (-len(js) % 4)
        open(yol, "wb").write(b[:8] + struct.pack("<I", 28 + len(js) + len(veri)) + struct.pack("<I", len(js)) + b"JSON" + js + struct.pack("<I", len(veri)) + b"BIN\0" + bytes(veri))
pj = os.path.join(yeni, "parts.json")
J = json.load(open(pj))
say = 0
for r in (J if isinstance(J, list) else J["parts"]):
    k = kutu.get((r.get("body") or "male", r["fma"]))
    if k:
        r["min"], r["max"] = [float(x) for x in k[0]], [float(x) for x in k[1]]
        say += 1
json.dump(J, open(pj, "w"), ensure_ascii=False, separators=(",", ":"))
print("yazıldı", yeni, "parts.json güncellenen", say)
