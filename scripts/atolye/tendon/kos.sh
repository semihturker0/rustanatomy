#!/usr/bin/env bash
# Ön kolun alt ucunu ve bilekteki tendonları (n >= 1600) kadının kesitlerinden baştan üretir; ilk bölütlemeyle birleştirip
# teslim/on-kol-{sag,sol}.{npy,json} yazar. Ana modele ve labels.bin'e dokunmaz (onu ../birlesik/kos.sh yapar). Önce ../onkol/kos.sh.
set -euo pipefail
. "$(dirname "$0")/../ortak.sh"
O="$BETIK/tendon"; S="${TENDON_CIKTI:-$ATOLYE/tendon}"; export OMP_NUM_THREADS="${OMP_NUM_THREADS:-2}"
[ -f "$S/elsag.npy" ] && [ -f "$S/elsol.npy" ] || "$PY" "$O/elhacim.py"
"$PY" "$O/tamkol.py"
for y in sol sag; do echo "== $y"; "$PY" -u -W ignore "$O/bolal.py" $y; done
"$PY" "$O/birlesik.py"
