# Mimari

Veri akışı, kimlikler, dil desteği ve performans kararları. Durum: taslak.

## Veri akışı

```text
data/raw/*.zip + *.txt   (BodyParts3D)
        │  anatomy-prep  (Rust, derleme öncesi bir kez çalışır)
        ▼
assets/models/<sistem>.glb      kavram başına node; node adı = FMA id; her OBJ ayrı primitive
assets/parts.json               fma id -> ad, sistem, ebeveyn, OBJ id'leri, sınır kutusu
data/terms/*.tsv  ──────────►  assets/terms.json (en/ja/tr birleşik)
        │  rustanatomy (Bevy)
        ▼
ekranda model + arama + bilgi kartı
```

## Kimlikler

- Her şeyin anahtarı **FMA id** (örn. `FMA7088`). Mesh adı, terim satırı, quiz sorusu
  hep bu kimliğe bağlanır. Ad değişse de kimlik değişmez.

- Bir kavram birden çok OBJ'den oluşabilir (ör. inferior vena cava 2 dosya); bu yüzden glb'de
  kavram = düğüm, OBJ = primitive. Tıklama kavramı seçer.

## Koordinatlar

- Kaynak: mm, Z yukarı, ön -Y, vücudun sağı -X. glTF çıktısı: metre, Y yukarı, ön +Z.
- Dönüşüm (x, y, z) -> (x, z, -y) / 1000: dönme (yansıma değil); sağ taraf -X'te kalır.
- Merkeze kaydırma yok: tüm sistem dosyaları aynı koordinatta, üst üste oturur.

## Sistemler

skeletal, muscular, nervous, cardiovascular, respiratory, digestive, urinary, reproductive,
sensory (göz), endocrine, integumentary (deri), other.
İki beden (`anatomy-core::Body`): erkek (BodyParts3D, `models/<sistem>.glb`) ve kadın (Human Reference Atlas
kadın seti, `models/female/<sistem>.glb`; aynı 12 sistem adı, kadında kas yok). Koordinatları ortak değil,
panelde "Beden" seçimiyle tek başına gösterilir; her bedenin katman durumu ayrı tutulur. parts.json `body`
alanı yalnız kadında yazılır. Kadın dosyası -> sistem eşlemesi `anatomy-prep/src/main.rs` `HRA_FEMALE`.
HRA anahtarları `HRA:<düğüm adı>` (FMA değil; kaynakta kimlik tekil değil). BoneHub kemikleri `BH:<DOSYA_ADI>`; erkek modelden uyarlanan (yaklaşık) parçalar `MALE:<ad>` ve
parts.json'da `approx: true`. VHF bacak anahtarları
`VHF:<Taraf>_<Doku>_<Ad>` (ör. `VHF:Left_Muscle_GluteusMaximus`); kadın bedenine segment başına katı ICP ile
yerleşir (`anatomy-prep/src/vhf.rs`). HRA kadın çerçevesi: metre, Y yukarı,
+Z ön, orijin pelviste; iki dosyadaki düğüm dönüşümü (omentum, epiploik ek) okurken uygulanır.
- Materyal: sistem başına 5 ton (anahtarın karmasıyla seçilir), sisteme göre pürüzlülük.
Atama `element_parts`'tan: bir OBJ'yi içeren ilk kök kazanır (`anatomy-prep/src/systems.rs`,
öncelik sıralı liste). Neden ağaç değil: docs/veri-kaynaklari.md 1.2.

## Dil desteği

- `anatomy-core::Lang` = `En | Ja | Tr`. Eksik çeviri -> İngilizceye düşülür, arayüzde işaretlenir.
- Arayüz metinleri (menüler) ayrı: `crates/rustanatomy/i18n/{en,ja,tr}.toml` gibi basit tablo.
- **Font:** Japonca için CJK destekli bir font gömülmeli (ör. Noto Sans JP, OFL). Bu web
  paketini birkaç MB büyütür; yalnızca Japonca seçilince yüklemek düşünülebilir.
- Arama: küçük harf + Türkçe/Japonca normalize (ı/i, kana/kanji olduğu gibi), önek ve içerir eşleşmesi.

## Performans

- Kaynak (%99 sadeleştirilmiş BodyParts3D): 2234 OBJ, 1659 kavram, 6,68 M üçgen; ham glb 140 MB.
- `anatomy-prep` sadeleştirmesi (saf Rust, `simplify.rs`):
  1. weld: aynı konumdaki köşeler birleşir (kaynakta dikiş var; birleşince yüzeyler kapalı manifold).
  2. QEM kenar daraltma (Garland-Heckbert), en iyi konum yerleşimi; bağ koşulu ve ters dönme denetimi.
  3. Bütçe: sistem başına `TRI_BUDGET` = 500 bin üçgen. Bir sistemin tüm parçalarına **aynı hata
     eşiği** (ortalama yüzey sapması, m) ikili aramayla bulunur; ince parçalar az, düz yüzeyler çok kırpılır.
     `MIN_TRIS` = 64'ün altına inilmez.
  4. Normaller yeniden hesaplanır (alan ağırlıklı).
- Sonuç (6 Ara 2026): 3,03 M üçgen, 55 MB; en büyük glb 9,3 MB (cardiovascular). Eşik: kemik 0,02 mm,
  damar 0,06 mm, kas 0,15 mm. Hacim değişimi ortanca %0,65, %95'lik %4,9 (kalite ölçütü olarak raporlanır).
- Kalan seçenekler (gerekirse): nicemleme (KHR_mesh_quantization; Bevy desteği doğrulanmadı), bütçeyi düşürmek.
- ~2000+ ayrı parça. Her biri ayrı çizilirse mobilde yavaşlar. Seçenekler:
  1. Sistem başına birleştirilmiş tek mesh + parça kimliği vertex özniteliğinde (seçim için ID buffer).
  2. Ayrı mesh + aynı materyal (Bevy otomatik batching) - önce bunu ölç.
- Tembel yükleme: açılışta yalnız `skeletal.glb`; diğerleri açıldıkça.
- Web için dosya başına 25 MB sınırı (Cloudflare Pages) gözetilir.

## Neden Rust, nerede değil

- Uygulama ve veri hazırlama: Rust.
- Zorunlu olmadıkça Python/Blender yok. Z-Anatomy .blend eklenirse, okuyabilmek için Blender
  gerekir; o tek adım istisna olur.
