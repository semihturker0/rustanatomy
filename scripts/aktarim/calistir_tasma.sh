#!/usr/bin/env bash
# Colab işi: iki bedende taşma düzeltmesi, iki kip. Çıktı $CIKTI/{a,b}-{erkek,kadin}/ (duzeltilmis.bin, olcu.json).
#   a: yalnız deri (kas deri içinde, kemik deri içinde); b: + kasın kemiğe giren kısmı dışarı.
set -euo pipefail
cd "$(dirname "$0")"
CIKTI="${CIKTI:-./cikti}"
nvidia-smi --query-gpu=name,memory.total --format=csv || true
sha256sum *.bin > "$CIKTI/girdi.sha256"
GEN=""; [ -f genislet.txt ] && GEN="--genislet genislet.txt"
for kip in ${KIPLER:-a}; do  # 22 Ara: b (kemikten itme) simetriyi bozdu, varsayılan yalnız a
  k=0; [ $kip = b ] && k=1
  python tasma.py erkek-beden.bin "$CIKTI/$kip-erkek" --deri FMA7163 --kemik-duzelt $k
  python tasma.py kadin-beden.bin "$CIKTI/$kip-kadin" --deri HRA:VH_F_skin --kemik-duzelt $k ${GEN:-}
done
