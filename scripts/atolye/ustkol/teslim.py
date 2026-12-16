"""etiket-{R,L}.npy -> teslim/ustkol_{R,L}.npy + json: elle kırpmalar, brachialisin n>1549 devamı var olan ön kol bölütlemesinden."""
import numpy as np,json,os
from ortak import *
os.makedirs(S+'teslim',exist_ok=True)
F=dict(R=['37668','37686','37684','37699','37697','37695','37665','34680','34682','34684','38486','38495'],L=['37669','37687','37685','37700','37698','37696','37666','34681','34683','34685','38487','38496'])
for k in 'RL':
    M=tohumlar(k); x0,x1,y0,y1=M.KUTU; O=np.load(S+f'etiket-{k}.npy'); O[O>10]=0  # X ve ön kol uçları (BR, ECRL) teslim edilmez
    if k=='L':  # elle kırpma (kesite bakılarak): infraspinatus'a kaçan DS şeridi; DC'nin üstündeki yüzeyel fasya
        t=O[1291-1230:,:,:1510-x0]; t[t==10]=0; t=O[:1245-1230]; t[t==8]=0
    if k=='R':  # sağ BR üst ucu brachialisten çıkar: dirsek çalışmasının BR'si, ama yağ üçgeninden kemiğe çizginin dışı;
        # kemiğin önündeki koyu kama brachialiste kalır. n: (kemikte x,y),(yağ üçgeni x,y)
        C={1445:((375,360),(393,382)),1455:((391,370),(395,390)),1465:((379,363),(386,390)),1475:((370,357),(383,393)),1485:((358,350),(373,385)),1499:((335,355),(347,378))}
        B=np.load(DIRSEK,mmap_mode='r'); q=sorted(C); c=np.array([np.ravel(C[n]) for n in q],float); top=0
        for n in range(1415,1500):
            xa,ya,xb,yb=[np.interp(n,q,c[:,i]) for i in range(4)]; b=np.zeros(O.shape[1:],bool); t=np.asarray(B[n-1400])==6
            b[:,:435]=t[y0-130:y0-130+b.shape[0],x0-200:x0-200+435]
            yy,xx=np.ogrid[y0:y1,x0:x1]; xl=xa+(yy-ya)*(xb-xa)/(yb-ya); m=b&(O[n-1230]==1)&((yy>=yb)|(xx<xl)|(n<1450)); O[n-1230][m]=0; top+=m.sum()
        print('R brachialisten BR cikarilan %.1f cm3'%(top*.33**2*1.0138**3/1000))
        from scipy import ndimage as nd
        lb,_=nd.label(O==1); z=np.bincount(lb.ravel()); z[0]=0; O[(lb>0)&(lb!=z.argmax())]=0
    P,ON,OX,OY=(np.load(ONKOL+'onkol.npy',mmap_mode='r'),1520,200,130) if k=='R' else (np.load(ONKOL+'onkolsol.npy',mmap_mode='r'),1500,1300,130)
    ek=np.zeros((60,)+O.shape[1:],'u1'); ya=max(y0,OY);yb=min(y1,OY+P.shape[1]);xa=max(x0,OX);xb=min(x1,OX+P.shape[2])
    for j in range(60): ek[j,ya-y0:yb-y0,xa-x0:xb-x0]=P[1550+j-ON,ya-OY:yb-OY,xa-OX:xb-OX]==18
    O=np.concatenate([O,ek]); a,c=M.BLOK[0][1]+1,M.BLOK[1][0]-1
    np.save(S+f'teslim/ustkol_{k}.npy',O)
    json.dump(dict(koken=[x0,y0,1230],eksen='dizi [n,y,x]; piksel = köken + indis; mm = piksel*0,33 (x,y), n*1 (NLM)',adim=[.33,.33,1.0],taraf=k,ara_degerli_kesitler=[a,c],brachialis_onkoldan='n>=1550',
      etiketler={str(i+1):dict(ad=m,fma=F[k][i],yuzey=i<10) for i,m in enumerate(AD[:10])}),open(S+f'teslim/ustkol_{k}.json','w'),ensure_ascii=False,indent=1)
    for i,m in enumerate(AD[:10]): q=O==i+1; print(k,m,F[k][i],'%.1f'%(q.sum()*.33**2*1.0138**3/1000),'cm3 n',*(np.nonzero(q.any((1,2)))[0][[0,-1]]+1230))
