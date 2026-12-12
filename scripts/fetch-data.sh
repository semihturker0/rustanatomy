#!/usr/bin/env bash
# Ham veriyi data/raw/ altına indirir. Var olan dosyalar yeniden indirilmez.
# - BodyParts3D 4.0 (~145 MB), CC BY 4.0          -> data/raw/bodyparts3d/
# - Human Reference Atlas kadın seti (~330 MB), CC BY 4.0 -> data/raw/hra-female/
# - Andreassen vd. 2023 VHF alt ekstremite (~88 MB), CC BY 4.0 -> data/raw/vhf-legs/ (elle; aşağıya bkz.)
# - BoneHub Visible Human kadın tam iskelet (~290 MB), CC BY 4.0 -> data/raw/bonehub-female/
#   ve kadının tam BT'si (~501 MB) -> data/raw/bonehub-female-ct/
# - BodyParts3D Japonca ad listeleri (en/kanji/kana), CC BY 4.0 -> data/raw/bodyparts3d/
# - Utah omuz ve humerus modelleri v1.11 (~1,06 GB), CC BY 4.0 -> data/raw/utah-shoulder/
# - Noto Sans JP Regular (Sans2.004, ~4,4 MB), SIL OFL 1.1 -> data/raw/noto-sans-jp/ (Japonca arayüz fontu)
# - İsteğe bağlı (NLM_VHF=1): NLM Visible Human kadın renkli kesitleri, baş/göğüs/karın (~9,2 GB),
#   NLM Terms and Conditions -> data/raw/nlm-vhf/PNG_format/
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

# check <dosya> <algoritma> <beklenen özet>: indirilen dosyanın özeti tutmazsa durur.
check() {
  local got
  got=$("${2}sum" "$1" | cut -d' ' -f1)
  if [[ "$got" != "$3" ]]; then
    echo "HATA: $1 özeti tutmuyor ($2: $got, beklenen $3)" >&2
    exit 1
  fi
}

# Kadının tam BT'si (BoneHub, aynı sabit sürüm; CC BY 4.0, ~501 MB). Andreassen vd.'nin hizalı BT'sinden.
# 673x670x1727 voksel, 0,72x0,72x1 mm; yatay görüş alanı 486 mm (kollar dışarıda). Bkz. docs/veri-kaynaklari.md 3.7.
CT="$ROOT/bonehub-female-ct/02_Female.nii.gz"
if [[ -s "$CT" ]]; then
  echo "var: bonehub-female-ct/02_Female.nii.gz"
else
  mkdir -p "$(dirname "$CT")"
  echo "+ curl bonehub-female-ct/02_Female.nii.gz"
  curl -fL --retry 3 -o "$CT.part" "$BONEHUB/resolve/$BONEHUB_REV/visible_human_3d_models/CT/Image/02_Female.nii.gz"
  mv "$CT.part" "$CT"
fi
check "$CT" sha256 638c569c9a702a6c7b3f50e36fe4be8ef7acc2ab0c53d960ad19418d7f00d979

# BodyParts3D Japonca ad listeleri (en, kanji, kana; CC BY 4.0). Karşılığı olmayan satırlarda kanji/kana
# sütununa İngilizce kopyalanmış (isa: 2905 kavramın 747'sinde gerçek Japonca). Bkz. docs/veri-kaynaklari.md 3.7.
fetch "$ROOT/bodyparts3d" "https://dbarchive.biosciencedbc.jp/data/bodyparts3d/LATEST" \
  isa_parts_list.txt partof_parts_list.txt
check "$ROOT/bodyparts3d/isa_parts_list.txt" sha256 e5f32398b916e259b88b8aabadac347fe4e0d6bcb2b6535a45ec66b5e60b32b5
check "$ROOT/bodyparts3d/partof_parts_list.txt" sha256 dd29cceba270ffaa5d5f53003b1c3284f70a15fba7137bb81f26f176f4bdb5e3

