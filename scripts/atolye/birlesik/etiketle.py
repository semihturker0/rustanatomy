# etiketle.py <giriş labels.bin> <çıktı labels.bin> <hacim.npy:hacim.json> ... : ön kol kaslarının eski etiketlerini siler,
# tam çözünürlüklü hacmi bin 3 ızgarasına yazar (voksel merkezi 3x+1). Kas adları uzman onayı bekliyor.
import numpy as np,struct,sys,json
b=open(sys.argv[1],'rb').read(); v,w,h,nz,bn,n0,L=struct.unpack_from('<7I',b,4); o=32; K=[]
for _ in range(L): n,=struct.unpack_from('<I',b,o); K.append(b[o+4:o+4+n].decode()); o+=4+n
A=np.frombuffer(b,'<u2',offset=o).reshape(nz,h,w).copy()
for s in sys.argv[3:]:
    f,j=s.split(':'); O=np.load(f,mmap_mode='r'); J=json.load(open(j)); X,Y,N=[J['koken'][k] for k in 'xyn']
    tab=np.zeros(256,'u2')
    for l,e in J['etiket'].items():
        if not e.get('fma') or e.get('yuzey') is False: continue   # BRA/BIC: üst kol işinin etiketi kalsın
        k='MALE:'+e['fma']
        if k not in K: K.append(k); print('eklendi',k)
        tab[int(l)]=K.index(k)+1
    A[np.isin(A,tab[tab>0])]=0
    iy=np.array([i for i in range(h) if 0<=3*i+1-Y<O.shape[1]]); ix=np.array([i for i in range(w) if 0<=3*i+1-X<O.shape[2]])
    for k in range(O.shape[0]):
        q=tab[O[k][np.ix_(3*iy+1-Y,3*ix+1-X)]]; a=A[k+N-n0]; t=a[np.ix_(iy,ix)]; t[q>0]=q[q>0]; a[np.ix_(iy,ix)]=t
    print(f,'yazıldı')
with open(sys.argv[2],'wb') as f:
    f.write(b'RAML'+struct.pack('<7I',1,w,h,nz,3,n0,len(K)))
    for k in K: e=k.encode(); f.write(struct.pack('<I',len(e))+e)
    f.write(A.astype('<u2').tobytes())
