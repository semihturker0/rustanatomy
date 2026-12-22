"""Colab paketi: <disa>/ (aktarim.rs çıktısı) + kadın derisi ve meme bezleri (önbellek female-parts.bin) -> <paket>/.
  python hazirla.py <disa> <female-parts.bin> <paket>
"""
import os
import shutil
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from coz import oku, yaz  # noqa: E402

disa, onbellek, paket = sys.argv[1:4]
os.makedirs(paket, exist_ok=False)
for f in ("kemik-erkek.bin", "kemik-kadin.bin", "benzerlik.tsv", "erkek.bin"):
    shutil.copy(os.path.join(disa, f), paket)
secilen = [p for p in oku(onbellek) if p[0] == "HRA:VH_F_skin" or "mammary" in p[0].lower()]
print("kadın:", [(k, len(p)) for k, _, p, _ in secilen])
assert any(p[0] == "HRA:VH_F_skin" for p in secilen), "kadın derisi yok"
yaz(os.path.join(paket, "kadin.bin"), secilen)
shutil.copy(os.path.join(os.path.dirname(os.path.abspath(__file__)), "coz.py"), paket)
shutil.copy(os.path.join(os.path.dirname(os.path.abspath(__file__)), "calistir.sh"), paket)
print("paket:", paket, sorted(os.listdir(paket)))
