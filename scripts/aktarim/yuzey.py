"""yuzey.c sarmalayıcısı: gerçek (ızgarasız) en yakın yüzey uzaklığı, içeri/dışarı, kendi kendini kesme. İlk çağrıda gcc ile derlenir."""
import ctypes, os, subprocess, tempfile  # noqa: E401
import numpy as np

_K = os.path.join(os.path.dirname(os.path.abspath(__file__)), "yuzey.c")
_S = os.path.join(tempfile.gettempdir(), f"yuzey-{os.getuid()}-{int(os.path.getmtime(_K))}.so")
if not os.path.exists(_S):
    subprocess.run(["gcc", "-O3", "-march=native", "-fopenmp", "-shared", "-fPIC", "-o", _S + ".t", _K, "-lm"], check=True)
    os.replace(_S + ".t", _S)
os.environ.setdefault("OMP_NUM_THREADS", "6")
os.environ.setdefault("OMP_WAIT_POLICY", "passive")
_L = ctypes.CDLL(_S)
_p = lambda a: a.ctypes.data_as(ctypes.c_void_p)  # noqa: E731
_L.agac.restype = ctypes.c_void_p
_L.kesisme.restype = ctypes.c_long
YON = np.array([0.5773, 0.1931, 0.7934])


class Yuzey:
    """V: (n,3) mm, F: (m,3) kapalı ağ."""

    def __init__(self, V, F):
        self.V, self.F = np.ascontiguousarray(V, np.float64), np.ascontiguousarray(F, np.int32)
        self.h = ctypes.c_void_p(_L.agac(_p(self.V), _p(self.F), len(self.F)))

    def __del__(self):
        if getattr(self, "h", None):
            _L.birak(self.h)

    def yakin(self, Q):
        """uzaklık, üçgen, en yakın nokta, barisentrik (3)"""
        Q = np.ascontiguousarray(Q, np.float64)
        n = len(Q)
        D, T, B = np.empty(n), np.empty(n, np.int32), np.empty((n, 2))
        _L.yakin(self.h, _p(Q), ctypes.c_long(n), _p(D), _p(T), _p(B))
        b = np.c_[1 - B.sum(1), B]
        return D, T, (self.V[self.F[T]] * b[..., None]).sum(1), b

    def isin(self, Q, yon, ilk=False):
        Q, Y = np.ascontiguousarray(Q, np.float64), np.ascontiguousarray(yon, np.float64)
        n = len(Q)
        S = np.empty(n, np.int32)
        d, t = (np.empty(n), np.empty(n, np.int32)) if ilk else (None, None)
        _L.isin(self.h, _p(Q), _p(Y), int(Y.ndim == 1), ctypes.c_long(n), _p(S), _p(d) if ilk else None, _p(t) if ilk else None)
        return (S, d, t) if ilk else S

    def icte(self, Q):
        """sarım sayısı != 0; üç yönün çoğunluğu (ışın kenardan geçerse tek yön yanılabilir)"""
        a = self.isin(Q, YON) != 0
        b = self.isin(Q, -YON[[1, 2, 0]]) != 0
        f = a != b
        if f.any():
            a[f] = self.isin(np.asarray(Q)[f], YON[[2, 0, 1]] * [1, -1, 1]) != 0
        return a

    def isaretli(self, Q):
        """+ içeride, mm"""
        D, *_ = self.yakin(Q)
        return np.where(self.icte(Q), D, -D)

    def kesisen(self):
        m = np.zeros(len(self.F), np.int32)
        return int(_L.kesisme(self.h, _p(m))), m.astype(bool)


def ornekle(V, F, aralik):
    """Üçgen içleri dahil, yaklaşık `aralik` mm sıklıkta nokta: en uzun kenar 1,6 x `aralik`tan kısa olana dek ortadan bölünür; her parçanın merkezi alınır
    (ince uzun üçgende sayı patlamaz). Döner: noktalar, üçgen numarası."""
    A, no = V[F].astype(np.float64), np.arange(len(F))
    P, T = [], []
    while len(A):
        L = np.stack([((A[:, (i + 1) % 3] - A[:, i]) ** 2).sum(1) for i in range(3)], 1)
        e = L.argmax(1)
        b = L.max(1) > (1.6 * aralik) ** 2  # parça alanı ~aralik²
        P.append(A[~b].mean(1)); T.append(no[~b])  # noqa: E702
        A, e, no = A[b], e[b], no[b]
        r = np.arange(len(A))
        a, c, d = A[r, e], A[r, (e + 1) % 3], A[r, (e + 2) % 3]
        o = (a + c) / 2

        A = np.concatenate([np.stack([a, o, d], 1), np.stack([o, c, d], 1)])
        no = np.r_[no, no]
    return np.concatenate(P), np.concatenate(T)


def dis_duvar(V, F):
    """Derinin DIŞ duvarının üçgenleri. Erkek derisi (FMA7163) 2 mm kalınlıkta kapalı bir kabuktur: dış + iç duvar tek ağ. Kadınınki tek duvar.
    Ölçüt: üçgenin dışına atılan 96 ışından kaçı hiçbir yere çarpmadan çıkar; sonra ağ üstünde komşu çoğunluğu."""
    from scipy.sparse import coo_matrix, diags
    S = Yuzey(V, F)
    fn = np.cross(V[F[:, 1]] - V[F[:, 0]], V[F[:, 2]] - V[F[:, 0]])
    ar = np.linalg.norm(fn, axis=1)
    fn /= np.maximum(ar, 1e-12)[:, None]
    c = V[F].mean(1) + fn * 0.02
    k = np.arange(96) + 0.5
    z = 1 - 2 * k / 96
    f = np.pi * (1 + 5 ** 0.5) * k
    Y = np.c_[np.sqrt(1 - z * z) * np.cos(f), np.sqrt(1 - z * z) * np.sin(f), z]
    kac = np.zeros(len(F))
    for y in Y:
        q = np.nonzero(fn @ y > 0.05)[0]
        _, d, _ = S.isin(c[q], y, True)
        kac[q] += d > 1e299
    e = np.sort(np.concatenate([F[:, [0, 1]], F[:, [1, 2]], F[:, [2, 0]]]), 1)
    o = np.lexsort((e[:, 1], e[:, 0]))
    t = np.tile(np.arange(len(F)), 3)[o]
    es = (e[o][1:] == e[o][:-1]).all(1)
    a, b = t[:-1][es], t[1:][es]
    A = coo_matrix((np.ones(2 * len(a)), (np.r_[a, b], np.r_[b, a])), (len(F),) * 2).tocsr()
    A = diags(1 / np.maximum(np.asarray(A.sum(1)).ravel(), 1)) @ A
    x = np.where(kac >= 3, 1.0, np.where(kac == 0, -1.0, 0.2))
    y = x.copy()
    for _ in range(60):
        y = 0.6 * (A @ y) + 0.4 * x
    m = y > 0
    from scipy.sparse.csgraph import connected_components
    for _ in range(4):  # göz/kulak deliğinden ışık alan iç duvar adacıkları: en büyük dış ve en büyük iç bölge dışındaki her ada çevresine katılır
        k = m[a] == m[b]
        n, l = connected_components(coo_matrix((np.ones(k.sum()), (a[k], b[k])), (len(F),) * 2), directed=False)
        al = np.bincount(l, ar)
        kucuk = al[l] < 0.1 * al.max()
        if not kucuk.any():
            break
        m[kucuk] = ~m[kucuk]
    return m, kac
