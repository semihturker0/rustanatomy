# rustanatomy

BodyParts3D 4.0 (CC BY 4.0) modellerinden 3D anatomi atlası. Diller: en / ja / tr.
Hedef: tarayıcıda ve eski cihazlarda hafif, hızlı; öğrenciye yönelik.

## Yapı
- `crates/anatomy-core`: ortak tipler (FmaId, Lang, System, TermTable). Bağımlılıksız kalsın.
- `crates/anatomy-prep`: ham veri -> `assets/models/<sistem>.glb` + `parts.json` + `terms.json`.
- `crates/rustanatomy`: Bevy + egui görüntüleyici.
- `data/raw/` (git dışı, `scripts/fetch-data.sh`), `data/terms/*.tsv` (elle), `assets/` (üretilir, git dışı).
- Belgeler: `docs/mimari.md`, `docs/veri-kaynaklari.md`, `docs/yol-haritasi.md`, `docs/lisans-atif.md`.

## Kurallar
- Her şeyin anahtarı FMA id. Mesh node adı = FMA id.
- Her şey Rust; Python/Blender yalnızca zorunluysa ve önce sorularak.
- Crate sürümünü ezberden yazma: `cargo add` seçsin. bevy + bevy_egui, bevy_egui
  uyumluluk tablosuna göre birlikte seçilip sabitlenir; yükseltme ayrı iş.
- Dosya biçimini tahmin etme, dosyaya bak. Doğrulanmamış bilgiye "doğrulanmadı" yaz.
- Dosya değiştiren / kuran komuttan önce söyle, onay al.
- Yalnız 4.0 verisi (CC BY 4.0). Yeni veri kaynağı = önce lisans + `docs/lisans-atif.md`.
- Performans bütçesi: web'de dosya başına < 25 MB; açılışta yalnız skeletal.glb.
- Her faz sonunda dur, özet ver, `docs/yol-haritasi.md` güncelle.

## Komutlar
- `cargo test` · `bash scripts/fetch-data.sh` · `cargo run --release -p anatomy-prep -- data/raw assets` (~1 dk)
- Kas işleri (`scripts/atolye/README.md`): `dene.sh "left deltoid"` (tek kas, ~1 dk) -> `tam.sh <ad>` (tam hat + ölçü + çizim)
  -> `yayinla.sh <ad>`. Ölçüye güvenme, resme bak.
- Görüntüleyici: `cargo run -p rustanatomy` (masaüstü) · `cd crates/rustanatomy && trunk serve` (web)
- Görsel denetim (ekran/GPU yok): `LAVAPIPE_DIR=... scripts/snapshot.sh out.png --layers skeletal` (bkz. snapshot.rs)

## Durum (16 Ara 2026)
Faz 0-2 bitti, Faz 3 sürüyor. Ayrıntı ve sıradaki işler: `docs/yol-haritasi.md` (Faz 3 adımları, "Yapılacaklar",
"Revizyon"); veri ayrıntıları `docs/veri-kaynaklari.md` 3.7.
- Kadın beden kaynakları: HRA (organlar, deri), VHF bacak seti (Andreassen, `vhf.rs`), BoneHub iskeleti (`bonehub.rs`,
  `pose.rs`), kadının kendi BT'sinden hyoid ve kostal kıkırdaklar 1-10 (`ct.rs`, `costal.rs`, anahtar `CT:<FMA>`),
  üst gövde kaslarının çoğu hâlâ
  erkekten uyarlanmış (`adapt.rs`, `MALE:`, "yaklaşık"); 112'si (16 Ara) kadının kendi kesitlerinden (`NLM:`).
- Üst gövde kasları kadının NLM renkli kesitlerinden (adım 3c) SÜRÜYOR: hizalama (`nlm.rs`, `NlmToCt`), kas dokusu
  maskesi (`nlm_tissue.rs`), yüzey ve hat bağlantısı (`nlm_muscles.rs`, `NLM:<FMA>`) hazır; kaslara bölme
  (`muscle_split.rs`, kalite kapısı, boşaltım etiketleri) ve şablon uydurma (`fit_template.rs`, ölçüler; binme `overlap.rs`; uyarlamada kayma yumuşatma), kol duruşu (`pose.rs`), deri içine çekme (`arm.rs`): 112 kas NLM (16 Ara), kalanı
  erkekten. 15 Ara: NLM-BT hizalaması kemik başına yeniden kuruldu (asıl hata buydu, 7-17 mm), iki dirsek de kesitlerden
  tamamlandı (`data/raw/bonehub-female-tam/`). İki ön kolun kasları zar çizgilerinden şablonsuz
  (`nlm-yuzey/`, uzman onayı bekliyor). Kol duruşu gerçek eklemlerle (`pose.rs`). Sıradaki: deltoid yüzeyi, yerleştirmede hacim hatası, uzman denetimi; bkz. yol haritası adım 3c sonu. Blender 4.5 bu işler için kullanıcı onayıyla kullanılıyor. Ara veriler `data/raw/nlm-vhf/derived/` (git dışı); kadın parçaları önbelleği `assets/debug/` (`cache.rs`, `frames.rs`), hat her çalışınca yazılır.
- Terimler: Japonca BodyParts3D listelerinden (`ja.rs`), Japonca font Noto Sans JP alt kümesi (`font.rs`,
  OFL); Türkçe tablo boş: Türkçe adlar uzman anatomist onayıyla girilecek (13 Ara 2026 kararı).
- Görüntüleyici: bevy 0.20.1 + bevy_egui 0.43.1 (sabit); seçim/ad/arama/katmanlar/X-ray, Beden: Erkek / Kadın.
  Panel notları: `MALE:`/`DONOR:` "yaklaşık", `CT:`/`NLM:` kaynak notu. Gölge çalışmıyor.
- Görsel denetim: `--snapshot` + `scripts/snapshot.sh` (yazılımsal Vulkan, yavaş). Görsel değişikliği kullanıcıya
  göstermeden önce ekran görüntüsüyle kontrol et.
- Hat ~4 dk (tam, sunucu boşken). Uzun işleri oturumdan bağımsız çalıştır (`setsid nohup ... &`, günlük dosyaya) ve kısa
  aralıklarla denetle: oturum kapanınca arka plan işleri ölüyor.
- Commit/push'u kullanıcı yapar: Claude commit atmaz, mesajı ve komutları verir.

## Git
Depo public (github.com/semihturker0/rustanatomy). Commit yazarı kullanıcı; Co-Authored-By satırı yok.
Sunucu yolları, kişisel bilgi, ham veri ve assets/ depoya girmez.
