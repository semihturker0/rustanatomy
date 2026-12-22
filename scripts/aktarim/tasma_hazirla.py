"""Taşma paketi: iki beden, iskelet = yalnız gerçek kemik (bağ, zar, kıkırdak, disk, menisküs 'skeletal_diger' olur, kısıta girmez).
  python tasma_hazirla.py <erkek.bin> <kadin-son.bin> <bp3d isa_parts_list_e.txt> <paket>
"""
import os
import re
import shutil
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from coz import oku, yaz  # noqa: E402

erkek, kadin, liste, paket = sys.argv[1:5]
ad = {}
for l in open(liste, encoding="utf-8"):
    a = l.rstrip("\n").split("\t")
    ad.setdefault(a[0], a[-1])
KEMIK_DEGIL = re.compile(r"ligament|membrane|cartilage|dis[ck]|menisc|capsule|fascia|tendon|retinacul|septum|aponeuros|labrum|pulposus|syndesmos", re.I)


def isim(k):
    m = re.search(r"FMA\d+", k)
    return ad.get(m.group(0), k) if m else k


def ayir(P):
    out, diger = [], []
    for k, s, p, i in P:
        if s == "skeletal" and KEMIK_DEGIL.search(isim(k) + " " + k):
            s = "skeletal_diger"
            diger.append(isim(k))
        out.append((k, s, p, i))
    return out, diger


os.makedirs(paket, exist_ok=False)
for girdi, cikti in ((erkek, "erkek-beden.bin"), (kadin, "kadin-beden.bin")):
    P, diger = ayir(oku(girdi))
    print(cikti, "kemik dışı:", len(diger), sorted(set(diger))[:12], "...")
    yaz(os.path.join(paket, cikti), P)
# Deri genişletilecek kaslar (23 Ara 2026): VHF bacak kasları, VHF'de olmayan ayak kasları, kirişler (adapt.rs vhf_eksik, kiris_vhf).
AYAK = re.compile(r"foot| toe|hallucis brevis|digitorum brevis|quadratus plantae|abductor hallucis|adductor hallucis|fibularis brevis|"
                  r"fibularis tertius|lumbrical|plantar inteross|dorsal inteross|tibialis anterior|tibialis posterior|extensor digitorum longus|"
                  r"extensor hallucis longus|flexor digitorum longus|flexor hallucis longus|fibularis longus", re.I)
gen = [k for k, s, p, i in oku(os.path.join(paket, "kadin-beden.bin"))
       if s == "muscular" and (k.startswith("VHF:") and "_Muscle_" in k or k.startswith("MALE:") and AYAK.search(isim(k)) and "hand" not in isim(k))]
open(os.path.join(paket, "genislet.txt"), "w").write("\n".join(gen) + "\n")
print("deri genişletilecek kas:", len(gen))
d = os.path.dirname(os.path.abspath(__file__))
for f in ("coz.py", "tasma.py"):
    shutil.copy(os.path.join(d, f), paket)
shutil.copy(os.path.join(d, "calistir_tasma.sh"), os.path.join(paket, "calistir.sh"))
print("paket:", sorted(os.listdir(paket)))
