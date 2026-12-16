#!/usr/bin/env bash
# Ön kol kaslarını kadının kesitlerinden baştan üretir (hacim, maske, ilk bölütleme, dirsek). Ana modele ve labels.bin'e dokunmaz.
set -euo pipefail
. "$(dirname "$0")/../ortak.sh"
O="$BETIK/onkol"; S="${ONKOL_CIKTI:-$ATOLYE/onkol}"
for f in on onsol ust ustsol kol; do [ -f "$S/$f.npy" ] || { "$PY" "$O/hacim.py"; break; }; done
"$PY" "$O/maske.py"
for y in sag sol; do echo "== $y ilk"; "$PY" "$O/onkol.py" $y; echo "== $y dirsek"; "$PY" "$O/dirsek.py" $y; done
