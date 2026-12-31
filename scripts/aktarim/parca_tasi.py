"""Yayındaki .glb'lerde bir parçayı bir sistemden ötekine taşır; hattı yeniden koşmadan (modeller elle işlenmiş).
  python parca_tasi.py <kaynak assets> <çıktı klasörü> FMA52781=integumentary FMA59816=integumentary
Yalnız erkek beden. Kaynağa yazmaz; çıktıya yalnız değişen dosyalar yazılır (düz: sistem.glb, parts.json).
Köşe, normal, renk ve üçgen baytları aynen taşınır; parça hedefin sonuna eklenir (eski sıralar kaymaz) ve hedefteki
en büyük parçanın (deride: derinin kendisi) materyalini alır. Yazılanlar yeniden okunup kaynakla karşılaştırılır.
"""
import copy
import hashlib
import json
import os
import struct
import sys

BOY = {5121: 1, 5123: 2, 5125: 4, 5126: 4}
KAT = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}


def oku(yol):
    b = open(yol, "rb").read()
    n = struct.unpack("<I", b[12:16])[0]
    m = struct.unpack("<I", b[20 + n:24 + n])[0]
    return json.loads(b[20:20 + n]), b[28 + n:28 + n + m]


def baytlar(j, v, i):
    a = j["accessors"][i]
    w = j["bufferViews"][a["bufferView"]]
    assert "byteStride" not in w and "sparse" not in a
    bas = w.get("byteOffset", 0) + a.get("byteOffset", 0)
    return v[bas:bas + a["count"] * BOY[a["componentType"]] * KAT[a["type"]]]


def erisimler(pr):
    return [*sorted(pr["attributes"].items()), ("indices", pr["indices"])]


def ozet(j, v):
    """mesh adı -> primitive başına (öznitelik, köşe sayısı, tür, min, max, bayt özeti)."""
    c = {}
    for m in j["meshes"]:
        assert m["name"] not in c
        c[m["name"]] = [
            [(ad, *(j["accessors"][i].get(k) for k in ("count", "componentType", "type", "normalized", "min", "max")),
              hashlib.sha256(baytlar(j, v, i)).hexdigest()) for ad, i in erisimler(pr)]
            for pr in m["primitives"]]
    return c


def kur(j, v, meshler):
    """`meshler`: (kaynak json, kaynak veri, mesh, materyal|None). j'nin materyal ve künyesiyle yeni glb içeriği."""
    y = {k: copy.deepcopy(x) for k, x in j.items() if k not in ("accessors", "bufferViews", "meshes", "nodes", "buffers", "scenes")}
    y.update(accessors=[], bufferViews=[], meshes=[], nodes=[])
    veri = bytearray()
    for kj, kv, m, mat in meshler:
        m = copy.deepcopy(m)
        for pr in m["primitives"]:
            if mat is not None:
                pr["material"] = mat
            yeni = {}
            # Bayt sırası kaynaktaki gibi kalsın: erişim numarasına göre.
            for ad, i in sorted(erisimler(pr), key=lambda x: x[1]):
                a = copy.deepcopy(kj["accessors"][i])
                w = copy.deepcopy(kj["bufferViews"][a["bufferView"]])
                b = baytlar(kj, kv, i)
                a.pop("byteOffset", None)
                a["bufferView"] = len(y["bufferViews"])
                w["byteOffset"], w["byteLength"] = len(veri), len(b)
                yeni[ad] = len(y["accessors"])
                y["accessors"].append(a)
                y["bufferViews"].append(w)
                veri += b + b"\0" * (-len(b) % 4)
            pr["indices"] = yeni.pop("indices")
            pr["attributes"] = {ad: yeni[ad] for ad in pr["attributes"]}
        y["nodes"].append({"mesh": len(y["meshes"]), "name": m["name"]})
        y["meshes"].append(m)
    y["buffers"] = [{"byteLength": len(veri)}]
    y["scenes"] = [{"nodes": list(range(len(y["nodes"])))}]
    return y, bytes(veri)


