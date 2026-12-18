"""Etiketi kas renkli, etiketsiz kenar piksellerine en çok `it` adım büyüt (kısmi hacim: yeşil < esik)."""
import numpy as np
from scipy import ndimage as nd
def buyut(L,C,it=4,esik=90,izin=None):
    L=L.copy(); kas=(C[...,1].astype(int)<esik)&(C[...,0].astype(int)>C[...,2].astype(int))
    for _ in range(it):
        g=nd.grey_dilation(L,footprint=np.array([[0,1,0],[1,1,1],[0,1,0]]))
        # komşuda iki farklı etiket varsa en büyüğü değil, en sık olanı: basitlik için yalnız tek etiketli komşuluk
        h=-nd.grey_dilation(-np.where(L>0,L,255).astype(np.int32),footprint=np.array([[0,1,0],[1,1,1],[0,1,0]]))
        m=(L==0)&kas&(g>0)&(g==h)
        if izin is not None: m&=np.isin(g,izin)
        if not m.any(): break
        L[m]=g[m]
    return L
