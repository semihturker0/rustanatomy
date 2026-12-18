"""Birleştirme betiklerinin ortak yolları (kol_duzelt.py). Hacim ve nlm yolları kos.sh'de, argümanla verilir."""
import os,sys
BETIK=os.path.dirname(os.path.abspath(__file__)); KOK=os.path.abspath(BETIK+'/../../..')+'/'; sys.path.insert(0,BETIK)
# onkol/kos.sh çıktısı renk hacimleri (on.npy, onsol.npy; n 1500..1745, y 130'dan, x 200 / 1300'den)
ONKOL=os.environ.get('ONKOL_CIKTI',KOK+'data/raw/atolye/onkol').rstrip('/')+'/'
