# Ön kol kasları: kadının kesitlerinden ayırma

İki ön kolun kasları NLM renkli kesitlerinden, zar ve yağ çizgileriyle ayrılır. Kas başına tohum noktaları elle okundu, arası 3B havza
ile dolar. İki aşama var: `onkol.py` bütün ön kolu böler; `dirsek.py` dirsek çevresini (n 1400-1599) daha sıkı maskeyle,
humerustaki başlangıçlara kadar yeniden yapar. Bilekten sonrası (tendonlar) ve n >= 1600'ün son hali bu klasörde **değil**,
betikleri henüz depoda değil.

| Betik | Ne yapar |
|---|---|
| `kos.sh` | Hepsini sırayla çalıştırır, ~12 dk. `labels.bin`'e ve ana modele dokunmaz |
| `hacim.py` | Kesitlerden renk hacimleri: `on`, `onsol`, `ust`, `ustsol`, `kol` (varsa `kos.sh` atlar) |
| `maske.py` | Sağ kolu gövdeden ayırır: `kolmaske.npy` (solunkini `onkol.py` kendi kurar) |
| `onkol.py sag\|sol` | İlk bölütleme: `onkol.npy`, `onkolsol.npy` |
| `dirsek.py sag\|sol` | Dirsek çevresi yeniden: `dirsek_{sag,sol}.{npy,json}` (json: köken, etiket -> FMA) |
| `ciz.py` | Kesit üstünde etiket çizimi; `ham` ile etiketsiz, tohum okumak için |

Tohumlar: `tohum.py` (sağ; sola aynalanır, sol düzeltmeler `EK` ve `SIL`), `tohum_dirsek.py` (iki yan ayrı ayrı).
Python: `data/raw/atolye/ayar.env` içindeki `ATOLYE_PYTHON`. Çıktılar `data/raw/atolye/onkol/` (git dışı, ~1,5 GB; `ONKOL_CIKTI` ile
değişir). Tek dış girdi NLM kesitleri (`data/raw/nlm-vhf/PNG_format/`).

**Tohum düzeltmek için:** `ciz.py sag ham.png ham 1546 1580:270:270` ile bak (`n:x0:y0`), tohumu değiştir, `dirsek.py sag` çalıştır,
`ham` yerine `dirsek` yazıp sonuca bak. `tohum.py` değiştiyse önce `onkol.py sag`; sağ tohum solu da etkiler, `sol`u da çalıştır.
Sonra `../ustkol/` da yeniden çalışmalı, bu çıktıları okur. Koordinat tam kesit pikselidir (0,33 mm; x kişinin soluna, y öne), n kesit no.

## Güvenilirlik
- Kas adları kitaba göre verildi, **uzman onayı yok**. Özellikle FCR, PL ve FDS adları soru işareti.
- PL: ilk bölütlemenin "PL"si aslında FCR'nin kas içi tendonunun dış yarısıydı; `dirsek.py` onu FCR'ye katar, PL'yi FCR ile FDS
  arasındaki küçük gövdeden alır.
- FDS ve FCR'nin üst ucu ile ECRL/ECRB sınırı tahmin.
- **Ara değer (gözlem değil):** n 1487-1500. Kesitler n 1493-1496'da yok, n 1488-1499 hasarlı.
- Sol kolun tohumlarının çoğu sağdan taşındı, sonra sol kesitlere bakılarak düzeltildi.
- BRA, BIC ve COP yalnız yarışan komşudur; üst kol kaslarının kendisi `../ustkol/`'dan gelir.
