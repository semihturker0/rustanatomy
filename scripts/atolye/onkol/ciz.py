"""Kesit üstünde etiket bindirmesi. ciz.py sag|sol <çıktı.png> dirsek|ilk|ham <n[:x0:y0]...>
ilk: onkol.py sonucu; ham: etiketsiz, tohum okumak için (yalnız hacim.py yeter). Izgara tam kesit pikselidir, pencere 300 piksel."""
import numpy as np,colorsys
from scipy import ndimage as nd
from skimage import io,segmentation
from PIL import Image,ImageDraw
from ortak import *
os.makedirs(S+'cizim',exist_ok=True); y_,out,et=sys.argv[1:4]; X0=KX[y_]; n0=KN[y_] if et=='ilk' else 1400; U=np.load(S+UST[y_]+'.npy',mmap_mode='r'); O=np.load(S+ON[y_]+'.npy',mmap_mode='r'); E=[] if et=='ham' else np.load(S+(ILK[y_] if et=='ilk' else 'dirsek_'+y_)+'.npy',mmap_mode='r')
pal=np.array([(0,0,0)]+[tuple(int(255*c) for c in colorsys.hsv_to_rgb((i*.382)%1,.75,1)) for i in range(len(AD))],'u1'); K={'sag':(250,230),'sol':(1560,230)}; I=[]
for a in sys.argv[4:]:
    n,*k=a.split(':'); n=int(n); x0,y0=map(int,k) if k else K[y_]; w=300; A=U[n-1400] if n<1530 else O[n-1500]
    b=np.zeros((w,w,3)); s=A[y0-130:y0-130+w,x0-X0:x0-X0+w]/255.; b[:s.shape[0],:s.shape[1]]=s; b=np.clip(b*1.1,0,1)**.6*255; z=3; b=np.kron(b,np.ones((z,z,1)))
    o=np.zeros((w,w),'u1')
    if 0<=n-n0<len(E): t=E[n-n0][y0-130:y0-130+w,x0-X0:x0-X0+w]; o[:t.shape[0],:t.shape[1]]=t
    oo=np.kron(o,np.ones((z,z),'u1')); e=segmentation.find_boundaries(oo,mode='inner')&(oo>0); m=oo>0; b[m]=b[m]*.8+pal[oo[m]]*.2; b[e]=pal[oo[e]]; im=Image.fromarray(b.astype('u1')); d=ImageDraw.Draw(im)
    for t in range(0,w,50): d.text((t*z+2,2),str(x0+t),fill=(255,255,0)); d.text((2,t*z+12),str(y0+t),fill=(255,255,0)); d.line([(t*z,0),(t*z,10)],fill=(0,255,0)); d.line([(0,t*z),(10,t*z)],fill=(0,255,0))
    for l in np.unique(o)[1:]:
        lb,c=nd.label(o==l)
        for j in range(1,c+1):
            y,x=np.nonzero(lb==j)
            if len(x)>60: i=np.argmin((x-x.mean())**2+(y-y.mean())**2); d.text((x[i]*z-9,y[i]*z-5),AD[l-1],fill=(255,255,255))
    d.text((w*z-40,w*z-20),str(n),fill=(255,255,255)); I.append(np.asarray(im))
h=(len(I)+1)//2 if len(I)>3 else len(I); R=[np.hstack(I[i:i+h]) for i in range(0,len(I),h)]; io.imsave(S+'cizim/'+out,np.vstack(R))
