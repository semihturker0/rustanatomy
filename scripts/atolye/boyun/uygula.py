"""Boyun etiketlerini (etiket.npy) bir nlm klasörünün labels.bin'ine işler; istenen kasların doğrudan yüzeyini (STL, NLM mm) yazar.
Kullanım: uygula.py <nlm klasörü> [--kaslar SCM,LS] [--yuzey FMA,FMA,...]
--kaslar: yalnız bu kodların etiketi yazılır (ötekiler tabandaki gibi kalır); yeni etiket kümenin öbür kaslarının eski vokselini alabilir.
Yalnız bu kümenin (ortak.KAS) vokselleri ve sahipsiz (0) vokseller değişir: kümenin eski etiketleri silinir, yeni etiket yalnız
boş ya da kümeye ait voksele yazılır. Izgara: etiket vokseli (x, y) = tam kesit pikseli (3x+1, 3y+1)."""
import numpy as np,struct,sys,os
from scipy import ndimage as nd, sparse
from skimage import measure
from ortak import *
D=sys.argv[1]; YZ=set(sys.argv[sys.argv.index('--yuzey')+1].replace('FMA','').split(',')) if '--yuzey' in sys.argv else set()
b=open(D+'/labels.bin','rb').read(); v,w,h,nz,bn,n0,L=struct.unpack_from('<7I',b,4); o=32; K=[]
for _ in range(L): n,=struct.unpack_from('<I',b,o); K.append(b[o+4:o+4+n].decode()); o+=4+n
A=np.frombuffer(b,'<u2',offset=o).reshape(nz,h,w).copy(); del b
def key(f):
    for i,k in enumerate(K):
        if k.endswith('FMA%d'%f): return i+1
    K.append('MALE:FMA%d'%f); return len(K)
E=np.load(S+'etiket.npy',mmap_mode='r')
SEC=set(sys.argv[sys.argv.index('--kaslar')+1].split(',')) if '--kaslar' in sys.argv else set(KOD)
tum={l:key(fma(l)) for l in range(1,2*len(KAS)+1)}; benim=np.zeros(len(K)+1,bool); benim[list(tum.values())]=True
kid={l:i for l,i in tum.items() if KAS[(l-1)//2][0] in SEC}; sec=np.zeros(len(K)+1,bool); sec[list(kid.values())]=True
once={l:int((A==i).sum()) for l,i in kid.items()}
A[sec[A]]=0
lut=np.zeros(256,'<u2'); lut[list(kid)]=list(kid.values())
ix=np.arange(w)*3+1-X0; iy=np.arange(h)*3+1-Y0; sx=(ix>=0)&(ix<X1-X0); sy=(iy>=0)&(iy<Y1-Y0); I=np.ix_(np.nonzero(sy)[0],np.nonzero(sx)[0])
for n in range(N0,N1+1):
    s=lut[np.asarray(E[n-N0])[np.ix_(iy[sy],ix[sx])]]; u=A[n-n0][I]; q=(s>0)&((u==0)|benim[u]); u[q]=s[q]; A[n-n0][I]=u
def yuzey(m,f):
    lb,c=nd.label(m); s=np.bincount(lb.ravel()); s[0]=0; m=np.isin(lb,np.nonzero(s>.1*s.max())[0])
    z,y,x=[(t.min(),t.max()+1) for t in np.nonzero(m)]
    c=np.pad(m[z[0]:z[1],y[0]:y[1],x[0]:x[1]],8).astype('f4'); g=nd.gaussian_filter(c,(1.6,3,3)); p,t,_,_=measure.marching_cubes(g[:,::2,::2],.42,spacing=(1,2,2)); p-=8
    N=len(p); e=np.r_[t[:,[0,1]],t[:,[1,2]],t[:,[2,0]]]; M=sparse.coo_matrix((np.ones(2*len(e)),(np.r_[e[:,0],e[:,1]],np.r_[e[:,1],e[:,0]])),(N,N)).tocsr(); M.data[:]=1; dg=np.asarray(M.sum(1)).ravel()
    p=np.c_[(p[:,2]+x[0]+X0+.5)*.33,(p[:,1]+y[0]+Y0+.5)*.33,p[:,0]+z[0]+N0]
    for _ in range(12):
        for l in(.5,-.53): p=p+l*((M@p)/dg[:,None]-p)
    T=p[t]; vol=np.einsum('ij,ij->i',T[:,0],np.cross(T[:,1],T[:,2])).sum()/6
    r=np.zeros(len(t),dtype=np.dtype([('n','<f4',3),('v','<f4',(3,3)),('a','<u2')])); r['v']=T if vol<0 else T[:,::-1]
    q=D+'/nlm-yuzey'; os.makedirs(q,exist_ok=True); open(f'{q}/FMA{f}.stl','wb').write(b'\0'*80+len(t).to_bytes(4,'little')+r.tobytes())
    return abs(vol)*1.0138**3/1000
vx=(0.33*3*1.01376)**2*1.01376/1000
for l,i in kid.items():
    f=fma(l); y=''
    if str(f) in YZ: y=' yüzey %.1f cm3'%yuzey(np.asarray(E)==l,f)
    print(KAS[(l-1)//2][0]+'RL'[(l-1)%2],f,'etiket %.1f -> %.1f cm3'%(once[l]*vx,(A==i).sum()*vx)+y)
with open(D+'/labels.bin.yeni','wb') as f:
    f.write(b'RAML'+struct.pack('<7I',v,w,h,nz,bn,n0,len(K)))
    for q in K: e=q.encode(); f.write(struct.pack('<I',len(e))+e)
    f.write(A.astype('<u2').tobytes())
os.replace(D+'/labels.bin.yeni',D+'/labels.bin')
