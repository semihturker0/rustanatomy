#!/usr/bin/env bash
# Ham veriyi data/raw/ altına indirir. Var olan dosyalar yeniden indirilmez.
# - BodyParts3D 4.0 (~145 MB), CC BY 4.0          -> data/raw/bodyparts3d/
# - Human Reference Atlas v1.2, kadın (~3 MB), CC BY 4.0 -> data/raw/hra/
# Lisans ve atıflar: docs/lisans-atif.md
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)/data/raw"

# fetch <hedef klasör> <taban adres> <dosya>...
fetch() {
  local dest="$1" base="$2"
  shift 2
  mkdir -p "$dest"
  for f in "$@"; do
    if [[ -s "$dest/$f" ]]; then
      echo "var: $f"
      continue
    fi
    echo "+ curl -fL --retry 3 -o $dest/$f $base/$f"
    curl -fL --retry 3 -o "$dest/$f.part" "$base/$f"
    mv "$dest/$f.part" "$dest/$f"
  done
}

BP3D=(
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
fetch "$ROOT/bodyparts3d" "https://dbarchive.biosciencedbc.jp/data/bodyparts3d/LATEST" "${BP3D[@]}"

# Kadın üreme organları + bağlam için kadın pelvisi. Plasenta bilerek yok (gebelik organı).
# Bkz. docs/veri-kaynaklari.md 3.1.
HRA=(
  VH_F_Uterus.glb
  VH_F_Ovary_L.glb
  VH_F_Ovary_R.glb
  VH_F_Fallopian_Tube_L.glb
  VH_F_Fallopian_Tube_R.glb
  VH_F_Pelvis.glb
)
fetch "$ROOT/hra" "https://github.com/hubmapconsortium/ccf-releases/raw/main/v1.2/models" "${HRA[@]}"

echo
echo "Bitti: $ROOT"
