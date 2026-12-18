#!/usr/bin/env bash
# Boyun kaslarını kesitlerden ayırır ve verilen nlm klasörüne işler: kos.sh <nlm klasörü> [--yuzey FMA,...]
# Taban: <nlm klasörü>/labels.bin (yerinde değişir; önce kopyasını al). Çıktı: $BOYUN_CIKTI/{hacim,etiket}.npy (git dışı).
set -euo pipefail
B="$(cd "$(dirname "$0")" && pwd)"; . "$B/../ortak.sh"; cd "$B"
[ -f "${BOYUN_CIKTI:-$ATOLYE/boyun}/hacim.npy" ] || "$PY" hacim.py
"$PY" ayir.py "$1/labels.bin"
"$PY" uygula.py "$@"
