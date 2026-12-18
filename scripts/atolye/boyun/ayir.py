"""ayir.py: boyun kaslarını kesitlerden ayırır -> etiket.npy (n, y, x) tam çözünürlük, etiket ortak.py'deki sırayla.
Yöntem (ustkol/ayir.py ile aynı çekirdek): renk eşiğiyle kas maskesi, zar/yağ çizgileri (sato sırt süzgeci), 3B havza.
Tohumlar: (1) erkek atlasının (muscle-split-work/atlas-v6.bin, ön bilgi) kesitteki aşındırılmış çekirdeği, her kas ve her
komşu için; (2) labels.bin'deki başka kümelerin etiketleri (komşu, X); (3) elle okunan düzeltmeler tohum.py: EK (kas diski),
SIL (o kasın atlas tohumunu bir dairede ya da kesit aralığında siler). Bütün kaslar birlikte yarışır, kapı yok: dokusu sahipsiz kalmaz."""
import numpy as np,sys,struct,warnings; warnings.filterwarnings('ignore')
from scipy import ndimage as nd
from skimage import segmentation,filters,morphology
from ortak import *
import os
LABELS=sys.argv[1] if len(sys.argv)>1 else KOK+'data/raw/nlm-vhf/derived/labels.bin'
M=tohumlar(); T=M.T; SIL=getattr(M,'SIL',[])
# Elle tohumlu kodda atlas tohumu yalnız elle anahtar kesitlerin [ilk-10, son+10] aralığında kapalı; dışında atlas sürer.
ATLASSIZ={}
for n_,d_ in T.items():
    for k_ in d_:
        if k_!='X': a_,b_=ATLASSIZ.get(k_,(n_,n_)); ATLASSIZ[k_]=(min(a_,n_),max(b_,n_))
PAY_A=getattr(M,'ATLAS_PAY',10)
def elle_mi(kod,n): return kod in ATLASSIZ and ATLASSIZ[kod][0]-PAY_A<=n<=ATLASSIZ[kod][1]+PAY_A
V0=np.load(S+'hacim.npy',mmap_mode='r'); NN,H,W=V0.shape[:3]
am,ix=atlas_index(ATLAS)
MINE={f:etiket(k,'R' if j==0 else 'L') for k,*fs in KAS for j,f in enumerate(fs)}
# labels.bin: başka kümelerin etiketleri komşu tohumu
b=open(LABELS,'rb'); hd=struct.unpack('<4s7I',b.read(32)); _,_,lw,lh,lnz,lbn,ln0,LL=hd; K=[]
for _ in range(LL): n,=struct.unpack('<I',b.read(4)); K.append(b.read(n).decode())
LB=np.memmap(LABELS,dtype='<u2',mode='r',offset=b.tell(),shape=(lnz,lh,lw)); b.close()
yabanci=np.array([0]+[int(k.split('FMA')[-1]) not in MINE if 'FMA' in k else True for k in K],bool)
etk=set(int(k.split('FMA')[-1]) for i,k in enumerate(K) if 'FMA' in k)
def atlas_kesit(key,z):
    e=ix[key]; lo,dm=e['lo'],e['dim']
    if not lo[2]<=z<lo[2]+dm[2]: return None
    s=np.asarray(am[e['off']+(z-lo[2])*dm[0]*dm[1]:e['off']+(z-lo[2]+1)*dm[0]*dm[1]]).reshape(dm[1],dm[0])!=0
    return s,lo
gx=(np.arange(W)+X0)//3; gy=(np.arange(H)+Y0)//3  # tam piksel -> etiket ızgarası
def ust(G):  # ızgara (lh,lw) -> kutu (H,W)
    return G[np.ix_(gy,gx)]
LV=sorted(T)
def elle(n):
    """n kesitinin elle tohumları: anahtar kesitler arası ara değer; uçlarda ±3 kesit."""
    r=[]; kodlar={k for d in T.values() for k in d}
    for m in kodlar:
        q=[k for k in LV if m in T[k]]
        a=max([k for k in q if k<=n],default=None); c=min([k for k in q if k>=n],default=None)
        if a is not None and c is not None:
            if a==c: r+=[(m,*p) for p in T[a][m]]; continue
            t=(n-a)/(c-a); P,Q=T[a][m],T[c][m]; A,B,w=(P,Q,t) if len(P)>=len(Q) else (Q,P,1-t)
            for p in A:
                qq=min(B,key=lambda q:(p[0]-q[0])**2+(p[1]-q[1])**2); r.append((m,p[0]*(1-w)+qq[0]*w,p[1]*(1-w)+qq[1]*w))
        elif a is not None and n-a<=3: r+=[(m,*p) for p in T[a][m]]
        elif c is not None and c-n<=3: r+=[(m,*p) for p in T[c][m]]
    return r
