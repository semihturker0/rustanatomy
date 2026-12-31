#!/usr/bin/env bash
# Pencere açmadan ekran görüntüsü (ekranı/GPU'su olmayan makinede görsel denetim).
# Yazılımsal Vulkan (Mesa lavapipe) gerekir: LAVAPIPE_DIR, Debian paketlerinin açıldığı kök klasör
# (içinde usr/lib/x86_64-linux-gnu/libvulkan_lvp.so). GPU'lu makinede LAVAPIPE_DIR'i boş bırak.
#
# Örnek: LAVAPIPE_DIR=~/lvp scripts/snapshot.sh out.png --layers skeletal --yaw 0.5
# Seçenekler: crates/rustanatomy/src/snapshot.rs
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:?kullanım: snapshot.sh <dosya.png> [seçenekler]}"; shift

if [[ -n "${LAVAPIPE_DIR:-}" ]]; then
  LIB="$LAVAPIPE_DIR/usr/lib/x86_64-linux-gnu"
  ICD="$(mktemp --suffix=.json)"
  printf '{"file_format_version":"1.0.0","ICD":{"library_path":"%s/libvulkan_lvp.so","api_version":"1.1.230"}}' "$LIB" > "$ICD"
  export VK_ICD_FILENAMES="$ICD" LD_LIBRARY_PATH="$LIB${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" WGPU_BACKEND=vulkan
fi

cargo build -q --manifest-path "$ROOT/Cargo.toml" -p rustanatomy
"${CARGO_TARGET_DIR:-$ROOT/target}/debug/rustanatomy" --snapshot "$OUT" "$@"
