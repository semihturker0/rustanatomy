#!/usr/bin/env bash
# Tek komut: tam hat -> simetri -> karne -> önce/sonra özeti -> çizimler. Ana modele dokunmaz.
#   scripts/atolye/tam.sh <ad> [--cizme]
# Çıktı: data/raw/atolye/hat/<ad>/ (assets/, hat.log, simetri.tsv, karne.json, ozet.md, resim-*.png)
# Karşılaştırma: data/raw/atolye/yayin (son yayınlanan). Beğenilirse: scripts/atolye/yayinla.sh <ad>
set -euo pipefail
. "$(dirname "$0")/ortak.sh"
AD="${1:-}"; [[ "$AD" =~ ^[A-Za-z0-9_-]+$ ]] || { sed -n '2,6p' "$0"; exit 2; }
H="$ATOLYE/hat/$AD"; Y="$ATOLYE/yayin"; [ ! -e "$H" ] || { echo "var: $H (başka ad ver)" >&2; exit 1; }
mkdir -p "$H/assets"; s() { echo "[$(date +%T)] $*"; }
cargo build -q --release -p anatomy-prep
cp "$HEDEF" "$H/anatomy-prep"   # sonraki derleme çalışan hattı etkilemesin
# Aynı anda en çok 2 hat.
while :; do for i in 1 2; do exec 9>"$ATOLYE/yuva$i.kilit"; flock -n 9 && break 2; done; sleep 5; done
s "tam hat başladı (günlük: $H/hat.log)"
"$H/anatomy-prep" data/raw "$H/assets" > "$H/hat.log" 2>&1 || { s "HAT BAŞARISIZ"; tail -5 "$H/hat.log"; exit 1; }
exec 9>&-; rm "$H/anatomy-prep"
s "simetri ve karne"
"$PY" "$BETIK/simetri.py" "$H/assets" "$H/simetri.tsv" > "$H/simetri.log"
E=(); [ -f "$Y/karne.json" ] && E=("$Y/karne.json")
"$PY" "$BETIK/karne.py" "$H/simetri.tsv" "$H/hat.log" "$H/karne.json" "${E[@]}" > "$H/karne.log"
E=(); [ -f "$Y/karne.json" ] && E=("$Y")
"$PY" "$BETIK/ozet.py" "$H" "${E[@]}"
if [ "${2:-}" != --cizme ] && [ -f "$KOK/assets/models/female/muscular.glb" ]; then
  s "çizim"
  "$BLENDER" --python "$BETIK/ciz.py" -- "$KOK/assets/models/female/muscular.glb" "$H/assets/models/female/muscular.glb" "$H/assets/models/female/skeletal.glb" "$H" \
    omuz=34680,34681,34682,34683,34684,34685 \
    ustkol=37665,37666,37668,37669,37684,37685,37686,37687,37695,37696,37697,37698,37699,37700 \
    onkol=37705,37706,38454,38455,38460,38461,38463,38464,38470,38471,38479,38480,38482,38484,38486,38487,38495,38496,38498,38499,38501,38502,38504,38505,38507,38508,38513,38514,38516,38517,38522,38523,38560,38561,38619,38620 \
    beden=beden > "$H/ciz.log" 2>&1 || { s "ÇİZİM BAŞARISIZ"; tail -5 "$H/ciz.log"; exit 1; }
  for t in omuz ustkol onkol beden; do "$PY" "$BETIK/birlestir_resim.py" "$H" $t "$H/resim-$t.png"; done
fi
s "bitti: $H"
