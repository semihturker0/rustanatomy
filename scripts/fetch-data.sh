#!/usr/bin/env bash
# Ham veriyi data/raw/ altına indirir. Var olan dosyalar yeniden indirilmez.
# - BodyParts3D 4.0 (~145 MB), CC BY 4.0          -> data/raw/bodyparts3d/
# - Human Reference Atlas kadın seti (~330 MB), CC BY 4.0 -> data/raw/hra-female/
# - Andreassen vd. 2023 VHF alt ekstremite (~88 MB), CC BY 4.0 -> data/raw/vhf-legs/ (elle; aşağıya bkz.)
# - BoneHub Visible Human kadın tam iskelet (~290 MB), CC BY 4.0 -> data/raw/bonehub-female/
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

# fetch_paths <hedef klasör> <taban adres> <yol>...: alt klasörlü adresleri dosya adıyla indirir.
fetch_paths() {
  local dest="$1" base="$2"
  shift 2
  mkdir -p "$dest"
  for p in "$@"; do
    local f="${p##*/}"
    if [[ -s "$dest/$f" ]]; then
      echo "var: $f"
      continue
    fi
    echo "+ curl -fL --retry 3 -o $dest/$f $base/$p"
    curl -fL --retry 3 -o "$dest/$f.part" "$base/$p"
    mv "$dest/$f.part" "$dest/$f"
  done
}

# HRA güncel kadın seti (CC BY 4.0, ~330 MB): sürüm numaralı adresler (7 Ara 2026, API
# https://apps.humanatlas.io/api/v1/reference-organs). Plasenta bilerek yok. Bkz. docs/yol-haritasi.md.
HRA_F=(
  adipose-female/v1.0/assets/3d-vh-f-adipose.glb
  blood-vasculature-female/v1.3/assets/3d-vh-f-blood-vasculature.glb
  brain-female/v1.4/assets/3d-allen-f-brain.glb
  epiploic-appendage-of-transverse-colon-female/v1.0/assets/3d-vh-f-epiploic-appendage-of-transverse-colon.glb
  eye-female-left/v1.3/assets/3d-vh-f-eye-l.glb
  eye-female-right/v1.3/assets/3d-vh-f-eye-r.glb
  fallopian-tube-female-left/v1.2/assets/3d-vh-f-fallopian-tube-l.glb
  fallopian-tube-female-right/v1.2/assets/3d-vh-f-fallopian-tube-r.glb
  heart-female/v1.3/assets/3d-vh-f-heart.glb
  intervertebral-disk-female/v1.0/assets/3d-vh-f-intervertebral-disk.glb
  kidney-female-left/v1.3/assets/3d-vh-f-kidney-l.glb
  kidney-female-right/v1.3/assets/3d-vh-f-kidney-r.glb
  knee-female-left/v1.3/assets/3d-vh-f-knee-l.glb
  knee-female-right/v1.3/assets/3d-vh-f-knee-r.glb
  large-intestine-female/v1.3/assets/3d-sbu-f-large-intestine.glb
  larynx-female/v1.1/assets/3d-vh-f-larynx.glb
  liver-female/v1.2/assets/3d-vh-f-liver.glb
  lung-female/v1.4/assets/3d-vh-f-lung.glb
  lymph-node-female/v1.4/assets/3d-nih-f-lymph-node.glb
  main-bronchus-female/v1.1/assets/3d-vh-f-main-bronchus.glb
  mammary-gland-female-left/v1.1/assets/3d-vh-f-mammary-gland-l.glb
  mammary-gland-female-right/v1.1/assets/3d-vh-f-mammary-gland-r.glb
  manubrium-female/v1.0/assets/3d-vh-f-manubrium.glb
  mouth-female/v1.0/assets/3d-vh-f-mouth.glb
  omentum-female/v1.0/assets/3d-vh-f-omentum.glb
  ovary-female-left/v1.3/assets/3d-vh-f-ovary-l.glb
  ovary-female-right/v1.3/assets/3d-vh-f-ovary-r.glb
  palatine-tonsil-female-left/v1.2/assets/3d-vh-f-palatine-tonsil-l.glb
  palatine-tonsil-female-right/v1.2/assets/3d-vh-f-palatine-tonsil-r.glb
  pancreas-female/v1.3/assets/3d-vh-f-pancreas.glb
  pelvis-female/v1.3/assets/3d-vh-f-pelvis.glb
  renal-pelvis-female-left/v1.0/assets/3d-vh-f-renal-pelvis-l.glb
  renal-pelvis-female-right/v1.0/assets/3d-vh-f-renal-pelvis-r.glb
  skin-female/v1.5/assets/3d-vh-f-skin.glb
  small-intestine-female/v1.2/assets/3d-vh-f-small-intestine.glb
  spinal-cord-female/v1.1/assets/3d-vh-f-spinal-cord.glb
  spleen-female/v1.3/assets/3d-vh-f-spleen.glb
  sternum-female/v1.0/assets/3d-vh-f-sternum.glb
  thymus-female/v1.3/assets/3d-vh-f-thymus.glb
  trachea-female/v1.1/assets/3d-vh-f-trachea.glb
  ureter-female-left/v1.2/assets/3d-vh-f-ureter-l.glb
  ureter-female-right/v1.2/assets/3d-vh-f-ureter-r.glb
  urinary-bladder-female/v1.2/assets/3d-vh-f-urinary-bladder.glb
  uterus-female/v1.2/assets/3d-vh-f-uterus.glb
)
fetch_paths "$ROOT/hra-female" "https://cdn.humanatlas.io/digital-objects/ref-organ" "${HRA_F[@]}"

