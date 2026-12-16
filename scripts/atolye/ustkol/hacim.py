"""Üst kol + omuz tam çözünürlüklü renk hacimleri (a,b,c kesitlerinin ortalaması): hacim-{R,L}.npy; n 1230..1549, y 60..860."""
import numpy as np,os
from skimage import io
from concurrent.futures import ThreadPoolExecutor
from ortak import PNG as R,S
os.makedirs(S,exist_ok=True)
N0,N1,Y0,Y1=1230,1550,60,860; X={'R':(190,850),'L':(1300,1990)}
V={k:np.zeros((N1-N0,Y1-Y0,b-a,3),'u1') for k,(a,b) in X.items()}; bos=[]
def oku(n):
    L=[]
    for s in 'abc':
        for r in('thorax','abdomen','head'):
            f=R+f'{r}/avf{n}{s}.png'
            if os.path.exists(f) and os.path.getsize(f)>50000: L.append(io.imread(f)[...,:3].astype('f4')); break
    if not L: bos.append(n); return
    m=np.mean(L,0)
    for k,(a,b) in X.items(): V[k][n-N0]=m[Y0:Y1,a:b].round()
    if len(L)<3: print(n,len(L))
with ThreadPoolExecutor(3) as e: list(e.map(oku,range(N0,N1)))
print('boş',sorted(bos))
for k in V: np.save(S+f'hacim-{k}.npy',V[k])
