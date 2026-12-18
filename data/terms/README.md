# Terim tabloları

Her dil için bir TSV dosyası; anahtar FMA kimliği. `anatomy-prep` bunları
`assets/terms.json` içinde birleştirir.

```text
(en.tsv yok: İngilizce adlar anatomy-prep tarafından doğrudan BodyParts3D'den terms.json'a yazılır)
data/terms/ja.tsv   # elle; BodyParts3D Japonca listelerinin (anatomy-prep ja.rs) önüne geçer
data/terms/tr.tsv   # elle (arkadaş katkısı)
```

Biçim (sekme ile ayrılmış, UTF-8, başlık satırı var):

```text
fma_id	name	synonyms	source
FMA7088	kalp		ders kitabı X, s. 12
```

- `synonyms`: `;` ile ayrılmış eş anlamlılar (arama için).
- `source`: terimin nereden alındığı (lisans takibi için boş bırakma).
- Bir FMA id bir dosyada en çok bir kez geçer.

## Anatomistin tablosu (Türkçe)

Türkçe adlar uzman anatomistten gelir (soruları `docs/anatomist-sorular.md`). Akış:

1. `python3 scripts/terim/tablo.py` -> `data/terms/anatomist/terimler.csv` (UTF-8 BOM'lu, `;` ayraçlı; Excel/LibreOffice açar).
   `assets/parts.json` (hat çalışmış olmalı), `assets/terms.json` (grup düğümleri) ve `data/raw/atolye/yayin/hat.log`
   (NLM kaynağı ayrıntısı) okunur; `tr.tsv`'deki adlar tabloya geri yazılır. Türkçe ad üretmez.
2. Anatomist `turkce` (gerekirse `es_anlamlilar`, `latince`, `terim_kaynagi`, `not`) sütunlarını doldurur.
3. `python3 scripts/terim/ice_aktar.py --kaynak "<genel kaynak>" --kuru` ile bak, `--kuru` olmadan `tr.tsv`'ye yaz.
   Ad `anahtar`a ve `ek_anahtarlar`a (aynı İngilizce adlı BoneHub/VHF/HRA parçaları) yazılır; `latince` eş anlamlılara
   eklenir; `terim_kaynagi` boşsa `--kaynak` kullanılır. tr.tsv'deki öbür satırlar korunur.
4. Tam hat (`anatomy-prep`) `terms.json`'u yeniden yazar. Anahtar eşleşmesi: TSV'deki çıplak FMA, `MALE:`/`NLM:`/`CT:`
   önekli parçalara ve ontolojisi `FMA:<n>` olan HRA parçalarına da gider.
