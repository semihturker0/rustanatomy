"""Daha fit kadın bedeni (25 Ara 2026, isteğe bağlı aday): deri, altındaki kas/kemiğe doğru inceltilir (deri altı yağ azalır).
  python fit.py <assets> <kadin yeni.npz> <çıktı.npz> [oran=0.35] [taban mm=5]
Yalnız deri değişir; kas, kemik ve organ yerinde. Yüz/baş, boyun üstü, eller, ayaklar ve meme çevresi dışarıda. Gerçek kadının ölçüsü DEĞİLDİR.
"""
import os, sys  # noqa: E401
import numpy as np
from scipy.sparse import coo_matrix, diags
from scipy.spatial import cKDTree
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from carpisma_glb import glb  # noqa: E402
assets, girdi, cikti = sys.argv[1:4]
oran = float(sys.argv[4]) if len(sys.argv) > 4 else 0.35
taban = float(sys.argv[5]) if len(sys.argv) > 5 else 5.0
N = dict(np.load(girdi))
kok = os.path.join(assets, "models/female")
ad = {s: [k for k, _, _ in glb(os.path.join(kok, s + ".glb"))] for s in ("skeletal", "muscular", "integumentary", "reproductive")}
ds = ad["integumentary"].index("HRA:VH_F_skin")
F = [t for _, _, t in glb(os.path.join(kok, "integumentary.glb"))][ds]
P = N[f"integumentary/{ds}"].astype(float) * 1000
ic = np.concatenate([N[k] for k in N if k.split("/")[0] != "integumentary"]) * 1000
ic = ic[np.random.default_rng(0).permutation(len(ic))[:1_200_000]]
d, j = cKDTree(ic).query(P, workers=-1)
yon = (ic[j] - P) / np.maximum(d, 1e-6)[:, None]
n = len(P)
fn = np.cross(P[F[:, 1]] - P[F[:, 0]], P[F[:, 2]] - P[F[:, 0]])
nr = np.stack([sum(np.bincount(F[:, k], fn[:, c], n) for k in range(3)) for c in range(3)], 1)
nr /= np.maximum(np.linalg.norm(nr, axis=1, keepdims=True), 1e-9)
if (nr * yon).sum(1).mean() > 0:
    nr = -nr  # dışa
hedef = np.maximum(0, d - (taban + oran * np.maximum(0, d - taban)))
hedef = np.where(d > taban, hedef, 0)
# dışlananlar: anahtar yapıların yakını yumuşak geçişle
ks = {k: N[f"skeletal/{i}"] * 1000 for i, k in enumerate(ad["skeletal"])}
y = P[:, 1]
kafa = max(v[:, 1].max() for v in ks.values())
W = np.clip((kafa - 230 - y) / 50, 0, 1)  # baş ve boyun
W *= np.clip((y - (P[:, 1].min() + 110)) / 50, 0, 1)  # ayak
el = [v for k, v in ks.items() if any(x in k.upper() for x in ("METACARP", "PHALAN", "CARPAL", "HAND")) and v[:, 1].mean() > P[:, 1].min() + 300]
print("el kemiği", len(el))
if el:
    W *= np.clip((cKDTree(np.concatenate(el)).query(P, workers=-1)[0] - 35) / 40, 0, 1)
mem = np.concatenate([N[f"reproductive/{i}"] for i, k in enumerate(ad["reproductive"]) if any(x in k for x in ("fat_", "nipple", "areola", "lactif", "mammary"))]) * 1000
W *= np.clip((cKDTree(mem).query(P, workers=-1)[0] - 12) / 45, 0, 1)
h = hedef * W
e = np.concatenate([F[:, [0, 1]], F[:, [1, 2]], F[:, [2, 0]]])
_, inv = np.unique(np.round(P * 50).astype(np.int64), axis=0, return_inverse=True)
inv = inv.ravel(); m = inv.max() + 1
A = coo_matrix((np.ones(len(e) * 2), (np.r_[inv[e[:, 0]], inv[e[:, 1]]], np.r_[inv[e[:, 1]], inv[e[:, 0]]])), (m, m)).tocsr(); A.data[:] = 1
A = diags(1 / np.maximum(np.asarray(A.sum(1)).ravel(), 1)) @ A
g = np.bincount(inv, h, m) / np.bincount(inv, minlength=m)
nn = np.stack([np.bincount(inv, nr[:, c], m) for c in range(3)], 1)
for _ in range(120):
    g = 0.5 * g + 0.5 * (A @ g); nn = 0.5 * nn + 0.5 * (A @ nn)
nn /= np.maximum(np.linalg.norm(nn, axis=1, keepdims=True), 1e-9)
# sınır (alttaki yapıya 3 mm pay) keskin uygulanınca pütür yapıyordu: önce komşulukta en küçüğe indir, sonra birlikte yumuşat
cap = np.full(m, 1e9); np.minimum.at(cap, inv, np.maximum(0, d - 3.0))
ii, jj = coo_matrix(A).row, coo_matrix(A).col
for _ in range(14):
    c2 = cap.copy(); np.minimum.at(c2, ii, cap[jj]); cap = c2
g = np.minimum(g, cap)
for _ in range(60):
    g = 0.5 * g + 0.5 * (A @ g)
g = g[inv]
Q = P - nn[inv] * g[:, None]
d2 = cKDTree(ic).query(Q, workers=-1)[0]
vol = lambda X: abs(np.einsum("ij,ij->i", X[F[:, 0]], np.cross(X[F[:, 1]], X[F[:, 2]])).sum() / 6e6)  # noqa: E731
print(f"deri-iç uzaklık ortanca {np.median(d):.1f} -> {np.median(d2):.1f} mm, en az {d2.min():.2f}; çekilme ort {g.mean():.1f} en çok {g.max():.1f} mm; hacim {vol(P):.1f} -> {vol(Q):.1f} L")
kay = cKDTree(P)
for i, k in enumerate(ad["integumentary"]):  # deri altı yağ örnekleri deriyle birlikte çekilir
    if i != ds:
        v = N[f"integumentary/{i}"].astype(float) * 1000
        dd, q = kay.query(v, k=24)
        w = 1 / (dd + 5); w /= w.sum(1, keepdims=True)
        N[f"integumentary/{i}"] = ((v + ((Q - P)[q] * w[..., None]).sum(1)) / 1000).astype(np.float32)
N[f"integumentary/{ds}"] = (Q / 1000).astype(np.float32)
np.savez(cikti, **N)
