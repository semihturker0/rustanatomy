"""Tendon (ön kol alt ucu, bilek) betiklerinin ortak yolları. Çıktılar data/raw/atolye/tendon/ altında (git dışı)."""
import os,sys
BETIK=os.path.dirname(os.path.abspath(__file__)); KOK=os.path.abspath(BETIK+'/../../..')+'/'; sys.path.insert(0,BETIK)
PNG=KOK+'data/raw/nlm-vhf/PNG_format/'
S=os.environ.get('TENDON_CIKTI',KOK+'data/raw/atolye/tendon').rstrip('/')+'/'
# onkol/kos.sh çıktıları: renk hacimleri (on.npy, onsol.npy) ve ilk bölütleme (onkol.npy, onkolsol.npy)
ONKOL=os.environ.get('TENDON_ONKOL',KOK+'data/raw/atolye/onkol').rstrip('/')+'/'
D=S+'teslim/'  # birlesik.py çıktısı: on-kol-{sag,sol}.{npy,json}
