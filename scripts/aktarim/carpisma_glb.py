"""carpisma.py ile aynı .glb okuyucu; torch gerektirmez."""
import json
import struct

import numpy as np

TIP = {5121: np.uint8, 5123: np.uint16, 5125: np.uint32, 5126: np.float32}


def glb(p):
    b = open(p, "rb").read()
    n = struct.unpack("<I", b[12:16])[0]
    j = json.loads(b[20:20 + n])
    v = b[28 + n:]

    def al(i):
        a = j["accessors"][i]
        w = j["bufferViews"][a["bufferView"]]
        k = 3 if a["type"] == "VEC3" else 1
        return np.frombuffer(v, TIP[a["componentType"]], a["count"] * k, w.get("byteOffset", 0) + a.get("byteOffset", 0)).reshape(-1, k)

    for m in j["meshes"]:
        P, I, o = [], [], 0
        for pr in m["primitives"]:
            q = al(pr["attributes"]["POSITION"]).astype(np.float32)
            P.append(q)
            I.append(al(pr["indices"]).astype(np.int64).reshape(-1, 3) + o)
            o += len(q)
        yield m.get("name", "?"), np.concatenate(P), np.concatenate(I)
