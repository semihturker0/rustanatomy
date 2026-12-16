"""Sol-sağ simetri denetimi. Kullanım: simetri.py <assets klasörü> <çıktı.tsv> [--erkek]
Sağ parça orta düzlemde aynalanır, solla karşılaştırılır: yer farkı (olduğu gibi), şekil farkı (rijit ICP sonrası), hacim oranı."""
import sys,json,struct,re,numpy as np
from multiprocessing import Pool
from scipy.spatial import cKDTree
A=sys.argv[1]; parts={p['fma']:p for p in json.load(open(A+'/parts.json'))}
def glb(f):
    b=open(f,'rb').read(); n=struct.unpack_from('<I',b,12)[0]; j=json.loads(b[20:20+n]); B=b[28+n:]; out={}
    def acc(i):
        a=j['accessors'][i]; v=j['bufferViews'][a['bufferView']]; t={5126:'<f4',5123:'<u2',5125:'<u4',5121:'u1'}[a['componentType']]; c={'VEC3':3,'SCALAR':1,'VEC4':4}[a['type']]
        assert 'byteStride' not in v or v['byteStride']==np.dtype(t).itemsize*c
        return np.frombuffer(B,t,a['count']*c,v.get('byteOffset',0)+a.get('byteOffset',0)).reshape(-1,c)
    for nd in j['nodes']:
        if 'mesh' not in nd: continue
        assert not {'matrix','translation','rotation','scale'}&set(nd),nd
        P=[];T=[];o=0
        for pr in j['meshes'][nd['mesh']]['primitives']:
            v=acc(pr['attributes']['POSITION']).astype(float)*1000; P.append(v); T.append(acc(pr['indices']).reshape(-1,3).astype(int)+o); o+=len(v)
        out[nd['name']]=(np.vstack(P),np.vstack(T))
    return out
def orn(p,t,n=3000):
    a=p[t]; c=np.cross(a[:,1]-a[:,0],a[:,2]-a[:,0]); w=np.linalg.norm(c,axis=1); r=np.random.default_rng(1); i=r.choice(len(t),n,p=w/w.sum()); u=r.random((n,2)); m=u.sum(1)>1; u[m]=1-u[m]
    return a[i,0]+u[:,:1]*(a[i,1]-a[i,0])+u[:,1:]*(a[i,2]-a[i,0])
def hac(p,t): a=p[t]-p.mean(0); return abs(np.einsum('ij,ij->i',a[:,0],np.cross(a[:,1],a[:,2])).sum()/6000)
def uz(a,b): return (cKDTree(b).query(a)[0].mean()+cKDTree(a).query(b)[0].mean())/2
def icp(a,b):
    a=a+b.mean(0)-a.mean(0); k=cKDTree(b)
    for _ in range(40):
        q=b[k.query(a)[1]]; ca,cq=a.mean(0),q.mean(0); U,_,V=np.linalg.svd((a-ca).T@(q-cq)); d=np.sign(np.linalg.det(V.T@U.T)); R=V.T@np.diag([1,1,d])@U.T; a=(a-ca)@R.T+cq
    return a
def ad(k):
    p=parts.get(k) or parts.get(k.split(':')[-1]); s=((p or {}).get('name') or k)
    return s
def ciftler(M):
    L,R={},{}
    for k in M:
        s=ad(k); t=re.sub(r'(?i)(?<![a-z])(left|right)(?![a-z])','@',s)
        if t==s: continue
        (L if re.search(r'(?i)(?<![a-z])left(?![a-z])',s) else R).setdefault(t,[]).append(k)
    return [(t,L[t][0],R[t][0]) for t in L if t in R and len(L[t])==len(R[t])==1],len(L),len(R)
def olc(g):
    (pa,ta),(pb,tb),o=g; a=orn(pa,ta); a[:,0]=2*o-a[:,0]; b=orn(pb,tb); e=a.mean(0)-b.mean(0); vl,vr=hac(pb,tb),hac(pa,ta)
    return uz(a,b),uz(icp(a,b),b),*e,vl,vr,vl/vr if vr else 0
if __name__=='__main__':
    out=open(sys.argv[2],'w'); out.write('beden\tsistem\tkas\tsol\tsağ\tyer_mm\tşekil_mm\tdx\tdy\tdz\thacim_sol\thacim_sağ\toran\n')
    with Pool(4) as H:
        for beden,d in(('kadın','female/'),('erkek','')):
            if beden=='erkek' and '--erkek' not in sys.argv: continue
            for sis in('skeletal','muscular'):
                M=glb(f'{A}/models/{d}{sis}.glb'); C,nl,nr=ciftler(M)
                if sis=='skeletal': o=np.median([(orn(*M[l]).mean(0)[0]+orn(*M[r]).mean(0)[0])/2 for _,l,r in C])
                X=H.map(olc,[(M[r],M[l],o) for _,l,r in C],4)
                for (t,l,r),x in zip(C,X): out.write('\t'.join([beden,sis,t,l,r]+['%.2f'%v for v in x])+'\n')
                X=np.array(X); print(beden,sis,'çift',len(X),'yer ortanca %.1f %%90 %.1f | şekil ortanca %.1f %%90 %.1f | hacim farkı >%%25: %d'%(*np.percentile(X[:,0],[50,90]),*np.percentile(X[:,1],[50,90]),(abs(np.log(X[:,7]))>np.log(1.25)).sum()))