def yaz(yol, j, v):
    js = json.dumps(j, ensure_ascii=False, separators=(",", ":")).encode()
    js += b" " * (-len(js) % 4)
    with open(yol, "wb") as f:
        f.write(b"glTF" + struct.pack("<II", 2, 28 + len(js) + len(v)))
        f.write(struct.pack("<I", len(js)) + b"JSON" + js + struct.pack("<I", len(v)) + b"BIN\0" + v)


def main():
    kaynak, cikti = sys.argv[1:3]
    hedef = dict(x.split("=") for x in sys.argv[3:])
    assert hedef and os.path.realpath(kaynak) != os.path.realpath(cikti)
    parts = json.load(open(os.path.join(kaynak, "parts.json")))
    satir = {r["fma"]: r for r in parts if r["fma"] in hedef}
    assert satir.keys() == hedef.keys(), "parts.json'da yok: %s" % (hedef.keys() - satir.keys())
    assert all(r.get("body", "male") == "male" for r in satir.values())
    eski = {k: r["system"] for k, r in satir.items()}
    assert all(eski[k] != s for k, s in hedef.items()), "parça zaten hedef sistemde"

    dosya = {s: oku(os.path.join(kaynak, "models", s + ".glb")) for s in {*eski.values(), *hedef.values()}}
    for s, (j, _) in dosya.items():
        # kur() düğümleri yeniden yazar: dönüşümlü ya da iç içe düğüm varsa bilgi kaybolurdu.
        assert [n for n in j["nodes"]] == [{"mesh": i, "name": m["name"]} for i, m in enumerate(j["meshes"])], s
    once = {s: ozet(*jv) for s, jv in dosya.items()}

    os.makedirs(cikti, exist_ok=True)
    for s, (j, v) in dosya.items():
        liste = [(j, v, m, None) for m in j["meshes"] if hedef.get(m["name"], s) == s]
        buyuk = max(j["meshes"], key=lambda m: sum(j["accessors"][p["attributes"]["POSITION"]]["count"] for p in m["primitives"]))
        for k, h in hedef.items():
            if h == s:
                kj, kv = dosya[eski[k]]
                liste.append((kj, kv, next(m for m in kj["meshes"] if m["name"] == k), buyuk["primitives"][0]["material"]))
        yaz(os.path.join(cikti, s + ".glb"), *kur(j, v, liste))
    for k, h in hedef.items():
        satir[k]["system"] = h
    with open(os.path.join(cikti, "parts.json"), "w") as f:
        json.dump(parts, f, ensure_ascii=False, separators=(",", ":"))

    # Denetim: diskteki sonuç, kaynaktaki parçaların yalnız yeri değişmiş hâli mi?
    for s in dosya:
        beklenen = {m: o for m, o in once[s].items() if hedef.get(m, s) == s}
        beklenen.update({k: once[eski[k]][k] for k, h in hedef.items() if h == s})
        j, v = oku(os.path.join(cikti, s + ".glb"))
        simdi = ozet(j, v)
        assert simdi == beklenen, s
        kose = sum(pr[0][1] for m in simdi.values() for pr in m)
        print(f"{s}: {len(once[s])} -> {len(simdi)} parça, {kose} köşe, baytlar aynı")
    a = {r["fma"]: r for r in json.load(open(os.path.join(kaynak, "parts.json")))}
    b = {r["fma"]: r for r in json.load(open(os.path.join(cikti, "parts.json")))}
    assert a.keys() == b.keys()
    fark = {k for k in a if a[k] != b[k]}
    assert fark == hedef.keys() and all({**b[k], "system": eski[k]} == a[k] for k in fark)
    print("parts.json: yalnız system alanı değişti:", ", ".join(sorted(fark)))


if __name__ == "__main__":
    main()
