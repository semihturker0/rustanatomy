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
