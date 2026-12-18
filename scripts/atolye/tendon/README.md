# Tendonlar: ön kolun alt ucu ve bilek, kadının kesitlerinden

İki ön kolun n >= 1600 kısmı (kas gövdelerinin alt ucu ve bilekteki tendonlar) NLM renkli kesitlerinden, zar çizgileriyle ayrılır.
Kas başına tohum noktaları elle okundu (`tohum{sag,sol}.py`), arası 3B havza ile dolar. Sonra n < 1600 kısmı ilk ön kol
bölütlemesinden (`../onkol/`) eklenip `teslim/on-kol-{sag,sol}` yazılır. Modele giden son birleşim (dirsek n < 1600, üst kol
önceliği, yüzey, `labels.bin`) `../birlesik/` içinde; oradaki n < 1600 bu klasörünkini değil dirsek çalışmasını kullanır.

| Betik | Ne yapar |
|---|---|
| `kos.sh` | Hepsini sırayla çalıştırır, ~3 dk. `labels.bin`'e ve ana modele dokunmaz |
| `elhacim.py` | El ve bilek renk hacimleri, n 1590-1909: `elsag.npy`, `elsol.npy` (varsa `kos.sh` atlar) |
| `tamkol.py` | n 1590-1909 tek hacim: n <= 1745 `onkol/on.npy`/`onsol.npy`, kalanı el hacmi: `tam{sag,sol}.npy` |
| `bolal.py sag\|sol` | Tohumlardan havza, n 1628 (sağ) / 1600 (sol) sonrası: `alt{sag,sol}.{npy,json}` |
| `birlesik.py` | Üst (ilk bölütleme) + alt -> `teslim/on-kol-{sag,sol}.{npy,json}`; kısa boşluklara ara değer |

Tohumlar: `tohumsag.py` (diziliş Gray 1918 şekil 421-424), `tohumsol.py` (sol kesitlerden ayrıca okundu, aynalanmadı). Biçim:
`(kas, yarıçap sınırı px ya da None, [(n,x,y),...])`, ara kesitler doğrusal; `BG` sinir, damar, kemik zarı gibi kas olmayanlar.
Koordinat tam kesit pikselidir (0,33 mm; x kişinin soluna, y öne), n kesit no.

Python: `data/raw/atolye/ayar.env` içindeki `ATOLYE_PYTHON`. Çıktılar `data/raw/atolye/tendon/` (git dışı, ~1,6 GB; `TENDON_CIKTI` ile
değişir). **Önce `../onkol/kos.sh` çalışmış olmalı:** `on.npy`, `onsol.npy`, `onkol.npy`, `onkolsol.npy` oradan gelir (başka yerdeyse
`TENDON_ONKOL`). Yollar `ortak.py` içinde. Kesit okurken `bayt * float32(1/255)`: eski Blender okuyucusuyla bayt bayt aynı olması için.

**Tohum düzeltmek için:** tohumu değiştir, `bolal.py <yan>` ve `birlesik.py` çalıştır, sonra `../birlesik/kos.sh`. Sağın n 1600-1627'si
tohumdan değil ilk bölütlemeden gelir (`bolal.py` sağda n 1628'de başlar).

## Taşınmayanlar (eski çalışma klasöründe kaldı)
Veri akışında olmayan bakma ve çizim araçları: `bak2.py` (el/bilek kesitini ızgarayla çizer), `tohumbak.py` (etiketi kesit üstüne
boyar), `altbak.py` (`alt*.npy` için aynısı), `birlesim.py` (n 1596-1604 birleşim denetim resmi ve tablosu, bu üçünü kullanır),
`tcz.py` (eski hat çıktısından Blender çizimi). Hepsinin yolu eski çalışma klasörüne gömülü ve çıktıları teslime girmiyor.
Tohum okumak için bunlara gerek olursa `../onkol/ciz.py` n <= 1745'e kadar kesiti gösterir; ötesi (el) için bir araç yok.

## Güvenilirlik
- Kas adları kitaba göre verildi, **uzman onayı yok**.
- Tendonlar kesitlerde görüldükleri yere kadar (iki elde bileği geçer); parmak dalları, EPL'nin ucu ve PL tendonu yok.
- "PL" etiketi n >= 1600'de FCR'ye katılır (`birlesik.py`): ilk bölütlemenin PL'si FCR'nin kas içi tendonunun yarısıydı (doğrulanmadı).
- Sol BR'nin n 1596-1599 eski etiketi atılır (kuyruğu kaybediyordu); kısa boşluklar (<= 8 kesit) ara değerle dolar, gözlem değil.
