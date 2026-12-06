#!/usr/bin/env bash
# BodyParts3D 4.0 ham verisini data/raw/ altına indirir (~145 MB).
# Lisans: CC BY 4.0 (bkz. docs/lisans-atif.md). Var olan dosyalar yeniden indirilmez.
set -euo pipefail

BASE="https://dbarchive.biosciencedbc.jp/data/bodyparts3d/LATEST"
DEST="$(cd "$(dirname "$0")/.." && pwd)/data/raw/bodyparts3d"

FILES=(
  README_e.html
  partof_parts_list_e.txt
  partof_inclusion_relation_list.txt
  partof_element_parts.txt
  isa_parts_list_e.txt
  isa_inclusion_relation_list.txt
  isa_element_parts.txt
  # partof_BP3D_4.0_obj_99.zip bilerek yok: 1258 OBJ'nin hepsi isa zip'inde aynı geometriyle
  # var (6 Ara 2026, tümü karşılaştırıldı). Bkz. docs/veri-kaynaklari.md 1.1.
  isa_BP3D_4.0_obj_99.zip
)

mkdir -p "$DEST"
for f in "${FILES[@]}"; do
  if [[ -s "$DEST/$f" ]]; then
    echo "var: $f"
    continue
  fi
  echo "+ curl -fL --retry 3 -o $DEST/$f $BASE/$f"
  curl -fL --retry 3 -o "$DEST/$f.part" "$BASE/$f"
  mv "$DEST/$f.part" "$DEST/$f"
done

echo
echo "Bitti: $DEST"
echo "Zip içeriğine bakmak için: unzip -l $DEST/isa_BP3D_4.0_obj_99.zip | head"
