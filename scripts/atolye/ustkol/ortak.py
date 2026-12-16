"""Üst kol/omuz betiklerinin ortak yolları ve etiketleri. Çıktılar data/raw/atolye/ustkol/ altında (git dışı)."""
import importlib,os,sys
BETIK=os.path.dirname(os.path.abspath(__file__)); KOK=os.path.abspath(BETIK+'/../../..')+'/'; sys.path.insert(0,BETIK)
PNG=KOK+'data/raw/nlm-vhf/PNG_format/'
S=os.environ.get('USTKOL_CIKTI',KOK+'data/raw/atolye/ustkol').rstrip('/')+'/'
# Var olan ön kol bölütlemesi (onkol.npy, onkolsol.npy) ve dirsek çalışmasının sağ hacmi (brachialisten BR ucunu çıkarmak için).
ONKOL=os.environ.get('USTKOL_ONKOL',KOK+'data/raw/nlm-vhf/derived/muscle-split-work/calisma').rstrip('/')+'/'
DIRSEK=os.environ.get('USTKOL_DIRSEK',KOK+'data/raw/atolye/ustkol/girdi/dirsek_sag.npy')
AD=['BRA','BL','BS','LON','LAT','MED','CB','DC','DA','DS','BR','ECL','X']  # etiket = sıra+1; ilk 10'unun yüzeyi üretilir, X komşu kaslar
X0={'R':190,'L':1300}; NB=1230  # hacim-{R,L}.npy kökeni: x, kesit (y 60)
def tohumlar(k): return importlib.import_module('tohum_'+k)
