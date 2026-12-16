#!/usr/bin/env bash
# Beğenilen tam hattı ana modele koyar; eskisini yedekler. Commit atmaz, GitHub'a bir şey göndermez.
#   scripts/atolye/yayinla.sh <ad>
set -euo pipefail
. "$(dirname "$0")/ortak.sh"
H="$ATOLYE/hat/${1:?ad}"; Y="$ATOLYE/yayin"; [ -f "$H/karne.json" ] || { echo "eksik hat: $H" >&2; exit 1; }
B="$ATOLYE/yedek/$(date +%Y%m%d-%H%M%S)"; mkdir -p "$B" "$Y" "$ATOLYE/inceleme"
cp -r assets/models assets/parts.json assets/terms.json "$B/"; cp -r "$Y" "$B/yayin"
cp -r "$H/assets/." assets/
cp "$H"/{hat.log,karne.json,simetri.tsv,ozet.md} "$Y/"; echo "$1 $(date '+%F %T')" > "$Y/ad.txt"; cp "$H/karne.json" "$ATOLYE/inceleme/karne.json"
echo "yayınlandı: $1 (eski model: $B)"
