#!/usr/bin/env bash
# MuscleMap tüm vücut v1.4 ile kadının BT'sinde kas segmentasyonu (rustanatomy).
# Colab işçisinde `bash calistir.sh` olarak çalışır; çıktı $CIKTI klasörüne yazılır.
# Kaynak: scripts/colab/musclemap_kadin_bt.ipynb (Drive yerine $CIKTI).
set -euo pipefail

: "${CIKTI:?CIKTI tanımlı değil}"
mkdir -p "$CIKTI"
export MPLBACKEND=Agg   # Colab Jupyter arka ucu (matplotlib_inline) iş ortamına sızıyor
OVERLAP="${OVERLAP:-90}"   # MuscleMap varsayılanı %90 (en iyi kalite)
MUSCLEMAP_COMMIT=35a2138a4a3a63be713bae5584632ffc6433b960   # 25 Eki 2026, v1.4
BONEHUB_REV=9cdfccfc74a42ea657c2adf055513e6371239f49
CT_URL="https://huggingface.co/datasets/BoneHub/visible-human-3d-models/resolve/$BONEHUB_REV/visible_human_3d_models/CT/Image/02_Female.nii.gz"
CT_SHA256=638c569c9a702a6c7b3f50e36fe4be8ef7acc2ab0c53d960ad19418d7f00d979
ZENODO=https://zenodo.org/api/records/21929873/files
declare -A WEIGHTS=(
  [contrast_agnostic_wholebody_model.pth]=910b722aeb641c380404c99ec6d1af97
  [contrast_agnostic_wholebody_model.json]=b586ac488b2e40a4e8624a9a1c52d6b5
  [LICENSE]=e388417c03884fc1359c86602aa735f4
)
IS="$(mktemp -d "${TMPDIR:-/tmp}/mm.XXXXXX")"
ENV="$IS/mm-env"; KOD="$IS/MuscleMap"; VERI="$IS/veri"; OUT="$IS/cikti"
mkdir -p "$VERI" "$OUT"

echo "== 1) GPU"
nvidia-smi --query-gpu=name,memory.total,driver_version --format=csv,noheader

echo "== 2) MuscleMap kurulumu (Python 3.11 uv ortamı)"
command -v uv >/dev/null || pip install -q uv
env | grep -E '^(UV_|VIRTUAL_ENV|PYTHON)' || true
uv venv -q --python 3.11 --managed-python "$ENV" || uv venv -q --python 3.11 "$ENV"
"$ENV/bin/python" -V
git clone -q https://github.com/MuscleMap/MuscleMap.git "$KOD"
git -C "$KOD" checkout -q "$MUSCLEMAP_COMMIT"
( cd "$KOD" && uv pip install -q --python "$ENV/bin/python" -e . )
"$ENV/bin/python" -c "import torch;print('torch',torch.__version__,'cuda',torch.cuda.is_available(),torch.cuda.get_device_name(0) if torch.cuda.is_available() else '')"
"$ENV/bin/python" -c "import torch,sys;sys.exit(0 if torch.cuda.is_available() else 'torch GPU görmüyor')"
"$ENV/bin/mm_segment" -h || true

echo "== 3) Veri indirme ve özet denetimi"
curl -fsSL --retry 3 -o "$VERI/02_Female.nii.gz" "$CT_URL"
echo "$CT_SHA256  $VERI/02_Female.nii.gz" | sha256sum -c -
for ad in "${!WEIGHTS[@]}"; do
  curl -fsSL --retry 3 -o "$VERI/$ad" "$ZENODO/$ad/content"
  echo "${WEIGHTS[$ad]}  $VERI/$ad" | md5sum -c -
done
echo "BT ve ağırlıklar doğrulandı"

echo "== 4) Segmentasyon (overlap %$OVERLAP)"
T0=$(date +%s)
( cd "$IS" && "$ENV/bin/mm_segment" -i "$VERI/02_Female.nii.gz" -m "$VERI/contrast_agnostic_wholebody_model.pth" \
    -o "$OUT" -g Y -s "$OVERLAP" ) 2>&1 | tee "$CIKTI/mm_segment.log"
SURE=$(( $(date +%s) - T0 ))
echo "süre: $((SURE / 60)) dk"
ls -la "$OUT"
[ -n "$(ls -A "$OUT")" ] || { echo "HATA: segmentasyon çıktısı boş"; exit 1; }

echo "== 5) Sonuç ve çalışma bilgisi"
cp -v "$OUT"/* "$CIKTI"/
cp -v "$VERI/contrast_agnostic_wholebody_model.json" "$CIKTI/model.json"
GPU="$(nvidia-smi --query-gpu=name,memory.total --format=csv,noheader | head -1)"
python3 - "$CIKTI/calisma-bilgisi.json" "$OUT" <<PY
import glob, hashlib, json, os, sys
def ozet(p):
    h = hashlib.sha256()
    with open(p, 'rb') as f:
        for b in iter(lambda: f.read(1 << 20), b''): h.update(b)
    return h.hexdigest()
bilgi = {"musclemap_commit": "$MUSCLEMAP_COMMIT", "model": "wholebody v1.4 (Zenodo 21929873)", "overlap": $OVERLAP,
         "gpu": "$GPU", "sure_dk": round($SURE / 60, 1), "girdi_sha256": "$CT_SHA256",
         "cikti": {os.path.basename(p): ozet(p) for p in sorted(glob.glob(sys.argv[2] + '/*'))}}
json.dump(bilgi, open(sys.argv[1], 'w'), indent=1, ensure_ascii=False)
print(json.dumps(bilgi, indent=1, ensure_ascii=False))
PY
echo "== bitti"
