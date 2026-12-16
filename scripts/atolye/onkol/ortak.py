"""Ön kol betiklerinin ortak yolları ve etiketleri. Çıktılar data/raw/atolye/onkol/ altında (git dışı)."""
import os,sys
BETIK=os.path.dirname(os.path.abspath(__file__)); KOK=os.path.abspath(BETIK+'/../../..')+'/'; sys.path.insert(0,BETIK)
PNG=KOK+'data/raw/nlm-vhf/PNG_format/'
S=os.environ.get('ONKOL_CIKTI',KOK+'data/raw/atolye/onkol').rstrip('/')+'/'
# Etiket = sıra+1. COP: atılan bölge. BRA, BIC (ve dirsek.py'de TRI, YOK) yalnız yarışan komşu.
AD=['ANC','ECU','EDM','EDC','ECR','BR','SUP','APL','EPL','FCU','FDP','FDS','FCR','PL','PT','FPL','PQ','BRA','BIC','ECL','COP']
# Yana göre dosya adı, hacimlerin x kökeni (y 130) ve ilk bölütlemenin başladığı kesit
ON={'sag':'on','sol':'onsol'}; UST={'sag':'ust','sol':'ustsol'}; ILK={'sag':'onkol','sol':'onkolsol'}; KX={'sag':200,'sol':1300}; KN={'sag':1520,'sol':1500}
