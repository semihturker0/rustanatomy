#!/usr/bin/env bash
# Colab işi (scripts/colab/isci_mcp.py): anatomi aktarımı iki kipte. Çıktı $CIKTI/{kemik,kemik-deri}/.
set -euo pipefail
cd "$(dirname "$0")"
CIKTI="${CIKTI:-./cikti}"
nvidia-smi --query-gpu=name,memory.total --format=csv || true
python -c "import torch, scipy; print('torch', torch.__version__, 'cuda', torch.cuda.is_available())"
sha256sum *.bin benzerlik.tsv > "$CIKTI/girdi.sha256"
python coz.py . "$CIKTI/kemik" --kip kemik ${ARGS_KEMIK:-}
# kemik+deri kipi 22 Ara resim karşılaştırmasında reddedildi (karın torba); gerekirse geri aç.
nvidia-smi --query-gpu=memory.used --format=csv || true