AKEYS=[k for k in ix if k.startswith('MALE:') and 'SINK' not in k]
def isaret(n,kas,Z):
    """n kesitinin tohum haritası."""
    z=n-1001; mk=np.zeros((H,W),'i4'); kat=np.zeros((H,W),'u1')
    for key in AKEYS:
        f=int(key.split('FMA')[-1]); r=atlas_kesit(key,z)
        if r is None: continue
        s,lo=r
        if not s.any(): continue
        if f in MINE:
            l=MINE[f]; i=(l-1)//2
            if elle_mi(KAS[i][0]+'RL'[(l-1)%2],n): continue
        elif f in etk and (LB[z]==K.index(next(k for k in K if k.endswith('FMA%d'%f)))+1).any(): continue  # labels.bin'de etiketi var: o kullanılır
        else: l=XL
        for it in (2,1,0):
            c=nd.binary_erosion(np.pad(s,1),iterations=it)[1:-1,1:-1] if it else s
            if c.sum()>=6: break
        G=np.zeros((lh,lw),bool); G[lo[1]:lo[1]+s.shape[0],lo[0]:lo[0]+s.shape[1]]=c
        U=ust(G); kat+=U; mk[U]=l
    mk[kat>1]=0  # iki kasın çekirdeği çakışıyorsa tohum yok
    # başka kümelerin etiketleri
    L=np.asarray(LB[z]); yb=yabanci[L]&(L>0); yb=nd.binary_erosion(yb,iterations=1); mk[ust(yb)]=XL
    yy,xx=np.ogrid[:H,:W]
    for (kod,a,c,x,y,r) in SIL:
        if a<=n<=c:
            l=XL if kod=='X' else etiket(kod[:-1],kod[-1]); d=np.hypot(xx-(x-X0),yy-(y-Y0))<r if r else True; mk[(mk==l)&d]=0
    for kod,x,y in elle(n):
        l=XL if kod=='X' else etiket(kod[:-1],kod[-1]); mk[(np.hypot(xx-(x-X0),yy-(y-Y0))<6)]=l
    mk[~kas]=0
    return mk
# BOYUN_ARALIK=a,b: yalnız bu kesitleri yeniden hesapla (deneme için; var olan etiket.npy'nin kalanı korunur)
AR=os.environ.get('BOYUN_ARALIK')
out=np.load(S+'etiket.npy',mmap_mode='r+') if AR and os.path.exists(S+'etiket.npy') else np.lib.format.open_memmap(S+'etiket.npy','w+','u1',(NN,H,W))
RA,RB=map(int,AR.split(',')) if AR else (N0,N1)
def parca(a,c):
    V=V0[a-N0:c-N0+1]
    R,g,bl=[nd.gaussian_filter(V[...,i].astype('f4'),(.4,.9,.9)) for i in range(3)]
    kas=(R<112)&(g<64)&(R>bl+6)&(R>14); kas=nd.binary_opening(kas,np.ones((1,4,4)))
    for j in range(len(kas)): kas[j]=morphology.remove_small_objects(kas[j],120)
    g+=.5*bl; del R,bl; Z=np.stack([filters.sato(l,sigmas=(1,1.6,2.6),black_ridges=False).astype('f4') for l in g]); del g
    Z=np.clip(Z/np.percentile(Z[kas],98),0,1); Z=nd.gaussian_filter(Z,(.8,0,0))
    mk=np.stack([isaret(n,kas[n-a],Z[n-a]) for n in range(a,c+1)])
    dt=np.stack([nd.distance_transform_edt(q&(z<.35)).astype('f4') for q,z in zip(kas,Z)]); dt=np.minimum(dt,18)/18
    Wt=segmentation.watershed(nd.gaussian_filter(Z,(.3,.5,.5))-.35*dt,mk,mask=kas).astype('u1')
    # Uzaklık sınırı: kas kendi tohumlarından RMAX pikselden (z 3 px/kesit sayılır) uzağa taşamaz; taşan yer sahipsiz kalır.
    for l,sl in enumerate(nd.find_objects(Wt),1):
        if sl is None or l==XL: continue
        kod=KAS[(l-1)//2][0]; r=RMAX.get(kod) or (RMAX_EL if kod+'RL'[(l-1)%2] in ATLASSIZ else RMAX_AT)
        sl=tuple(slice(max(0,t.start-(3 if i==0 else r)),t.stop+(3 if i==0 else r)) for i,t in enumerate(sl))
        t=mk[sl]==l
        if not t.any(): Wt[sl][Wt[sl]==l]=0; continue
        d=nd.distance_transform_edt(~t,sampling=(3,1,1)); w=Wt[sl]; w[(w==l)&(d>r)]=0
    return Wt
RMAX_EL,RMAX_AT=50,40  # piksel (0,33 mm): elle tohumlu ~16 mm, atlas tohumlu ~13 mm
RMAX=dict(SCM=25)  # SCM: tohumlar kas şeridinin ortasında, şerit ~2 cm geniş, ~1 cm kalın (doğrulanmadı)
ADIM,PAY=30,6
for p in range(RA,RB+1,ADIM):
    q=min(RB,p+ADIM-1); u,v=max(N0,p-PAY),min(N1,q+PAY); out[p-N0:q-N0+1]=parca(u,v)[p-u:q-u+1]; print(p,q,flush=True)
out[out==XL]=0
# kas başına: atlas aralığı ±8 kesit dışı ve küçük adacıklar atılır, kesit içi delikler dolar
for l in range(1,2*len(KAS)+1):
    key='MALE:FMA%d'%fma(l)
    if key in ix:
        lo,dm=ix[key]['lo'],ix[key]['dim']; z0,z1=lo[2]+1001-8,lo[2]+dm[2]+1001+8
        if z0>N0: out[:z0-N0][out[:z0-N0]==l]=0
        if z1<N1: out[z1-N0:][out[z1-N0:]==l]=0
sl=nd.find_objects(out)
for l,s in enumerate(sl,1):
    if s is None: continue
    q=out[s]==l; lb,c=nd.label(q)
    if c>1:
        sz=np.bincount(lb.ravel()); sz[0]=0; q2=np.isin(lb,np.nonzero(sz>=.06*sz.max())[0]); t=out[s]; t[q&~q2]=0
for l in range(1,2*len(KAS)+1):
    q=out==l; v=q.sum()*.33**2*1.0138**3/1000; z=np.nonzero(q.any((1,2)))[0]
    if len(z): print(KAS[(l-1)//2][0]+'RL'[(l-1)%2],fma(l),'%.1f cm3'%v,'n',z[0]+N0,z[-1]+N0)
out.flush()
