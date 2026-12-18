"""Boyun kaslarını ayırma betiklerinin ortak yolları ve kas listesi. Çıktılar data/raw/atolye/boyun/ altında (git dışı)."""
import importlib,os,sys
BETIK=os.path.dirname(os.path.abspath(__file__)); KOK=os.path.abspath(BETIK+'/../../..')+'/'; sys.path.insert(0,BETIK)
PNG=KOK+'data/raw/nlm-vhf/PNG_format/'
S=os.environ.get('BOYUN_CIKTI',KOK+'data/raw/atolye/boyun').rstrip('/')+'/'
# Tam çözünürlüklü hacim kutusu (kesit pikseli, 0,33 mm; x kişinin soluna, y öne) ve kesit aralığı.
X0,X1,Y0,Y1=540,1510,60,720; N0,N1=1140,1400
# Kas kodu -> (sağ FMA, sol FMA). Etiket: sağ = 2*i+1, sol = 2*i+2 (i = sıra). X: komşu doku/kas (yüzeyi yok, boşaltım).
KAS=[('SCM',13408,13409),('SPC',22728,22729),('SPV',22726,22727),('SA',13392,13393),('SM',13390,13391),('SP',13388,13389),
     ('LS',32540,32541),('SSC',22876,22877),('SSV',22874,22875),('LGC',22754,22756),('LGV',22757,22758),('ICC',22744,22745),
     ('TRD',33586,33587),('LCA',46309,46310),('DIG',46292,46293)]
KOD=[k for k,_,_ in KAS]
def etiket(kod,yan): return 2*KOD.index(kod)+(1 if yan=='R' else 2)
XL=255  # komşu (boşaltım) etiketi
def fma(l): i,r=divmod(l-1,2); return KAS[i][1+r]
def tohumlar(): return importlib.import_module(os.environ.get('BOYUN_TOHUM','tohum'))  # SCM+LS paketi: BOYUN_TOHUM=tohum_scm
ATLAS=os.environ.get('BOYUN_ATLAS',KOK+'data/raw/nlm-vhf/derived/muscle-split-work/atlas-v6.bin')
def atlas_index(p=ATLAS):
    """atlas-v6.bin (erkekten uyarlanmış kasların NLM ızgarasında vokselleri): anahtar -> kutu ve dosya konumu."""
    import numpy as np,struct
    m=np.memmap(p,dtype='u1',mode='r'); o=0; n,=struct.unpack_from('<I',m,o); o+=4; out={}
    for _ in range(n):
        l,=struct.unpack_from('<I',m,o); o+=4; k=bytes(m[o:o+l]).decode(); o+=l; v=struct.unpack_from('<8I',m,o); o+=32
        out[k]=dict(lo=v[0:3],dim=v[3:6],off=o); o+=v[3]*v[4]*v[5]
    return m,out
