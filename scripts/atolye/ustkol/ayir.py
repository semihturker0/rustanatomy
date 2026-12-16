"""ayir.py R|L: zar çizgilerinden 3B havza, kas başına tohumlar (tohum_{R,L}.py) -> etiket-{R,L}.npy"""
import numpy as np,sys,warnings; warnings.filterwarnings('ignore')
from scipy import ndimage as nd
from skimage import segmentation,filters,morphology
from ortak import *
k=sys.argv[1]; M=tohumlar(k); T=M.T; x0,x1,y0,y1=M.KUTU
X0=X0[k]; V0=np.load(S+f'hacim-{k}.npy',mmap_mode='r')
# ön kol etiketleri (var olan çalışma): n>=1524'te komşu tohumu, brachialis devamı
O,ON,OX,OY=(np.load(ONKOL+'onkol.npy',mmap_mode='r'),1520,200,130) if k=='R' else (np.load(ONKOL+'onkolsol.npy',mmap_mode='r'),1500,1300,130)
def onk(n):  # kutu içinde ön kol etiketi
    r=np.zeros((y1-y0,x1-x0),'u1'); j=n-ON
    if not 0<=j<len(O): return r
    s=O[j]; ya,yb=max(y0,OY),min(y1,OY+s.shape[0]); xa,xb=max(x0,OX),min(x1,OX+s.shape[1]); r[ya-y0:yb-y0,xa-x0:xb-x0]=s[ya-OY:yb-OY,xa-OX:xb-OX]; return r
lv=sorted(T); yy,xx=np.ogrid[:y1-y0,:x1-x0]
def tohum(n):
    r=[]
    for a,c in zip(lv,lv[1:]):
        if not(a<=n<=c): continue
        t=(n-a)/(c-a)
        for m in AD:
            P,Q=T[a].get(m,[]),T[c].get(m,[])
            if P and Q:
                A,B,w=(P,Q,t) if len(P)>=len(Q) else (Q,P,1-t)
                for p in A:
                    q=min(B,key=lambda q:(p[0]-q[0])**2+(p[1]-q[1])**2)
                    if np.hypot(p[0]-q[0],p[1]-q[1])>(40 if m=='X' else 70):  # eşi yok: yalnız kendi kesiti çevresinde
                        if w<.25: r.append((m,*p))
                    else: r.append((m,p[0]*(1-w)+q[0]*w,p[1]*(1-w)+q[1]*w))
            elif P and t<.25: r+=[(m,*p) for p in P]
            elif Q and t>.75: r+=[(m,*p) for p in Q]
        break
    if n<lv[0]: r=[(m,*p) for m,P in T[lv[0]].items() for p in P]
    return r
