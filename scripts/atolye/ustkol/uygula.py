"""Üst kol/omuz etiketlerini var olan labels.bin'e işler, yüzeyleri (STL, NLM mm) yazar.
Kullanım: uygula.py <nlm klasörü> [--yuzey-yok] [--yem]
  <nlm klasörü>: labels.bin ve nlm-yuzey/ (yalnız bu betiğin kendi FMA dosyaları yazılır, öbürlerine dokunulmaz).
  Ön kol etiketleri ezilmez: doluysa ve sahibi ONKOL listesindeyse (sağ n>=1522, sol n>=1502) voksel olduğu gibi kalır.
  --yem: kasın labels.bin etiketini 12 kesitlik parçaya indirir (şablon uydurma reddedilsin, hat doğrudan yüzeyi koysun; yalnız kıyas için).
Girdi: teslim.py çıktıları (teslim/ustkol_{R,L}.npy ve json)."""
import numpy as np,struct,sys,os,json
from scipy import ndimage as nd, sparse
from skimage import measure
from ortak import S
B=S+'teslim'; D=sys.argv[1]; YEM='--yem' in sys.argv
# ezilmeyecek ön kol kasları (sağ, sol): dirsek ve tendon paketleri
ONKOL={str(f) for f in (37705,37706,38454,38455,38460,38461,38463,38464,38470,38471,38479,38480,38482,38484,38486,38487,38495,38496,38498,38499,38501,38502,38504,38505,38507,38508,38513,38514,38516,38517,38522,38523,38560,38561,38619,38620)}
KORU={'R':1522,'L':1502}  # ön kol bölütlemesinin başladığı kesit; üstündeki ön kol etiketleri eski atlas bölmesinden, korunmaz
b=open(D+'/labels.bin','rb').read(); hd=list(struct.unpack_from('<7I',b,4)); v,w,h,nz,bn,n0,L=hd; o=32; K=[]
for _ in range(L): n,=struct.unpack_from('<I',b,o); K.append(b[o+4:o+4+n].decode()); o+=4+n
A=np.frombuffer(b,'<u2',offset=o).reshape(nz,h,w).copy(); del b
fma=lambda k:k.split('FMA')[-1]
def key(f):
    for i,k in enumerate(K):
        if k.startswith(('MALE:','NLM:','')) and k.endswith('FMA'+f): return i+1
    K.append('MALE:FMA'+f); print('eklendi',K[-1]); return len(K)
def yuzey(m,org,f):
    lb,c=nd.label(m); s=np.bincount(lb.ravel()); s[0]=0; m=np.isin(lb,np.nonzero(s>.1*s.max())[0])
    z,y,x=[(t.min(),t.max()+1) for t in np.nonzero(m)]
    c=np.pad(m[z[0]:z[1],y[0]:y[1],x[0]:x[1]],8).astype('f4'); g=nd.gaussian_filter(c,(1.6,3,3)); p,t,_,_=measure.marching_cubes(g[:,::2,::2],.42,spacing=(1,2,2)); p-=8
    N=len(p); e=np.r_[t[:,[0,1]],t[:,[1,2]],t[:,[2,0]]]; M=sparse.coo_matrix((np.ones(2*len(e)),(np.r_[e[:,0],e[:,1]],np.r_[e[:,1],e[:,0]])),(N,N)).tocsr(); M.data[:]=1; dg=np.asarray(M.sum(1)).ravel()
    p=np.c_[(p[:,2]+x[0]+org[0]+.5)*.33,(p[:,1]+y[0]+org[1]+.5)*.33,p[:,0]+z[0]+org[2]]
    for _ in range(12):
        for l in(.5,-.53): p=p+l*((M@p)/dg[:,None]-p)
    T=p[t]; vol=np.einsum('ij,ij->i',T[:,0],np.cross(T[:,1],T[:,2])).sum()/6
    r=np.zeros(len(t),dtype=np.dtype([('n','<f4',3),('v','<f4',(3,3)),('a','<u2')])); r['v']=T if vol<0 else T[:,::-1]  # (x,y,n) sol elli
    q=D+'/nlm-yuzey'; os.makedirs(q,exist_ok=True); open(f'{q}/FMA{f}.stl','wb').write(b'\0'*80+len(t).to_bytes(4,'little')+r.tobytes())
    return abs(vol)*1.0138**3/1000,len(t)
for k in 'RL':
    J=json.load(open(f'{B}/ustkol_{k}.json')); O=np.load(f'{B}/ustkol_{k}.npy',mmap_mode='r'); ox,oy,on=J['koken']; G={int(l):q['fma'] for l,q in J['etiketler'].items() if q['yuzey']}
    kid={l:key(f) for l,f in G.items()}; kor=np.array([0]+[fma(q) in ONKOL for q in K]+[0],bool)
    for i in kid.values(): A[A==i]=0
    ix=np.arange(w)*3+1-ox; iy=np.arange(h)*3+1-oy; sx=(ix>=0)&(ix<O.shape[2]); sy=(iy>=0)&(iy<O.shape[1]); cak={}
    for j in range(len(O)):
        s=np.asarray(O[j])[np.ix_(iy[sy],ix[sx])]
        if not s.any() or not 0<=j+on-n0<nz: continue
        I=np.ix_(np.nonzero(sy)[0],np.nonzero(sx)[0]); u=A[j+on-n0][I]
        for l,i in kid.items():
            q=s==l; d=q&kor[u]&(j+on>=KORU[k]); cak[l]=cak.get(l,0)+int(d.sum()); u[q&~d]=i
        A[j+on-n0][I]=u
    for l,f in G.items():
        c=int((A==kid[l]).sum()); r=(0,0) if '--yuzey-yok' in sys.argv else yuzey(np.asarray(O)==l,(ox,oy,on),f)
        print(k,J['etiketler'][str(l)]['ad'],f,'voksel',c,'ön kola bırakılan',cak.get(l,0),'yüzey %.1f cm3 %d üçgen'%r)
        if YEM:
            z=np.nonzero((A==kid[l]).any((1,2)))[0]; m=int(np.median(z)); q=A==kid[l]; q[m-6:m+6]=False; A[q]=0
with open(D+'/labels.bin.yeni','wb') as f:
    f.write(b'RAML'+struct.pack('<7I',v,w,h,nz,bn,n0,len(K)))
    for q in K: e=q.encode(); f.write(struct.pack('<I',len(e))+e)
    f.write(A.astype('<u2').tobytes())
os.replace(D+'/labels.bin.yeni',D+'/labels.bin')