# Henninger vd., Utah omuz ve humerus modelleri v1.11 (CC BY 4.0, ~1,06 GB). Kadın tam humerusları dirsek ucu
# (distal humerus) için. Sürüm sabit: https://doi.org/10.5281/zenodo.19077748. Bkz. docs/veri-kaynaklari.md 3.7.
fetch "$ROOT/utah-shoulder" "https://zenodo.org/records/19077748/files" database_v1.11.zip README_v1.11.pdf
check "$ROOT/utah-shoulder/database_v1.11.zip" md5 fd87208ea7484b27b6ce0ebfba6711fb
check "$ROOT/utah-shoulder/README_v1.11.pdf" md5 445ba26b9ec5065d24d893d0395e000a
# Dirsek doldurmada kullanılan kadın humerusları (anatomy-prep `UTAH_HUMERUS`) ve demografi tabloları.
mkdir -p "$ROOT/utah-shoulder/stl" "$ROOT/utah-shoulder/csv"
unzip -o -q -j "$ROOT/utah-shoulder/database_v1.11.zip" \
  "paired_humeri_STLs/paired_humerus_026_F_57_L.stl" "paired_humeri_STLs/paired_humerus_026_F_57_R.stl" \
  -d "$ROOT/utah-shoulder/stl"
unzip -o -q -j "$ROOT/utah-shoulder/database_v1.11.zip" "*.csv" -d "$ROOT/utah-shoulder/csv"

# Noto Sans JP Regular, notofonts/noto-cjk Sans2.004 etiketi (SIL OFL 1.1). anatomy-prep yalnız kullanılan
# karakterleri assets/fonts/ja.otf olarak yazar (font.rs). Bkz. docs/lisans-atif.md.
NOTO_REV=523d033d6cb47f4a80c58a35753646f5c3608a78
fetch "$ROOT/noto-sans-jp" "https://raw.githubusercontent.com/notofonts/noto-cjk/$NOTO_REV/Sans/SubsetOTF/JP" \
  NotoSansJP-Regular.otf
fetch "$ROOT/noto-sans-jp" "https://raw.githubusercontent.com/notofonts/noto-cjk/$NOTO_REV" LICENSE
check "$ROOT/noto-sans-jp/NotoSansJP-Regular.otf" sha256 dff723ba59d57d136764a04b9b2d03205544f7cd785a711442d6d2d085ac5073
check "$ROOT/noto-sans-jp/LICENSE" sha256 6a73f9541c2de74158c0e7cf6b0a58ef774f5a780bf191f2d7ec9cc53efe2bf2

# NLM Visible Human kadın renkli kesitleri (NLM Terms and Conditions; bkz. docs/lisans-atif.md). Büyük olduğu için
# yalnız NLM_VHF=1 ile. Dosya adları bölge dizinindeki index.html'den; NLM özet değeri yayımlamıyor, sayı denetlenir.
if [[ "${NLM_VHF:-0}" == 1 ]]; then
  NLM=https://data.lhncbc.nlm.nih.gov/public/Visible-Human/Female-Images/PNG_format
  for r in head:855 thorax:681 abdomen:1434; do
    region="${r%%:*}" want="${r#*:}"
    mapfile -t files < <(curl -fsL "$NLM/$region/index.html" | grep -o 'avf[0-9]*[abc]\.png' | sort -u)
    [[ "${#files[@]}" == "$want" ]] || { echo "HATA: $region dizininde ${#files[@]} dosya, beklenen $want" >&2; exit 1; }
    fetch "$ROOT/nlm-vhf/PNG_format/$region" "$NLM/$region" "${files[@]}" > /dev/null
    echo "nlm-vhf $region: $(ls "$ROOT/nlm-vhf/PNG_format/$region" | grep -c '\.png$') dosya"
  done
fi

echo
echo "Bitti: $ROOT"
