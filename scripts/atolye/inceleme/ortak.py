"""Ön kol hacimleri: kökenler W/calisma betiklerinden (onkol.py, onkolsol.py, etiketyaz2.py). Yalnız okur."""
import numpy as np,hashlib,os
KOK=os.path.abspath(os.path.dirname(os.path.abspath(__file__))+'/../../..')+'/'
W=KOK+'data/raw/nlm-vhf/derived/muscle-split-work/calisma/'; VERI=KOK+'data/raw/atolye/inceleme/'
AD=['ANC','ECU','EDM','EDC','ECR','BR','SUP','APL','EPL','FCU','FDP','FDS','FCR','PL','PT','FPL','PQ','BRA','BIC','ECL','COP']
UZUN=dict(ANC='anconeus',ECU='extensor carpi ulnaris',EDM='extensor digiti minimi',EDC='extensor digitorum',ECR='extensor carpi radialis brevis',BR='brachioradialis',SUP='supinator',APL='abductor pollicis longus',EPL='extensor pollicis longus',FCU='flexor carpi ulnaris',FDP='flexor digitorum profundus',FDS='flexor digitorum superficialis',FCR='flexor carpi radialis',PL='palmaris longus',PT='pronator teres',FPL='flexor pollicis longus',PQ='pronator quadratus',BRA='brachialis',BIC='biceps brachii',ECL='extensor carpi radialis longus',COP='(atılan bölge)')
# yan: (renk dosyası, renk n0, etiket dosyası, etiket n0, x0, y0)
K=dict(sag=('on.npy',1500,VERI+'etiket-sag.npy',1500,200,130),sol=('onsol.npy',1500,VERI+'etiket-sol.npy',1500,1300,130))
def yukle(yan):
    r,rn,e,en,x,y=K[yan]; R=np.load(W+r,mmap_mode='r'); E=np.load(e,mmap_mode='r'); d=np.nonzero(E.reshape(len(E),-1).any(1))[0]
    s=hashlib.sha256(open(e,'rb').read()).hexdigest()[:12]
    # Görüntü kola kırpılır; x,y tam kesitin pikseli olarak kalır.
    m=np.asarray(E).any(0); j=np.nonzero(m.any(1))[0]; i=np.nonzero(m.any(0))[0]; c=45
    j1,j2,i1,i2=max(0,j[0]-c),min(m.shape[0],j[-1]+c),max(0,i[0]-c),min(m.shape[1],i[-1]+c); R=R[:,j1:j2,i1:i2]; E=E[:,j1:j2,i1:i2]; x+=int(i1); y+=int(j1)
    return dict(R=R,E=E,rn=rn,en=en,x0=x,y0=y,n1=int(d[0])+en,n2=int(d[-1])+en,surum=s)
