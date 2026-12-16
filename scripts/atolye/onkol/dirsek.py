"""dirsek.py sag|sol: ön kol kaslarının n 1400-1599 bölümü tam çözünürlüklü kesitten yeniden; n >= 1600 ilk bölütlemeden (onkol.py).
İlk bölütlemeden farkı: (1) humerustaki başlangıçlara kadar (BR ~n 1420, ECRL ~n 1480, PT); (2) kas maskesi sıkı: yağ içi fasya kas sayılmıyor;
(3) biceps, brachialis, triceps ve damarlar yarışan tohum, sonunda atılır. n 1488-1499 hasarlı/boş: iki yan arasında ara değerleme.
Çıktı: dirsek_{sag,sol}.npy ve json."""
import numpy as np,json,warnings; warnings.filterwarnings('ignore')
from scipy import ndimage as nd
from skimage import segmentation,morphology
from ortak import *
from tohum import T,AYNA
import tohum,tohum_dirsek
yan=sys.argv[1]; sag=yan=='sag'; AD=AD+['TRI','YOK']; A0,B0=KX[yan],130; N0=1400; BOS=(1488,1499)   # A0,B0: ham hacimlerin kökeni
X0,X1,Y0,Y1=(230,560,170,600) if sag else (1570,1880,180,690)   # çalışma penceresi (bellek)
PN=np.s_[:,Y0-B0:Y1-B0,X0-A0:X1-A0]
U=np.load(S+UST[yan]+'.npy',mmap_mode='r'); O=np.load(S+ON[yan]+'.npy',mmap_mode='r')
eski=np.load(S+ILK[yan]+'.npy',mmap_mode='r'); E0=KN[yan]
V=np.concatenate([U[PN][:100],O[PN][:106]]).astype('f4')   # n 1400..1605
EK=[(m,np.array(p,float)) for m,p in tohum_dirsek.EK[yan]]; kes=tohum_dirsek.KES[yan]
# alt bölüm tohumları: ilk bölütlemeninkiler (solda aynalanmış + elle), yalnız n >= kes
nok={}; RR,tt=map(np.array,AYNA)
lv=sorted(T)
for a,c in zip(lv,lv[1:]):
    for m in AD[:21]:
        P,Q=T[a].get(m,[]),T[c].get(m,[])
        for n in np.arange(a,c,1. if sag else .5):
            t=(n-a)/(c-a); pts=[]
            if P and Q:
                A,B=(P,Q) if len(P)>=len(Q) else (Q,P); w=t if len(P)>=len(Q) else 1-t
                for p in A: q=min(B,key=lambda q:(p[0]-q[0])**2+(p[1]-q[1])**2); pts.append((p[0]*(1-w)+q[0]*w,p[1]*(1-w)+q[1]*w))
            elif P and t<.25: pts=P
            elif Q and t>.75: pts=Q
            for x,y in pts:
                u=(x,y,n) if sag else (lambda u:(u[0]/.33,u[1]/.33,u[2]))(RR@np.array([-x*.33,y*.33,n])+tt)
                k=int(round(u[2]))
                if k>=kes and m not in('FPL',) and not(not sag and any(m==q and lo<=k<=hi for q,lo,hi in tohum.SIL)): nok.setdefault(k,[]).append((m,u[0],u[1]))
if not sag: EK+=[(m,np.array(p,float)) for m,p in ((m,[q for q in p if q[0]>=kes]) for m,p in tohum.EK) if len(p)>1 and m not in('ECL','BR')]
eski_tam=eski; eski=eski[PN]; R,g,b=[nd.gaussian_filter(V[...,c],(.4,.9,.9)) for c in range(3)]
kas=(R<98)&(g<68)&(R>b+10)&(R>30); kas=nd.binary_opening(kas,np.ones((1,4,4)))
kas[BOS[0]-N0:BOS[1]-N0+1]=0
for k in range(len(kas)):
    if kas[k].any(): kas[k]=morphology.remove_small_objects(morphology.remove_small_holes(kas[k],30),150)
L=g+.5*b; Z=np.zeros_like(L)   # skimage sato'nun (parlak sırt) kesit başına eşi, hızlı: s^2 * max(-Hessian özdeğeri, 0)
for s_ in (1,1.6,2.6):
    f=lambda o:nd.gaussian_filter(L,(0,s_,s_),order=(0,)+o); yy_,xx_,xy_=f((2,0)),f((0,2)),f((1,1)); np.maximum(Z,s_*s_*(-(yy_+xx_)/2+np.sqrt(((yy_-xx_)/2)**2+xy_**2)),out=Z)
del V; Z=np.clip(Z/np.percentile(Z[kas],98),0,1).astype('f4')
mk=np.zeros(kas.shape,'i4'); yy,xx=np.ogrid[:kas.shape[1],:kas.shape[2]]
def koy(n,m,x,y,r):
    k=n-N0
    if 0<=k<len(kas): d=(np.hypot(xx-(x-X0),yy-(y-Y0))<r); d&=(kas[k]&(Z[k]<.5)) if m!='YOK' else True; mk[k][d]=AD.index(m)+1
SUS=() if sag else (('ECR',1540,1599),('ECL',1540,1599),('BR',1546,1599),('FCR',1500,1541))   # solda aynalanan tohum yerine elle çizgi
for n,l in nok.items():
    for m,x,y in [q for q in l if not any(q[0]==a and lo<=n<=hi for a,lo,hi in SUS)]: koy(n,'FCR' if m=='PL' else m,x,y,5)
