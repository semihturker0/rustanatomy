#!/usr/bin/env bash
# Üst kol ve omuz kaslarını kadının kesitlerinden baştan üretir. Ana modele ve labels.bin'e dokunmaz (onu uygula.py yapar).
set -euo pipefail
. "$(dirname "$0")/../ortak.sh"
U="$BETIK/ustkol"; S="${USTKOL_CIKTI:-$ATOLYE/ustkol}"
[ -f "$S/hacim-R.npy" ] && [ -f "$S/hacim-L.npy" ] || "$PY" "$U/hacim.py"
for k in R L; do "$PY" "$U/ayir.py" $k; done
"$PY" "$U/teslim.py"
