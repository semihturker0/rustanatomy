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
- Görüntüleyici: `cargo run -p rustanatomy` (masaüstü) · `cd crates/rustanatomy && trunk serve` (web)
- Görsel denetim (ekran/GPU yok): `LAVAPIPE_DIR=... scripts/snapshot.sh out.png --layers skeletal` (bkz. snapshot.rs)

## Durum (6 Ara 2026)
Faz 1 bitti: `anatomy-prep` 12 sistem .glb (toplam 55 MB, en büyük 9,3 MB) + parts.json + terms.json üretiyor.
Sistem ataması `element_parts`'tan (inclusion ağacından değil); kökler `systems.rs`'te, öncelik sıralı.
Sadeleştirme saf Rust (`simplify.rs`, QEM); kullanıcı kararı: harici C/C++ (meshopt) yok.
Faz 2 sürüyor: bevy 0.20.1 + bevy_egui 0.43.1 (sabit; yükseltme ayrı iş), ses/gamepad kapalı.
Kendi orbit kameramız (`camera.rs`, fare + dokunmatik); bevy'nin pan_orbit_camera'sı dokunmatik desteklemiyor.
Geliştirme sunucusunda ekran/GPU yok: görsel kontrol web (trunk) üzerinden, kullanıcının tarayıcısında.
`anatomy-core::Part` henüz parts.json ile eşlenmedi (yükleyiciyle birlikte).

## Git
Depo public (github.com/semihturker0/rustanatomy). Commit yazarı kullanıcı; Co-Authored-By satırı yok.
Sunucu yolları, kişisel bilgi, ham veri ve assets/ depoya girmez.
