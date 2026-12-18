# Boyun kasları: kadının kesitlerinden yeniden bölme (n 1140-1400)

Boyun kasları NLM renkli kesitlerinden zar ve yağ çizgileriyle ayrılır. Çekirdek `../ustkol/ayir.py` ile aynı: renk eşikli kas maskesi,
sato sırt süzgeci ve 3B havza.

Tohumlar üç kaynaktan gelir:
- Erkek atlasının aşındırılmış çekirdeği: kümenin her kası ve bütün komşular için. Kapı yok, böylece doku sahipsiz kalmaz.
- `labels.bin`'deki başka kümelerin etiketleri, boşaltım olarak.
- Elle okunan tohumlar (`tohum*.py`).

| Betik | Ne yapar |
|---|---|
| `kos.sh <nlm klasörü> [--kaslar ..]` | Hepsini sırayla çalıştırır, ~10-25 dk. Klasörün `labels.bin`'i yerinde değişir: önce kopyasını al |
| `hacim.py` | Tam çözünürlüklü renk hacmi `hacim.npy` (~500 MB) |
| `ayir.py <taban labels.bin>` | Etiketleri yazar: `etiket.npy`. `BOYUN_ARALIK=a,b` yalnız o kesitleri yeniden hesaplar |
| `uygula.py <nlm klasörü> [--kaslar SCM,LS] [--yuzey FMA,..]` | Kümenin vokselleriyle sahipsiz vokselleri yazar; isteğe bağlı doğrudan yüzey (STL) üretir |
| `ciz.py` | Kesit çizimi (`--ham --atlas --etiket --tohum --kutu --buyut`) |
| `trapez_isp.py` | Sol trapezius ascending ile infraspinatus atlası örtüşmesini sayar (`--yaz` ile bırakır); şimdilik kullanılmıyor |

Ortam: `ATOLYE_PYTHON` (`data/raw/atolye/ayar.env`). Çıktılar `BOYUN_CIKTI`'ya gider, verilmezse `data/raw/atolye/boyun/`.

## Alınabilir paket: SCM + levator scapulae (boyun-2)
`BOYUN_TOHUM=tohum_scm scripts/atolye/boyun/kos.sh <nlm klasörü> --kaslar SCM,LS`
- Taban: hat10 `labels.bin`.
- Yalnız SCM (FMA13408/13409) ve levator scapulae (FMA32540/32541) yazılır. Kümenin öbür kasları tabandaki gibi kalır.
- Yeni SCM, kümenin öbür kaslarının eski vokselini alabilir. Başka kümelere dokunulmaz.
- SCM tohumları elle okundu (n 1162-1300, iki yan ayrı). Levator scapulae atlas tohumlu ve yarışta.
- Yüzey: şablon uydurma (hat). Doğrudan yüzey boyunda pürüzlü çıktığı için kullanılmadı. Bu yüzden paket STL yazmaz; `nlm-yuzey/`
  değişmez.
- **Girdi:** `<nlm klasörü>/labels.bin`. Taban hat10'un etiketidir: `data/raw/nlm-vhf/derived/labels.bin` (16 Ara). Bunun kopyası verilir.
  Ayrıca NLM kesitleri (`data/raw/nlm-vhf/PNG_format/`) ve erkek atlası (`data/raw/nlm-vhf/derived/muscle-split-work/atlas-v6.bin`)
  okunur.
- **Çıktı:** aynı klasörün `labels.bin`'i, yerinde. Ara dosyalar `$BOYUN_CIKTI` altında (`hacim.npy` 500 MB, `etiket.npy` 165 MB).
  `hacim.npy` varsa yeniden üretilmez.
- **Süre ve bellek** (18 Ara 2026, 6 çekirdek, başka işlerle paylaşılırken): `ayir.py` ~12 dk, `uygula.py` ~2 dk; bellek tepesi ~1,9 GB.
  Ağır iş kuralı gereği `flock <ortak kilit>` ile tek başına çalıştırılmalı.
- **Doğrulama:** hat10 tabanından baştan çalıştırıldı (18 Ara). Sonuç, boyun-2 hattında kullanılan `labels.bin` ile bayt bayt aynı.

## Güvenilirlik
- Kas kimlikleri kesit okumasıyla verildi, **uzman onayı yok**.
- SCM üst ucu (mastoid) ve sternal/klavikular baş ayrımı tahmin.
- n 1215-1245'te SCM içindeki açık renkli doku boşaltıldı (bez sayıldı, doğrulanmadı).
- Atlas tohumlu kaslarda (scaleni, longissimus, iliocostalis) sınırlar erkek atlasının yerine bağlı.
