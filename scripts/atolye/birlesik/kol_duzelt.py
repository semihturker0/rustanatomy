"""kol_duzelt.py <giriş hacim öneki> <çıktı öneki> <sag|sol>
Birleşmiş ön kol hacmini (birlestir1600 + üst kol önceliği sonrası; kos.sh'de yerinde) düzeltir:
 1. (yalnız sağ) n 1540-1549: BR içindeki ECRL (ECL) adacığı BR'ye. Kesitte o kesitteki ana ECL'ye değmeyen, çevresi
    BR olan parça; renkte sınırına uyan zar yok (resim: br-ecrl-*.png). n 1550'deki sınır kayması (BR'nin alt yarısı
    ECL'ye geçiyor) uzman onayı ister; ona dokunulmaz, yalnız o kesitteki kopuk BR parçaları ECL'ye.
 2. n < 1600 (dirsek bölütlemesi) etiketleri kas sınırının 1-3 piksel içinde kalıyor, n >= 1600 (tendon/hat8) zara
    kadar: alan n 1600'de %10-40 sıçrıyor. Dirsek etiketleri kas renkli (yeşil kanal < 90: kas ~37, yağ/zar ~150,
    yarı yol) etiketsiz komşu piksellere en çok 4 adım büyütülür (kısmi hacim kuralı). Renk n 1500'den başlar:
    büyütme n 1500-1514'te 0'dan 4 adıma rampa.
 3. Kalan sınır farkı (etiketler arası sınır yerleri, sol ECR/EPL/ECL gibi): n 1592-1607'de işaretli uzaklık farkı
    iki yana rampa ile dağıtılır (1599 ile 1600 aynı alana gelir), kesit verisi korunur."""
import numpy as np,json,sys
from scipy import ndimage as nd
from ortak import ONKOL; from buyut import buyut
G,C_,Y=sys.argv[1:4]
A=np.load(G+'.npy'); J=json.load(open(G+'.json')); x0,y0,n0=[J['koken'][k] for k in 'xyn']
ad={int(k):v['ad'] for k,v in J['etiket'].items()}; no={v:k for k,v in ad.items()}
R=np.load(ONKOL+('on.npy' if Y=='sag' else 'onsol.npy'),mmap_mode='r'); rx,ry,rn=(200 if Y=='sag' else 1300),130,1500
def renk(n):
    c=np.full(A.shape[1:]+(3,),255,np.uint8); r=np.asarray(R[n-rn])
    ys,xs=slice(max(0,ry-y0),None),slice(max(0,rx-x0),None)
    h=min(A.shape[1]-ys.start,r.shape[0]); w=min(A.shape[2]-xs.start,r.shape[1])
    c[ys.start:ys.start+h,xs.start:xs.start+w]=r[:h,:w]; return c
alan=lambda n:np.bincount(A[n-n0].ravel(),minlength=256)
on1=alan(1599); on2=alan(1600)
# 1. adacık
if Y=='sag':
    BR,ECL=no['BR'],no['ECL']
    for n in range(1540,1551):
        s=A[n-n0]
        for a,b in ((ECL,BR),(BR,ECL)):
            lb,c=nd.label(s==a); sz=np.bincount(lb.ravel()); sz[0]=0
            for i in range(1,c+1):
                if i==sz.argmax(): continue
                m=lb==i; ring=nd.binary_dilation(m,iterations=2)&~m; k=np.bincount(s[ring],minlength=256)
                if sz[i]<400 and k[b]>k[[x for x in range(1,256) if x not in(a,b)]].sum() and k[b]>0.3*ring.sum():
                    s[m]=b; print('adacık',n,ad[a],'->',ad[b],int(sz[i]),'px')
# 2. büyütme
kol=[l for l,v in ad.items() if v not in('BRA','BIC','COP')]
for n in range(1500,1600):
    it=min(4,(n-1500)*4//15)
    if it==0: continue
    s=A[n-n0]; A[n-n0]=buyut(s,renk(n),it,90,kol)
# 3. rampa: işaretli uzaklık (±20 px kırpık)
K=20; H=8; B=1600
def sdf(m): return np.clip(nd.distance_transform_edt(~m)*-1+nd.distance_transform_edt(m),-K,K) if m.any() else np.full(m.shape,-K,'f4')
ls=[l for l in kol if (A[B-1-n0]==l).any() or (A[B-n0]==l).any()]
D={l:sdf(A[B-n0]==l)-sdf(A[B-1-n0]==l) for l in ls}
for n in range(B-H,B+H):
    s=A[n-n0]; t=(n-(B-H)+0.5)/(2*H)   # 1599 -> 0,47, 1600 -> 0,53
    w=t if n<B else t-1
    phi=np.stack([sdf(s==l)+w*D[l] for l in ls]); best=phi.argmax(0); top=phi.max(0)
    yeni=np.where(top>0,np.array(ls)[best],0)
    # yalnız kol etiketleri ve boşluk değişir; kemik, başka kaslar (BRA/BIC) yerinde
    c=renk(n).astype(int); kas=(c[...,1]<90)&(c[...,0]>c[...,2])
    # boşluğa yalnız kas renkli piksele eklenir (kemik, yağ boş kalır)
    serbest=np.isin(s,ls)|((s==0)&kas); s[serbest]=yeni[serbest].astype(s.dtype)
son1=alan(1599); son2=alan(1600)
for l in ls:
    print(f"{ad[l]:4s} önce 1599 {on1[l]:5d} 1600 {on2[l]:5d} | sonra 1599 {son1[l]:5d} 1600 {son2[l]:5d}")
np.save(C_+'.npy',A); json.dump(J,open(C_+'.json','w'),indent=1,ensure_ascii=False)
