"""onkol.py sag|sol: ilk bölütleme, zar çizgilerinden 3B havza, kas başına tohum -> onkol.npy (n 1520..) / onkolsol.npy (n 1500..)."""
import numpy as np,sys,warnings; warnings.filterwarnings('ignore')
from scipy import ndimage as nd
from skimage import segmentation,filters,morphology
from ortak import *
from tohum import T,AYNA,EK,SIL
yan=sys.argv[1]; sag=yan=='sag'; N0=KN[yan]; X0=KX[yan]; Y0=130; V=np.load(S+ON[yan]+'.npy').astype('f4'); lv=sorted(T); nok={}
if sag: V=V[20:212]
RR,tt=map(np.array,AYNA)
for a,c in zip(lv,lv[1:]):
    for m in AD:
        P,Q=T[a].get(m,[]),T[c].get(m,[])
        for n in (range(a,c+1) if sag else np.arange(a,c,.5)):
            t=(n-a)/(c-a); pts=[]
            if P and Q:
                A,B=(P,Q) if len(P)>=len(Q) else (Q,P); w=t if len(P)>=len(Q) else 1-t
                for p in A: q=min(B,key=lambda q:(p[0]-q[0])**2+(p[1]-q[1])**2); pts.append((p[0]*(1-w)+q[0]*w,p[1]*(1-w)+q[1]*w))
            elif P and t<.25: pts=P
            elif Q and t>.75: pts=Q
            for x,y in pts:
                if sag: nok.setdefault(n,[]).append((m,x,y))
                else: u=RR@np.array([-x*.33,y*.33,n])+tt; nok.setdefault(int(round(u[2])),[]).append((m,u[0]/.33,u[1]/.33))
if sag:
    km=np.load(S+'kolmaske.npy')[N0-1380:N0-1380+V.shape[0]]; arm=np.kron(km,np.ones((1,2,2),bool)); pad=np.zeros(V.shape[:3],bool); pad[:]=arm[:,10:780,10:530]
else:
    # kol maskesi (gövdeden ayır)
    H=nd.gaussian_filter(V[:,::4,::4],(1,1,1,0)); body=(H[...,0]>H[...,2]+3)&(H[...,0]>34)
    for k in range(len(body)): body[k]=nd.binary_opening(nd.binary_fill_holes(body[k]),np.ones((3,3)))
    mm=np.zeros(body.shape,'i2'); yy,xx=np.ogrid[:body.shape[1],:body.shape[2]]; ns=sorted(nok)
    for k in range(len(body)):
        n=min(ns,key=lambda q:abs(q-(k+N0))); c=np.mean([(x,y) for _,x,y in nok[n]],0); mm[k][(np.hypot(yy-(c[1]-Y0)/4,xx-(c[0]-X0)/4)<6)&body[k]]=1; mm[k][:,:3][body[k][:,:3]]=2
    arm=segmentation.watershed(-nd.distance_transform_edt(body,sampling=(50,1,1)),mm,mask=body)==1
    pad=np.kron(arm,np.ones((1,4,4),bool))[:,:V.shape[1],:V.shape[2]]; pad=np.pad(pad,((0,0),(0,V.shape[1]-pad.shape[1]),(0,V.shape[2]-pad.shape[2])))
R,g,b=[nd.gaussian_filter(V[...,c],(.4,.9,.9)) for c in range(3)]
kas=pad&(R<128)&(R>b+10)&(R>30); kas=nd.binary_opening(kas,np.ones((1,4,4)))
for k in range(len(kas)): kas[k]=morphology.remove_small_objects(kas[k],250)
L=g+.5*b; Z=np.zeros_like(L)
for k in range(len(L)): Z[k]=filters.sato(L[k],sigmas=(1,1.6,2.6),black_ridges=False)
Z=np.clip(Z/np.percentile(Z[kas],98),0,1); Z=nd.gaussian_filter(Z,(.8,0,0))
mk=np.zeros(kas.shape,'i4'); yy,xx=np.ogrid[:kas.shape[1],:kas.shape[2]]
def koy(n,m,x,y,r):
    k=n-N0
    if 0<=k<len(kas): d=(np.hypot(xx-(x-X0),yy-(y-Y0))<r)&kas[k]&(Z[k]<.5); mk[k][d]=AD.index(m)+1
for n,l in nok.items():
    for m,x,y in l:
        if sag or not any(m==q and lo<=n<=hi for q,lo,hi in SIL): koy(n,m,x,y,5 if sag else 4)
for m,p in ([] if sag else EK):   # elle çizgi aynalananı ezer
    p=np.array(p,float)
    for n in range(int(p[0,0]),int(p[-1,0])+1): koy(n,m,np.interp(n,p[:,0],p[:,1]),np.interp(n,p[:,0],p[:,2]),6)
dt=np.stack([nd.distance_transform_edt(k&(z<.35)) for k,z in zip(kas,Z)]); dt=np.minimum(dt,18)/18
W=segmentation.watershed(nd.gaussian_filter(Z,(.3,.5,.5))*1.0-.35*dt,mk,mask=kas,compactness=0)
f=(1600 if sag else 1588)-N0; W[:f][W[:f]==AD.index('FPL')+1]=AD.index('PT')+1
W[:2]=0; W[(1709 if sag else 1686)-N0:]=0
out=np.zeros_like(W,'u1')
for l in range(1,len(AD)+1):
    m=nd.gaussian_filter((W==l).astype('f4'),(2.5,2.2,2.2))>.5; lab,c=nd.label(m)
    if c: s=np.bincount(lab.ravel()); s[0]=0; m=np.isin(lab,np.nonzero(s>.3*s.max())[0]); out[m&(out==0)]=l; z=np.nonzero(m)[0]; print(AD[l-1],'%.1f cm3'%(m.sum()*.33*.33*1.0138**3/1000),'n',z.min()+N0,z.max()+N0)
np.save(S+ILK[yan]+'.npy',out)
