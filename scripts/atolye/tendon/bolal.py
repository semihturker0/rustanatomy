# bolal.py sag|sol : tohumlardan n 1600.. etiket hacmi (tendonlar dahil). Çıktı alt<yan>.npy (u1, AD sırası), köken tam<yan> ile aynı.
import numpy as np,sys,json,time; from concurrent.futures import ThreadPoolExecutor; t0=time.time()
from scipy import ndimage as nd
from skimage import segmentation,filters,morphology
from ortak import S,ONKOL; yan=sys.argv[1]
AD=['ANC','ECU','EDM','EDC','ECR','BR','SUP','APL','EPL','FCU','FDP','FDS','FCR','PL','PT','FPL','PQ','BRA','BIC','ECL','COP']
CFG=dict(sag=dict(mod='tohumsag',X=200,Y=230,esk='onkol.npy',eN=1520,eX=200,eY=130,bas=1628,acik=245.9,esik=([1700,1716],[.78,.74])),sol=dict(mod='tohumsol',X=1240,Y=230,esk='onkolsol.npy',eN=1500,eX=1300,eY=130,bas=1600,acik=245.9,esik=([1680,1696],[.78,.74])))[yan]
T=__import__(CFG['mod']).T; X,Y,bas=CFG['X'],CFG['Y'],CFG['bas']; N0=1590; son=max(p[-1][0] for _,_,p in T)+2
Q=np.array([q[1:3] for _,_,p in T for q in p]); V=np.load(S+f'tam{yan}.npy',mmap_mode='r'); TH,TW=V.shape[1:3]
x1,y1=np.maximum(Q.min(0)-70-[X,Y],0).astype(int); x2,y2=np.minimum(Q.max(0)+70-[X,Y],[TW,TH]).astype(int); X+=int(x1); Y+=int(y1)   # tohum kutusu
V=V[bas-N0:son-N0+1,y1:y2,x1:x2].astype('f4'); nz,H,W=V.shape[:3]
R,g,b=[nd.gaussian_filter(V[...,c],(.3,.6,.6)) for c in range(3)]; L=g+.5*b
fat=CFG['acik']; ESIK=np.interp(np.arange(nz)+bas,CFG['esik'][0],CFG['esik'][1])[:,None,None]
kas=(R>b+6)&(L<ESIK*fat)&(R>25)
def sirt(a):   # açık çizgi (zar) süzgeci: filters.sato ile aynı formül, çok daha hızlı
    o=np.zeros_like(a)
    for s in(1,1.6,2.4):
        a2,b2,c2=[-s*s*nd.gaussian_filter(a,s,order=q) for q in((2,0),(1,1),(0,2))]; o=np.maximum(o,(a2+c2)/2+np.sqrt(((a2-c2)/2)**2+b2*b2))
    return o
Z=np.stack(list(ThreadPoolExecutor(4).map(sirt,L)))
Z=np.clip(Z/np.percentile(Z[kas],97),0,1); Z=nd.gaussian_filter(Z,(.5,0,0))
print('sato',time.time()-t0,V.shape,flush=True); mk=np.zeros(kas.shape,'i4'); yy,xx=np.ogrid[:H,:W]; izin={}  # izin: kas -> yarıçap sınırı maskesi
BG=len(AD)+1; sinirli={}; son_n={}
for ad,r,p in T:
    l=BG if ad=='BG' else AD.index(ad)+1; p=np.array(p,float)
    for n in range(max(int(p[0,0]),bas),int(p[-1,0])+1):
        k=n-bas; x,y=np.interp(n,p[:,0],p[:,1])-X,np.interp(n,p[:,0],p[:,2])-Y; r_=None if r is None else r if np.isscalar(r) else float(np.interp(n,*zip(*r))); q=3 if r or l==BG else 4
        if ad=='EDC' and n>1724: q=2
        a0,a1,c0,c1=[int(np.clip(v,0,u)) for v,u in((y-q-1,H),(y+q+2,H),(x-q-1,W),(x+q+2,W))]; yy,xx=np.ogrid[a0:a1,c0:c1]
        if r_ and n>1690 and l!=BG:    # soluk tendon: tohuma yakın yerde eşik gevşek
            g_=int(r_)+1; e0,e1,f0,f1=[int(np.clip(v,0,u)) for v,u in((y-g_,H),(y+g_+1,H),(x-g_,W),(x+g_+1,W))]; yy2,xx2=np.ogrid[e0:e1,f0:f1]
            kas[k][e0:e1,f0:f1]|=(np.hypot(xx2-x,yy2-y)<.75*r_)&(L[k][e0:e1,f0:f1]<.84*fat)&(R[k][e0:e1,f0:f1]>b[k][e0:e1,f0:f1]+6)
        mk[k][a0:a1,c0:c1][(np.hypot(xx-x,yy-y)<q)&kas[k][a0:a1,c0:c1]]=l
        if l!=BG: sinirli.setdefault((l,k),[]).append((x,y,r_)); son_n[l]=max(son_n.get(l,0),n)
