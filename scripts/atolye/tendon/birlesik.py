# birlesik.py : üst (n<BAS, onkol/onkolsol) + alt (alt<yan>, tendonlar) -> teslim/on-kol-<yan>.npy + .json
import numpy as np,json,os
from scipy import ndimage as nd
from ortak import S,D,ONKOL; os.makedirs(D,exist_ok=True)
AD=['ANC','ECU','EDM','EDC','ECR','BR','SUP','APL','EPL','FCU','FDP','FDS','FCR','PL','PT','FPL','PQ','BRA','BIC','ECL','COP']
sag=dict(ANC=37705,ECU=38507,EDM=38504,EDC=38501,ECR=38498,ECL=38495,BR=38486,SUP=38513,APL=38516,EPL=38522,FCU=38619,FDP=38479,FDS=38470,FCR=38460,PL=38463,PT=38560,FPL=38482,PQ=38454)
sol=dict(ANC=37706,ECU=38508,EDM=38505,EDC=38502,ECR=38499,ECL=38496,BR=38487,SUP=38514,APL=38517,EPL=38523,FCU=38620,FDP=38480,FDS=38471,FCR=38461,PL=38464,PT=38561,FPL=38484,PQ=38455)
for yan,f,e,(ex,ey,en) in(('sag',sag,'onkol.npy',(200,130,1520)),('sol',sol,'onkolsol.npy',(1300,130,1500))):
    E=np.load(ONKOL+e,mmap_mode='r'); A=np.load(S+f'alt{yan}.npy',mmap_mode='r'); ax,ay,an=json.load(open(S+f'alt{yan}.json'))['koken']
    x0,y0=min(ex,ax),min(ey,ay); x1=max(ex+E.shape[2],ax+A.shape[2]); y1=max(ey+E.shape[1],ay+A.shape[1]); n1=an+A.shape[0]
    O=np.zeros((n1-en,y1-y0,x1-x0),'u1')
    O[:an-en,ey-y0:ey-y0+E.shape[1],ex-x0:ex-x0+E.shape[2]]=E[:an-en]
    O[1600-en:][O[1600-en:]==14]=13      # 'PL' -> FCR (n >= 1600)
    O[an-en:,ay-y0:ay-y0+A.shape[1],ax-x0:ax-x0+A.shape[2]]=A
    if yan=='sol': O[1596-en:1600-en][O[1596-en:1600-en]==6]=0   # BR: eski etiket n 1596'da kuyruğu kaybediyor
    # kısa boşluk (<= 8 kesit) ya da birleşme yerinde kopuk ince kas: iki kesit arası merkez kaydırmalı işaretli uzaklık ara değeri
    for l in range(1,len(AD)+1):
        al=(O==l).any((1,2)); z=np.nonzero(al)[0]
        for a,b in zip(z,z[1:]):
            if not 1<b-a<=9: continue
            P,Q=O[a]==l,O[b]==l; cp,cq=[np.array(nd.center_of_mass(t)) for t in(P,Q)]; sd=lambda t:nd.distance_transform_edt(t)-nd.distance_transform_edt(~t); dp,dq=sd(P),sd(Q)
            for k in range(a+1,b):
                t=(k-a)/(b-a); c=cp*(1-t)+cq*t; m=(1-t)*nd.shift(dp,c-cp,order=1,mode='nearest')+t*nd.shift(dq,c-cq,order=1,mode='nearest')>0; O[k][m&(O[k]==0)]=l
            print(yan,AD[l-1],'ara dolduruldu n',a+en+1,b+en-1)
    np.save(D+f'on-kol-{yan}.npy',O)
    son={a:int(np.nonzero((O==i+1).any((1,2)))[0][-1]+en) for i,a in enumerate(AD) if (O==i+1).any()}
    json.dump(dict(aciklama='eksen (n,y,x), u1; NLM mm = ((x+koken.x+0.5)*0.33, (y+koken.y+0.5)*0.33, n+koken.n). n < 1600 hat8 ile aynı. Kas adları uzman onayı bekliyor.',koken=dict(x=x0,y=y0,n=en),boyut=list(O.shape),adim_mm=dict(x=.33,y=.33,n=1),birlesme_n=1600,
        etiket={str(i+1):dict(ad=a,fma=(f'FMA{f[a]}' if a in f else None),son_n=son.get(a),**({'yuzey':False} if a=='PL' else {})) for i,a in enumerate(AD)}),open(D+f'on-kol-{yan}.json','w'),indent=1,ensure_ascii=False)
    print(yan,O.shape,son)