# Andreassen vd. 2023, Visible Human Female alt ekstremite, "Final 3D STL Models" (CC BY 4.0, ~88 MB).
# https://digitalcommons.du.edu/visiblehuman/1
mkdir -p "$ROOT/vhf-legs"
if [[ -s "$ROOT/vhf-legs/final-stl.zip" ]]; then
  echo "var: final-stl.zip"
else
  echo "+ curl vhf-legs/final-stl.zip"
  curl -fL --retry 3 -o "$ROOT/vhf-legs/final-stl.zip.part" \
    "https://digitalcommons.du.edu/cgi/viewcontent.cgi?filename=3&article=1001&context=visiblehuman&type=additional"
  mv "$ROOT/vhf-legs/final-stl.zip.part" "$ROOT/vhf-legs/final-stl.zip"
fi

# BoneHub Visible Human tam iskelet, yalnız kadın STL'leri (CC BY 4.0, ~290 MB, 143 dosya).
# Sürüm sabit (7 Ara 2026). Dosya listesi Hugging Face API'sinden; klasör yapısı korunur.
# Bkz. docs/lisans-atif.md, docs/veri-kaynaklari.md.
BONEHUB_REV=9cdfccfc74a42ea657c2adf055513e6371239f49
BONEHUB="https://huggingface.co/datasets/BoneHub/visible-human-3d-models"
mkdir -p "$ROOT/bonehub-female"
curl -fsSL --retry 3 "https://huggingface.co/api/datasets/BoneHub/visible-human-3d-models/tree/$BONEHUB_REV?recursive=true" \
  | grep -o '"path":"visible_human_3d_models/CT/Mesh/02_Female/[^"]*\.stl"' | cut -d'"' -f4 \
  | while read -r p; do
      rel="${p#visible_human_3d_models/CT/Mesh/02_Female/}"
      dest="$ROOT/bonehub-female/$rel"
      if [[ -s "$dest" ]]; then echo "var: $rel"; continue; fi
      mkdir -p "$(dirname "$dest")"
      echo "+ curl bonehub-female/$rel"
      curl -fL --retry 3 -s -o "$dest.part" "$BONEHUB/resolve/$BONEHUB_REV/$p"
      mv "$dest.part" "$dest"
    done

echo
echo "Bitti: $ROOT"
