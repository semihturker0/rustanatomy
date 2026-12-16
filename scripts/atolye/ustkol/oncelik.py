"""Birleşik ön kol hacminde üst kol çalışmasının etiketlediği vokselleri boşaltır (dirsek altı sınırına kadar; uygula.py ile aynı sınır).
oncelik.py <ön kol.npy> <ön kol.json> <ustkol.npy> <ustkol.json> <sınır n>"""
import sys,json,numpy as np
f,j,uf,uj,s=sys.argv[1:]; O=np.load(f); J=json.load(open(j)); U=np.load(uf,mmap_mode='r'); K=json.load(open(uj))['koken']; s=int(s)
x0,y0,n0=[J['koken'][k] for k in 'xyn']; ux,uy,un=K
for n in range(max(n0,un),min(s,n0+len(O),un+len(U))):
    a=O[n-n0]; u=U[n-un]; y1,y2=max(y0,uy),min(y0+a.shape[0],uy+u.shape[0]); x1,x2=max(x0,ux),min(x0+a.shape[1],ux+u.shape[1])
    t=a[y1-y0:y2-y0,x1-x0:x2-x0]; m=(u[y1-uy:y2-uy,x1-ux:x2-ux]>0)&(t>0)
    if n==max(n0,un): T=np.zeros(256,int)
    T+=np.bincount(t[m],minlength=256); t[m]=0
np.save(f,O); print(f,{J['etiket'].get(str(i),{}).get('ad',i):round(T[i]*.33*.33*1.0138**3/1000,2) for i in np.nonzero(T)[0]},'cm3 boşaltıldı')
