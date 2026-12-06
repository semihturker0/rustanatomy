# Yol haritası

Her faz sonunda çalışan bir şey olur. Durum: taslak.

## Faz 0 - İskelet (bu taslak)
- [x] Workspace, crate'ler, belgeler, indirme betiği
- [x] `bash scripts/fetch-data.sh`, zip içeriğini incele, OBJ dosya adı desenini `docs/veri-kaynaklari.md`'ye yaz
  (6 Ara 2026: desen `FJ<n>[M].obj`; sistem ataması `element_parts`'tan yapılmalı, bkz. veri-kaynaklari 1.2)

## Faz 1 - Veri hazırlama (`anatomy-prep`)
- [x] parts list + element parts okuma (`bp3d.rs`; inclusion ağacı sistem için kullanılmıyor)
- [x] sistem eşlemesi (`systems.rs`, 50 kök, 12 sistem): 2234 OBJ'den 71'i (%3) `other`
- [x] OBJ okuma (`obj.rs`, `tobj`) -> sistem başına `.glb` (`glb.rs`, `gltf-json`; düğüm = FMA id)
- [x] `parts.json` (1659 kavram) ve `terms.json` üretimi
- [x] boyut raporu: ham hâli 140 MB, 6,68 M üçgen (muscular 56 MB, cardiovascular 39 MB > 25 MB)
- [x] boyut küçültme, saf Rust (`simplify.rs`): weld + QEM kenar daraltma, sistem başına 500 bin üçgen,
  sistem içinde tek hata eşiği. Sonuç: **55 MB, 3,03 M üçgen, en büyük dosya 9,3 MB**;
  ortalama sapma ≤ 0,15 mm; hacim değişimi ortanca %0,65, %95'lik %4,9

Faz 1 bitti (6 Ara 2026). İskelet tarayıcıda doğru göründü (Faz 2).

## Faz 2 - Görüntüleyici (MVP; görsel kontrol web üzerinden)
- [x] Bevy 0.20.1 + bevy_egui 0.43.1, `skeletal.glb` yükle (tarayıcıda görüldü, 6 Ara 2026)
- [x] orbit kamera (fare + dokunmatik, `camera.rs`; farede çalışıyor, dokunmatik denenmedi)
- [x] web derlemesi: trunk, `wasm-release` profili; wasm 27 MB (sıkıştırmasız)
- [x] tıkla -> parça adı (en/ja/tr, eksik çeviri işaretli), vurgula, "Odakla" (`picking.rs`, `data.rs`; tarayıcıda çalıştı, hızlı)
- [x] izole et ("Gizle"), X-ray (yarı saydam, `picking.rs`; tarayıcıda denenmedi)

Faz 2 tamam (6 Ara 2026), kullanıcının tarayıcı denemesi bekleniyor. Açık: dokunmatik denenmedi,
Japonca font yok (düğme "Japanese"), wasm 27 MB sıkıştırmasız.

## Faz 3 - Terimler ve arama
- [x] dil seçimi, eksik çeviri işareti (Faz 2'de yapıldı)
- [x] arama -> seç + odakla (`anatomy-core::search`: tüm diller + eş anlamlılar, Türkçe karakter
  duyarsız; kapalı sistemdeki sonuç sistemi açar; tarayıcıda denenmedi)
- [x] tembel sistem yükleme (`layers.rs`: ilk açılışta yükle, kapatınca gizle; tarayıcıda denenmedi)
- [ ] Japonca font (CJK; kaynak ve boyut kararı bekliyor)
- [ ] Türkçe / Japonca terim tabloları (kaynak kararı bekliyor)
- [x] kadın üreme organları, ayrı beden (HRA v1.2: uterus, ovaryum, fallop tüpü, pelvis; `hra.rs`;
  "Beden: Erkek / Kadın üreme"; tarayıcıda denenmedi)
- [x] görüntü: renkler sRGB->doğrusal düzeltildi, açılı üç noktalı ışık, sistem başına 5 ton, sisteme göre
  pürüzlülük, "Deri saydam" düğmesi; ekran görüntüsüyle (lavapipe) doğrulandı. Gölge çalışmıyor, panelden kalktı.
- [x] "Diğer" 63 -> 20 kavram (tendon/fasya kasa, gırtlak zarları solunuma, bağlar iskelete)
- [x] `--snapshot` modu + `scripts/snapshot.sh`: ekransız sunucuda görsel denetim (Mesa lavapipe)
- [ ] tam kadın beden (kas + iskelet): açık kaynak araştırıldı, karar bekliyor

## Faz 4 - Öğrenme
- [ ] quiz: "göster, adını bul" / "adı ver, parçayı bul"
- [ ] kesit düzlemi
- [ ] favoriler (yerel depolama)

## Faz 5 - Dağıtım
- [ ] web (WASM, `trunk`), statik barındırma
- [ ] Windows / Linux paketleri (GitHub Actions)
- [ ] Android
