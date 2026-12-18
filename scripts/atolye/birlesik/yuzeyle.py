# yuzeyle.py <hacim.npy> <hacim.json> <çıktı klasörü> [FMA,...] : etiket hacmi (u1, n,y,x) -> kas başına STL (NLM mm).
# json: {"koken":{"x":..,"y":..,"n":..}, "adim_mm":{"x":0.33,"y":0.33,"n":1}, "etiket":{"1":{"ad":"ANC","fma":"FMA37705"},...}}
# Kalın gövdede etiketyaz2.py'nin yumuşatması (1.6,3,3); ince yerde (tendon, yarıçap < ~3 mm) daha azı, yoksa kaybolur.
import numpy as np,json,os,sys
from scipy import ndimage as nd, sparse
from skimage import measure
A=np.load(sys.argv[1],mmap_mode='r'); J=json.load(open(sys.argv[2])); Y=sys.argv[3]; os.makedirs(Y,exist_ok=True)
ist=sys.argv[4].split(',') if len(sys.argv)>4 else None; X0,Y0,N0=[J['koken'][k] for k in('x','y','n')]
kutu=nd.find_objects(np.asarray(A))
def yap(oge):
    l,e=oge
    l=int(l); f=e.get('fma')
    if not f or (ist and f not in ist) or l>len(kutu) or kutu[l-1] is None or e.get('yuzey') is False: return
    s=kutu[l-1]; q=np.pad(np.asarray(A[s])==l,10); z0,y0,x0=[t.start-10 for t in s]
    # küçük kopuklukları köprüle, sonra en büyük parça + ona değmeyen büyük parçaları bildir
    q|=nd.binary_closing(q,np.ones((5,3,3))); lb,c=nd.label(q,np.ones((3,3,3))); sz=np.bincount(lb.ravel()); sz[0]=0; m=sz.argmax()
    at=[(int(v),int(np.nonzero((lb==i).any((1,2)))[0][0]+z0+N0)) for i,v in enumerate(sz) if i!=m and v>150]
    q=lb==m
    if q.sum()*.33*.33<500: print('küçük',e['ad'],f); return
    k=q.astype('f4'); kalin=np.stack([nd.distance_transform_edt(t) for t in q])>8; w=nd.binary_dilation(kalin,np.ones((1,3,3)),iterations=7).astype('f4'); w=nd.gaussian_filter(w,(3,3,3))
    alan=lambda k: w*nd.gaussian_filter(k,(1.6,3,3))/.42+(1-w)*nd.gaussian_filter(k,(1.3,1.2,1.2))/.45
    g=alan(k); kopru=[]
    for _ in range(6):   # etikette bitişik ama kesitler arasında hızlı kayan ince yer yumuşatınca kopuyor: yalnız orada kalınlaştır
        lb,c=nd.label(g>1.02); sz=np.bincount(lb.ravel()); sz[0]=0; i=sz.argsort()[::-1]
        if c<2 or sz[i[1]]<150: break
        d=[nd.distance_transform_edt(lb!=j,sampling=(3,1,1)) for j in i[:2]]; t=d[0]+d[1]; b=(t<t.min()+8)&nd.binary_dilation(q,np.ones((3,3,3)),iterations=2); zz=np.nonzero(b.any((1,2)))[0]
        kopru.append((int(zz[0]+z0+N0),int(zz[-1]+z0+N0),int(b.sum()))); k=np.maximum(k,nd.binary_dilation(b,np.ones((3,3,3))).astype('f4')*1.15); g=alan(k)
    v,t,_,_=measure.marching_cubes(g[:,::2,::2],1,spacing=(1,2,2)); N=len(v)
    ed=np.r_[t[:,[0,1]],t[:,[1,2]],t[:,[2,0]]]; M=sparse.coo_matrix((np.ones(2*len(ed)),(np.r_[ed[:,0],ed[:,1]],np.r_[ed[:,1],ed[:,0]])),(N,N)).tocsr(); M.data[:]=1; dg=np.asarray(M.sum(1)).ravel()
    # yalnız en büyük yüzey bileşeni
    nc,cl=sparse.csgraph.connected_components(M,False); b=np.bincount(cl).argmax(); t=t[cl[t[:,0]]==b]
    p=np.c_[(v[:,2]+x0+X0+.5)*.33,(v[:,1]+y0+Y0+.5)*.33,v[:,0]+z0+N0]
    for _ in range(12):
        for h in(.5,-.53): p=p+h*((M@p)/dg[:,None]-p)
    T=p[t]; vol=np.einsum('ij,ij->i',T[:,0],np.cross(T[:,1],T[:,2])).sum()/6
    r=np.zeros(len(t),dtype=np.dtype([('n','<f4',3),('v','<f4',(3,3)),('a','<u2')])); r['v']=T if vol<0 else T[:,::-1]   # (x,y,n) sol elli
    open(os.path.join(Y,f+'.stl'),'wb').write(b'\0'*80+len(t).to_bytes(4,'little')+r.tobytes())
    print('yüzey',e['ad'],f,len(t),'etiket %.1f yüzey %.1f cm3 (x1.0138^3)'%(q.sum()*.33*.33*1.0138**3/1000,abs(vol)*1.0138**3/1000),'n %.0f..%.0f'%(T[...,2].min(),T[...,2].max()),'atılan (voksel,n)',at,'köprü (n,n,voksel)',kopru,flush=True)
from concurrent.futures import ThreadPoolExecutor
list(ThreadPoolExecutor(int(os.environ.get('YUZEY_IS',4))).map(yap,J['etiket'].items()))   # YUZEY_IS=1: daha az bellek, sonuç aynı
