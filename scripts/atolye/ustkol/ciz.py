"""Kesit üstünde etiket bindirmesi. ciz.py R|L <çıktı.png> n,n,... x0 y0 genişlik yükseklik büyütme sütun [--ham]
--ham: etiketsiz kesit (tohum okumak için; yalnız hacim.py yeter). Izgara tam kesit pikselidir."""
import numpy as np,sys,os,colorsys
from PIL import Image,ImageDraw
from skimage import segmentation
from scipy import ndimage as nd
from ortak import *
HAM='--ham' in sys.argv; os.makedirs(S+'cizim',exist_ok=True)
k=sys.argv[1]; N=[int(v) for v in sys.argv[3].split(',')]; a0,b0,w,h,z,c=[int(v) for v in sys.argv[4:10]]
x0,x1,y0,y1=tohumlar(k).KUTU; X0=X0[k]
pal=np.array([(0,0,0)]+[tuple(int(255*v) for v in colorsys.hsv_to_rgb((i*.382)%1,.8,1)) for i in range(13)],'u1'); pal[13]=(130,130,130)
V=np.load(S+f'hacim-{k}.npy',mmap_mode='r'); O=None if HAM else np.load(S+f'etiket-{k}.npy',mmap_mode='r'); I=[]
for n in N:
    a=np.clip(V[n-1230,b0-60:b0-60+h,a0-X0:a0-X0+w]/255*1.15,0,1)**.6*255; f=np.zeros((1300,2100),'u1')
    if not HAM: f[y0:y1,x0:x1]=O[n-1230]
    o=np.kron(f[b0:b0+h,a0:a0+w],np.ones((z,z),'u1'))
    a=np.asarray(Image.fromarray(a.astype('u1')).resize((w*z,h*z),3)).astype('f4').copy(); a[o>0]=a[o>0]*.78+pal[o[o>0]]*.22
    e=segmentation.find_boundaries(o,mode='inner')&(o>0); a[e]=pal[o[e]]
    im=Image.fromarray(a.astype('u1')); d=ImageDraw.Draw(im)
    for t in range((-a0)%50,w,50): d.text((t*z+2,0),str(a0+t),fill=(255,255,0)); [d.point((t*z,j),fill=(0,255,0)) for j in range(0,h*z,6)]
    for t in range((-b0)%50,h,50): d.text((2,t*z),str(b0+t),fill=(255,255,0)); [d.point((j,t*z),fill=(0,255,0)) for j in range(0,w*z,6)]
    for l in np.unique(o)[1:]:
        lb,_=nd.label(o==l); q=np.bincount(lb.ravel()); q[0]=0; y,x=np.nonzero(lb==q.argmax()); d.text((x.mean()-8,y.mean()-5),AD[l-1],fill=(255,255,255))
    d.text((w*z-40,h*z-14),str(n),fill=(255,255,255)); I.append(np.asarray(im))
while len(I)%c: I.append(np.zeros_like(I[0]))
Image.fromarray(np.vstack([np.hstack(I[i:i+c]) for i in range(0,len(I),c)])).save(S+'cizim/'+sys.argv[2])
