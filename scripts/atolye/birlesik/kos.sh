#!/usr/bin/env bash
# Ön kolu, tendonları ve üst kolu tek nlm klasöründe toplar: kos.sh <nlm klasörü>
#   dirsek (n < 1600) + tendon (n >= 1600) -> üst kol önceliği -> n 1600 düzeltmesi -> yüzey ve etiket -> üst kol (ustkol/uygula.py) -> deltoid yüzeyleri ayrılır.
# Hedefe labels.bin ve nlm-yuzey/*.stl yazar; oradaki eski STL'ler SİLİNİR. Önce ../onkol/kos.sh, ../ustkol/kos.sh, ../tendon/kos.sh.
set -euo pipefail
. "$(dirname "$0")/../ortak.sh"
[ $# -eq 1 ] || { echo "kullanım: $0 <nlm klasörü>"; exit 2; }
N="$(readlink -f "$1")"; O="$BETIK/birlesik"; mkdir -p "$N/nlm-yuzey"
H="${BIRLESIK_CIKTI:-$ATOLYE/birlesik}"; mkdir -p "$H"                       # birleşmiş ön kol hacimleri, ayrılan deltoid yüzeyleri
DS="${ONKOL_CIKTI:-$ATOLYE/onkol}"                                             # dirsek_{sag,sol}.{npy,json}
TS="${TENDON_CIKTI:-$ATOLYE/tendon}/teslim"                                    # on-kol-{sag,sol}.{npy,json}
US="${USTKOL_CIKTI:-$ATOLYE/ustkol}/teslim"                                    # ustkol_{R,L}.{npy,json}
# Ön kol etiketleri bu labels.bin'in üstüne yazılır. Varsayılan hat8 (hat10 bununla üretildi; derived/labels.bin artık bu betiğin çıktısı).
TABAN="${BIRLESIK_TABAN:-$KOK/data/raw/nlm-vhf/derived/muscle-split-work/hat8-yedek/labels.bin}"
[ -f "$N/nlm-ince.json" ] || cp "$KOK/data/raw/nlm-vhf/derived/nlm-ince.json" "$N/"
export OMP_NUM_THREADS="${OMP_NUM_THREADS:-2}"
for y in sag sol; do "$PY" "$O/birlestir1600.py" "$DS/dirsek_$y.npy" "$DS/dirsek_$y.json" "$TS/on-kol-$y.npy" "$TS/on-kol-$y.json" "$H/on-kol-$y"; done
"$PY" "$BETIK/ustkol/oncelik.py" "$H/on-kol-sag.npy" "$H/on-kol-sag.json" "$US/ustkol_R.npy" "$US/ustkol_R.json" 1522
"$PY" "$BETIK/ustkol/oncelik.py" "$H/on-kol-sol.npy" "$H/on-kol-sol.json" "$US/ustkol_L.npy" "$US/ustkol_L.json" 1502
# n 1600 alan basamağı (dirsek etiketleri kas renkli kenara büyür, n 1592-1607 yumuşak geçiş) ve sağ n 1540-1550 BR/ECRL adacığı.
# BIRLESIK_DUZELTME=0 ile atlanır (hat10'un ön kolu düzeltmesizdi).
[ "${BIRLESIK_DUZELTME:-1}" = 0 ] || for y in sag sol; do "$PY" "$O/kol_duzelt.py" "$H/on-kol-$y" "$H/on-kol-$y" $y; done
rm -f "$N"/nlm-yuzey/*.stl
for y in sag sol; do "$PY" -u "$O/yuzeyle.py" "$H/on-kol-$y.npy" "$H/on-kol-$y.json" "$N/nlm-yuzey"; done
"$PY" "$O/etiketle.py" "$TABAN" "$N/labels.bin" "$H/on-kol-sag.npy:$H/on-kol-sag.json" "$H/on-kol-sol.npy:$H/on-kol-sol.json"
"$PY" "$BETIK/ustkol/uygula.py" "$N"
# Deltoidin kesitten çıkan yüzeyi delikli ve kopuk (../ustkol/README.md "Bilinen sorun"): hat10'da yok, ayrı klasöre alınır.
mkdir -p "$H/deltoid-yuzey"; for f in 34680 34681 34682 34683 34684 34685; do mv -f "$N/nlm-yuzey/FMA$f.stl" "$H/deltoid-yuzey/"; done
echo BITTI