# başlangıç kesitinde eski etiketlerin içi tohum (süreklilik)
E=np.load(ONKOL+CFG['esk'],mmap_mode='r')[bas-CFG['eN']]; e=np.zeros((H,W),'u1'); dy,dx=Y-CFG['eY'],CFG['eX']-X
q=E[dy:dy+H]; a=q[:, max(0,-dx):]; x0=max(0,dx); w=min(W-x0,a.shape[1]); e[:a.shape[0],x0:x0+w]=a[:,:w]
e[e==14]=13 if yan=='sag' else 0   # 'PL' etiketi ayrı kas değil, FCR'nin kas içi tendonun öbür yanındaki yarısı (doğrulanmadı)
for l in np.unique(e)[1:]: mk[0][nd.binary_erosion(e==l,iterations=3)&kas[0]]=l
# kol dışı (gövde): tohumlardan uzak kas dokusu
for k in range(nz):
    P=[(x,y) for (l,kk),v in sinirli.items() if kk==k for x,y,_ in v]
    m=np.ones((H,W),bool)
    for x,y in P: m[int(np.clip(y,0,H-1)),int(np.clip(x,0,W-1))]=False
    kas[k]&=(nd.distance_transform_edt(m)<60) if P else False
    kas[k]=morphology.remove_small_objects(kas[k],12)
print('tohum',time.time()-t0,flush=True); dt=np.stack([nd.distance_transform_edt(m&(z<.4)) for m,z in zip(kas,Z)]); dt=np.minimum(dt,10)/10
w=segmentation.watershed(nd.gaussian_filter(Z,(.2,.4,.4))-.25*dt,np.where(kas,mk,0),mask=kas)
print('havza',time.time()-t0,kas.sum(),flush=True); out=np.zeros(w.shape,'u1')
kut=nd.find_objects(w)
def temizle(l):
    if l>len(kut) or kut[l-1] is None: return None
    s0=tuple(slice(max(t.start-8,0),min(t.stop+8,u)) for t,u in zip(kut[l-1],w.shape)); zo,yo,xo=[t.start for t in s0]; m=w[s0]==l
    for j in range(len(m)):
        k=j+zo; v=sinirli.get((l,k))
        if v is None: m[j]&=(k==0); continue   # tohumu olmayan kesit: biter
        if all(r for _,_,r in v):
            yi,xi=np.nonzero(m[j])
            if len(yi): u=np.min([np.hypot(xi+xo-x,yi+yo-y)-r for x,y,r in v],0)>=0; m[j][yi[u],xi[u]]=False
        if m[j].sum()>900: m[j]=nd.binary_opening(m[j],morphology.disk(4))    # deri altı zar iplikleri
    ince=np.array([t.sum()<900 for t in m])
    a=nd.gaussian_filter(m.astype('f4'),(1.5,1.6,1.6))>.5; c=nd.gaussian_filter(m.astype('f4'),(1,.8,.8))>.45; a[ince]=c[ince]
    lab,c=nd.label(a,np.ones((3,3,3)))
    if c>1: s=np.bincount(lab.ravel()); s[0]=0; a=np.isin(lab,np.nonzero(s>.15*s.max())[0])
    return l,s0,a
for r in ThreadPoolExecutor(4).map(temizle,range(1,len(AD)+1)):
    if r is None or not r[2].any(): continue
    l,s0,a=r; o=out[s0]; o[a&(o==0)]=l; z=np.nonzero(a.any((1,2)))[0]+s0[0].start
    print(AD[l-1],'%.1f cm3'%(a.sum()*.33*.33/1000),'n',z[0]+bas,z[-1]+bas,'alan(px)',{int(n):int((out[n-bas]==l).sum()) for n in range(1604,1764,12) if 0<=n-bas<nz})
np.save(S+f'alt{yan}.npy',out); json.dump(dict(koken=[X,Y,bas]),open(S+f'alt{yan}.json','w'))
