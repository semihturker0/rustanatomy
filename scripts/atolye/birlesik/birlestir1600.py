# birlestir1600.py <üst.npy> <üst.json> <alt.npy> <alt.json> <çıktı öneki> : n < 1600 üstten (dirsek), n >= 1600 alttan (tendon).
# json biçimi teslim/on-kol-*.json; etiketler FMA'ya (yoksa ada) göre eşlenir, alt hacmin numaraları geçerli.
import numpy as np,json,sys
U,A=[np.load(sys.argv[i],mmap_mode='r') for i in(1,3)]; JU,JA=[json.load(open(sys.argv[i])) for i in(2,4)]; B=1600
for J in(JU,JA):   # dirsek json'u: koken_piksel_xyn, etiketler
    if 'koken' not in J: J['koken']=dict(zip('xyn',J['koken_piksel_xyn'])); J['etiket']=J['etiketler']
ku,ka=[[J['koken'][k] for k in 'xyn'] for J in(JU,JA)]; no={e.get('fma') or e['ad']:int(l) for l,e in JA['etiket'].items()}; tab=np.zeros(256,'u1')
for l,e in JU['etiket'].items():
    k=e.get('fma') or e['ad']
    if k not in no: no[k]=max(no.values())+1; JA['etiket'][str(no[k])]=dict(e); print('yeni etiket',no[k],k)
    tab[int(l)]=no[k]
    if 'yuzey' in e: JA['etiket'][str(no[k])]['yuzey']=e['yuzey']   # ör. PL: bizde yok, üst hacimde var
x0,y0=min(ku[0],ka[0]),min(ku[1],ka[1]); x1=max(ku[0]+U.shape[2],ka[0]+A.shape[2]); y1=max(ku[1]+U.shape[1],ka[1]+A.shape[1]); n1=ka[2]+A.shape[0]
O=np.zeros((n1-ku[2],y1-y0,x1-x0),'u1')
for H,k,a,b,t in((U,ku,ku[2],min(B,ku[2]+U.shape[0]),tab),(A,ka,max(B,ka[2]),n1,None)):
    q=np.asarray(H[a-k[2]:b-k[2]]); O[a-ku[2]:b-ku[2],k[1]-y0:k[1]-y0+H.shape[1],k[0]-x0:k[0]-x0+H.shape[2]]=q if t is None else t[q]
from scipy import ndimage as nd
for l,e in JA['etiket'].items():   # sınırda <= 9 kesitlik boşluk (ör. sol BR 1593-1599): merkez kaydırmalı ara değer, gözlem değil
    z=np.nonzero((O==int(l)).any((1,2)))[0]; c=B-ku[2]
    for a,b in zip(z,z[1:]):
        if not(a<c<=b and 1<b-a<=9): continue
        sd=lambda t:nd.distance_transform_edt(t)-nd.distance_transform_edt(~t); P,Q=O[a]==int(l),O[b]==int(l); cp,cq=[np.array(nd.center_of_mass(t)) for t in(P,Q)]; dp,dq=sd(P),sd(Q)
        for k in range(a+1,b):
            t=(k-a)/(b-a); m=cp*(1-t)+cq*t; q=(1-t)*nd.shift(dp,m-cp,order=1,mode='nearest')+t*nd.shift(dq,m-cq,order=1,mode='nearest')>0; O[k][q&(O[k]==0)]=int(l)
        print(e['ad'],'boşluk dolduruldu n',a+1+ku[2],b-1+ku[2])
for l,e in JA['etiket'].items():   # sınırda ad uyuşmazlığı denetimi
    a,b=O[B-1-ku[2]]==int(l),O[B-ku[2]]==int(l)
    if a.sum()+b.sum()>150: print(e['ad'],'n1599 %d px, n1600 %d px, ortak %d'%(a.sum(),b.sum(),(a&b).sum()),'<-- BAK' if (a&b).sum()<.5*min(a.sum(),b.sum()) or min(a.sum(),b.sum())<.5*max(a.sum(),b.sum()) else '')
JA['koken']=dict(x=x0,y=y0,n=ku[2]); JA['boyut']=list(O.shape); np.save(sys.argv[5]+'.npy',O); json.dump(JA,open(sys.argv[5]+'.json','w'),indent=1,ensure_ascii=False); print(O.shape)
