"""Sistemler arası çakışma (25 Ara 2026), yayın .glb'lerinden; hiçbir şeyi değiştirmez.
  python olc_cift.py <models> <erkek|kadin> <çıktı.json> [--h 2.0]
Her sistemin kapalı parçaları doldurulur (3B); A sistemindeki parçanın köşesi B sisteminin dolu hacminde 1,5 mm'den derindeyse sayılır.
Kapalı olmayan yüzeyler kabuk kalır, yani çakışma eksik sayılabilir. Aynı bölgede doğal iç içe yapılar (akciğer-bronş, beyin-ventrikül) da görünür.
"""
import argparse, json, os, sys, time  # noqa: E401
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
_a = sys.argv; sys.argv = ["x"]  # noqa: E702
import importlib.util  # noqa: E402
sp = importlib.util.spec_from_file_location("olc_tum", os.path.join(os.path.dirname(os.path.abspath(__file__)), "olc_tum.py"))
src = open(sp.origin, encoding="utf-8").read().rsplit("\nmain()", 1)[0]
M = {"__file__": sp.origin, "__name__": "olc_tum"}
exec(compile(src, sp.origin, "exec"), M)
sys.argv = _a
ap = argparse.ArgumentParser(); ap.add_argument("models"); ap.add_argument("beden"); ap.add_argument("cikti"); ap.add_argument("--h", type=float, default=2.0)  # noqa: E702
o = ap.parse_args(); T0 = time.time()  # noqa: E702
kok = o.models if o.beden == "erkek" else os.path.join(o.models, "female")
terim = json.load(open(os.path.join(o.models, "..", "terms.json")))
ad = lambda k: (terim.get(k, {}).get("en") or {}).get("name", k)  # noqa: E731
S = [s for s in M["SIS"] if s != "integumentary"]
P = {s: M["glb"](os.path.join(kok, s + ".glb")) for s in S}
tum = np.concatenate([p for v in P.values() for _, p, _ in v])
iz = M["Izgara"](tum.min(0) - 0.01, tum.max(0) + 0.01, o.h / 1000)
T = np.zeros((len(S), len(S))); R = []  # noqa: E702
for j, b in enumerate(S):
    par = [(p, i) for k, p, i in P[b] if b != "skeletal" or not M["KEMIK_DEGIL"].search(ad(k) + " " + k)]
    ic, _ = iz.dolu(par, "3b")
    f = iz.sdf(ic)
    for a, sa in enumerate(S):
        if sa == b:
            continue
        n = t = 0
        for k, p, _ in P[sa]:
            d = iz.ornek(f, p); v = d > 1.5  # noqa: E702
            n += v.sum(); t += len(p)  # noqa: E702
            if v.mean() > 0.05:
                R.append((sa, k, ad(k), b, float(v.mean() * 100), float(d.max())))
        T[a, j] = n / t * 100
print(o.beden, "satırdaki sistemin köşelerinin % kaçı sütundaki sistemin içinde (>1,5 mm)")
print(" " * 15 + "".join(f"{s[:7]:>8}" for s in S))
for a, sa in enumerate(S):
    print(f"{sa:15s}" + "".join("       -" if a == j else f"{T[a, j]:8.1f}" for j in range(len(S))))
R.sort(key=lambda r: -r[5])
json.dump(R, open(o.cikti, "w"), ensure_ascii=False, indent=0)
gor = {}
print("\nçift başına en derin 3:")
for r in R:
    q = (r[0], r[3]); gor[q] = gor.get(q, 0) + 1  # noqa: E702
    if gor[q] <= 3 and r[0] != "muscular" and r[5] > 4:
        print(f"  {r[5]:5.1f} mm %{r[4]:5.1f} {r[0]} -> {r[3]}: {r[2]}")
print(f"[{time.time() - T0:.0f}s]")
