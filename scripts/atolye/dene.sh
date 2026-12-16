#!/usr/bin/env bash
# Tek kas denemesi: tam hattı beklemeden yalnız verilen kasları yeniden üretir, ölçer ve önce/sonra çizer.
#   scripts/atolye/dene.sh FMA34682 FMA34683
#   scripts/atolye/dene.sh "right deltoid"        ad parçaları (parts.json'daki İngilizce ad; bütün kelimeler geçmeli)
#   scripts/atolye/dene.sh --cizme hepsi          çizmeden, kadının kesitinden gelen bütün kaslar
# Girdi: son tam hattın önbelleği (assets/debug) + nlm-yuzey/ ve labels.bin (RUSTANATOMY_NLM_DIR ile değiştirilebilir).
# Çıktı: data/raw/atolye/dene/{deneme.json,once.glb,sonra.glb,resim.png}. Ana modele dokunmaz.
# Kemik yerleşimi, duruş ya da erkekten uyarlama kodu değiştiyse önce tam.sh gerekir (dene.rs başlığı).
set -euo pipefail
. "$(dirname "$0")/ortak.sh"
CIZ=1; [ "${1:-}" = --cizme ] && { CIZ=0; shift; }
[ $# -gt 0 ] || { sed -n '2,9p' "$0"; exit 2; }
VARLIK="${ATOLYE_ASSETS:-$KOK/assets}"; C="${ATOLYE_CIKTI:-$ATOLYE/dene}"; mkdir -p "$C"
mapfile -t F < <("$PY" "$BETIK/ad.py" "$VARLIK/parts.json" "$@")
[ ${#F[@]} -gt 0 ] || { echo "eşleşen kas yok: $*" >&2; exit 1; }
cargo build -q --release -p anatomy-prep
"$HEDEF" dene data/raw "$VARLIK" "$C" "${F[@]}" | sed -n '/^FMA/,$p'
if [ $CIZ = 1 ] && [ "${F[0]}" != hepsi ]; then
  "$BLENDER" --python "$BETIK/ciz.py" -- "$C/once.glb" "$C/sonra.glb" "$VARLIK/models/female/skeletal.glb" "$C" "deneme=$(IFS=,; echo "${F[*]}")" > "$C/ciz.log" 2>&1
  "$PY" "$BETIK/birlestir_resim.py" "$C" deneme "$C/resim.png" && echo "resim: $C/resim.png"
fi