out=np.zeros((1549-NB+1,y1-y0,x1-x0),'u1')
def parca(a,c):  # a..c kesitleri için havza etiketi (bellek için küçük parçalar; tohum her kesitte var)
    V=V0[a-NB:c-NB+1,y0-60:y1-60,x0-X0:x1-X0]
    R,g,b=[nd.gaussian_filter(V[...,i].astype('f4'),(.4,.9,.9)) for i in range(3)]
    kas=(R<112)&(g<64)&(R>b+6)&(R>14); kas=nd.binary_opening(kas,np.ones((1,4,4)))
    for j in range(len(kas)): kas[j]=morphology.remove_small_objects(kas[j],120)
    g+=.5*b; del R,b; Z=np.stack([filters.sato(l,sigmas=(1,1.6,2.6),black_ridges=False).astype('f4') for l in g]); del g
    Z=np.clip(Z/np.percentile(Z[kas],98),0,1); Z=nd.gaussian_filter(Z,(.8,0,0)); mk=np.zeros(kas.shape,'i4')
    for n in range(a,c+1):
        j=n-a
        if n>=getattr(M,'ONK',1524):
            o=onk(n); e=np.zeros(o.shape,'i4')
            for l in np.unique(o)[1:]: e[nd.binary_erosion(o==l,iterations=5)]={18:1,19:0,6:11,20:12}.get(int(l),13)
            mk[j]=np.where(kas[j],e,0)
        for m,x,y in (tohum(n) if n<=lv[-1] else []):
            d=(np.hypot(xx-(x-x0),yy-(y-y0))<4)&kas[j]&(Z[j]<.6); mk[j][d]=AD.index(m)+1
    dt=np.stack([nd.distance_transform_edt(q&(z<.35)).astype('f4') for q,z in zip(kas,Z)]); dt=np.minimum(dt,18)/18
    W=segmentation.watershed(nd.gaussian_filter(Z,(.3,.5,.5))-.35*dt,mk,mask=kas).astype('u1')
    for i,m in enumerate(AD):  # kas yalnız kendi tohum aralığında
        q=[n for n in lv if m in T[n]]
        if q and m!='BRA': z=np.arange(a,c+1); W[((z<min(q)-10)|(z>max(q)+8))[:,None,None]&(W==i+1)]=0
    for n in range(max(a,M.VOR),c+1):  # biceps başları: en yakın tohum
        j=n-a; u=(W[j]==2)|(W[j]==3)
        if not u.any(): continue
        D=[np.min([np.hypot(xx-(x-x0),yy-(y-y0)) for q,x,y in tohum(min(n,lv[-1])) if q==m] or [np.full(u.shape,1e3)],0) for m in('BL','BS')]
        W[j][u]=np.where(D[0]<D[1],2,3)[u]
    return W
ADIM,PAY=50,8
for a,c in M.BLOK:
    W=np.zeros((c-a+1,y1-y0,x1-x0),'u1')
    for p in range(a,c+1,ADIM):
        q=min(c,p+ADIM-1); u,v=max(a,p-PAY),min(c,q+PAY); W[p-a:q-a+1]=parca(u,v)[p-u:q-u+1]; print(p,q,flush=True)
    o2=out[a-NB:c-NB+1]
    for l,sl in enumerate(nd.find_objects(W),1):
        if sl is None: continue
        sl=(sl[0],)+tuple(slice(max(0,t.start-8),t.stop+8) for t in sl[1:])
        m=nd.gaussian_filter((W[sl]==l).astype('f4'),(2,2.6,2.6),mode='nearest')>.48; lb,q=nd.label(m)
        if not q: continue
        s=np.bincount(lb.ravel()); s[0]=0
        if l<13: m=np.isin(lb,np.nonzero(s>.06*s.max())[0])
        m=np.stack([nd.binary_fill_holes(t) for t in m]); t=o2[sl]; t[m&(t==0)]=l
# hasarlı aralık: etiketlerin işaretli uzaklık alanı iki sağlam kesit arasında (ağırlık merkezi kaydırmalı) ara değer
(a,c)=M.BLOK[0][1],M.BLOK[1][0]
def sdf(m): return nd.distance_transform_edt(m)-nd.distance_transform_edt(~m)
A,C=out[a-1-NB],out[c+1-NB]; P=[]
for l in range(1,13):
    p,q=A==l,C==l
    if p.sum()<60 or q.sum()<60: P.append(None); continue
    P.append((sdf(p),sdf(q),np.array(nd.center_of_mass(p)),np.array(nd.center_of_mass(q))))
for n in range(a,c+1):
    t=(n-a+1)/(c-a+2); F=[]
    for p in P:
        if p is None: F.append(np.full(A.shape,-1e3)); continue
        m=p[2]*(1-t)+p[3]*t; F.append(nd.shift(p[0],m-p[2],order=1,mode='nearest')*(1-t)+nd.shift(p[1],m-p[3],order=1,mode='nearest')*t)
    F=np.array(F); r=np.where(F.max(0)>0,F.argmax(0)+1,0)
    out[n-NB]=r
np.save(S+f'etiket-{k}.npy',out)
for i,m in enumerate(AD):
    q=out==i+1; z=np.nonzero(q.any((1,2)))[0]
    if len(z): print(m,'%.1f cm3'%(q.sum()*.33**2*1.0138**3/1000),'n',z[0]+NB,z[-1]+NB)
