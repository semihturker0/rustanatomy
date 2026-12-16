"""Kesitlerden renk hacimleri (u1; n,y,x,renk). a,b,c kesitlerinin ortalaması, tam çözünürlük, y 130'dan:
on.npy, onsol.npy: n 1500..1745 · ust.npy, ustsol.npy: n 1400..1529 · kol.npy: yalnız a kesiti, yarım çözünürlük, n 1380..1830 (sağ; maske için)."""
import numpy as np
from skimage import io
from ortak import *
os.makedirs(S,exist_ok=True)
def img(n,s='a'):
    for r in('thorax','abdomen','head'):
        f=PNG+f'{r}/avf{n}{s}.png'
        if os.path.exists(f) and os.path.getsize(f)>50000: return io.imread(f)[...,:3].astype('f4')*np.float32(1/255)
def tam(N,y1,adlar):
    X=((200,720),(1300,1900)); V=[np.zeros((len(N),y1-130,b-a,3),'u1') for a,b in X]; bos=[]
    for i,n in enumerate(N):
        L=[a for a in (img(n,s) for s in 'abc') if a is not None]
        if not L: bos.append(n); continue
        for v,(a,b) in zip(V,X): v[i]=np.mean([t[130:y1,a:b] for t in L],0)*255
    for v,ad in zip(V,adlar): np.save(S+ad+'.npy',v)
    print(adlar,'boş',bos,flush=True)
tam(range(1500,1746),900,('on','onsol')); tam(range(1400,1530),690,('ust','ustsol'))
N=range(1380,1831); V=np.zeros((len(N),390,270,3),'u1')
for i,n in enumerate(N):
    a=img(n)
    if a is not None: V[i]=a[120:900,190:730].reshape(390,2,270,2,3).mean((1,3))*255
np.save(S+'kol.npy',V)
