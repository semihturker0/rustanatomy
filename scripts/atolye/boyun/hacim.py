"""Boyun tam çözünürlüklü renk hacmi (a,b,c kesitlerinin ortalaması): hacim.npy (n, y, x, 3) uint8, kutu ortak.py'de."""
import numpy as np,os
from skimage import io
from concurrent.futures import ThreadPoolExecutor
from ortak import PNG as R,S,X0,X1,Y0,Y1,N0,N1
os.makedirs(S,exist_ok=True)
V=np.lib.format.open_memmap(S+'hacim.npy','w+','u1',(N1-N0+1,Y1-Y0,X1-X0,3)); bos=[]
def oku(n):
    L=[]
    for s in 'abc':
        for r in('head','thorax','abdomen'):
            f=R+f'{r}/avf{n}{s}.png'
            if os.path.exists(f) and os.path.getsize(f)>50000: L.append(io.imread(f)[Y0:Y1,X0:X1,:3].astype('f4')); break
    if not L: bos.append(n); return
    V[n-N0]=np.mean(L,0).round()
with ThreadPoolExecutor(3) as e: list(e.map(oku,range(N0,N1+1)))
V.flush(); print('boş',sorted(bos))