for m,p in EK:
    for n in range(int(p[0,0]),int(p[-1,0])+1): koy(n,m,np.interp(n,p[:,0],p[:,1]),np.interp(n,p[:,0],p[:,2]),5)
for n in range(1600,1606):   # n >= 1600 ilk bölütlemeye bağlan
    e=np.array(eski[n-E0]); e[e==14]=13; k=n-N0; pl=mk[k]==14; mk[k]=0
    for l in np.unique(e)[1:]: m=nd.binary_erosion(e==l,iterations=4)&kas[k]; mk[k][m]=l
    mk[k][pl]=14
kas|=mk>0
out=np.zeros(kas.shape,'u1')
for a,c in ((0,BOS[0]-N0),(BOS[1]+1-N0,len(kas))):
    z,kz,m=nd.gaussian_filter(Z[a:c],(.8,0,0)),kas[a:c],mk[a:c]
    dt=np.stack([nd.distance_transform_edt(k&(q<.35)) if k.any() else np.zeros(k.shape) for k,q in zip(kz,z)]); dt=(np.minimum(dt,18)/18).astype('f4')
    w=segmentation.watershed(nd.gaussian_filter(z,(.3,.5,.5))-.35*dt,m,mask=kz); w[w==AD.index('YOK')+1]=0
    for l in range(1,len(AD)):
        q=nd.gaussian_filter((w==l).astype('f4'),(2.,2.,2.))>.5; lb,c_=nd.label(q)
        if c_: s=np.bincount(lb.ravel()); s[0]=0; q=np.isin(lb,np.nonzero(s>.15*s.max())[0]); o=out[a:c]; o[q&(o==0)]=l
# boş aralık: işaretli uzaklık ara değeri
sd=lambda m:nd.distance_transform_edt(m)-nd.distance_transform_edt(~m)
i,j=BOS[0]-2-N0,BOS[1]+2-N0; best=np.full((j-i-1,)+kas.shape[1:],0.); lab=np.zeros(best.shape,'u1')
for l in range(1,len(AD)):
    A,B=out[i]==l,out[j]==l
    if A.any() and B.any():
        A,B=sd(A),sd(B)
        for k in range(i+1,j): t=(k-i)/(j-i); d=A*(1-t)+B*t; u=d>best[k-i-1]; best[k-i-1][u]=d[u]; lab[k-i-1][u]=l
out[i+1:j]=lab
# tam hacim: n 1400..1745, y 130..900, x A0..; pencere dışı n < 1600 boş
e=np.array(eski_tam); T_=np.zeros((346,)+O.shape[1:3],'u1'); T_[:200][PN]=out[:200]
T_[200:200+len(e)-(1600-E0)]=np.where(e[1600-E0:]==14,13,e[1600-E0:]); T_[:200][T_[:200]>AD.index('COP')+1]=0; np.save(S+f'dirsek_{yan}.npy',T_)
vx=.33*.33*1.0138**3/1000
for i,a in enumerate(AD[:21]):
    z=np.nonzero((T_==i+1).any((1,2)))[0]
    if len(z): print('%-4s n<1600 %5.1f (eski %5.1f)  toplam %5.1f (eski %5.1f) cm3  n %d-%d'%(a,(T_[:200]==i+1).sum()*vx,(e[:1600-E0]==i+1).sum()*vx,(T_==i+1).sum()*vx,(e==i+1).sum()*vx,z[0]+N0,z[-1]+N0))
# kimlikler: (sağ, sol)
F=dict(ANC=(37705,37706),ECU=(38507,38508),EDM=(38504,38505),EDC=(38501,38502),ECR=(38498,38499),ECL=(38495,38496),BR=(38486,38487),SUP=(38513,38514),APL=(38516,38517),EPL=(38522,38523),FCU=(38619,38620),FDP=(38479,38480),FDS=(38470,38471),FCR=(38460,38461),PL=(38463,38464),PT=(38560,38561),FPL=(38482,38484),PQ=(38454,38455),BRA=(37668,37669),BIC=(37684,37685))
E={i+1:dict(ad=a,fma=f'FMA{F[a][0 if sag else 1]}' if a in F else None,yuzey=a not in('BRA','BIC','COP')) for i,a in enumerate(AD[:21])}
for e in E.values():
    if e['ad'] in('FCR','PL','FDS'): e['not']='ad uzman onayı bekliyor'
    if not e['yuzey']: e['not']='yalnız yarışan komşu; yüzeyi buradan üretilmez (üst kol kası ya da atık)'
json.dump(dict(dosya=f'dirsek_{yan}.npy',eksen='[n, y, x], uint8',koken_piksel_xyn=[A0,B0,N0],adim_mm=[.33,.33,1.],nlm_mm='x=(i+x0+0.5)*0.33, y=(j+y0+0.5)*0.33, z=k+n0',ara_degerleme_n=[1486,1501],ara_degerleme_not='n 1488-1499 hasarlı/boş; 1487-1500 arası iki yandan işaretli uzaklıkla ara değerleme, gözlem değil',kaynak_n_1600_sonrasi='ilk bölütleme (PL -> FCR); tendon çalışmasının hacmi geçerlidir',etiketler=E),open(S+f'dirsek_{yan}.json','w'),ensure_ascii=False,indent=1)
