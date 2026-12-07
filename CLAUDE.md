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

## Durum (7 Ara 2026)
Faz 0-2 bitti, Faz 3 sürüyor. Ayrıntı ve sıradaki işler: `docs/yol-haritasi.md` (en altta "Kadın beden planı"
ve "Yapılacaklar").
- Veri hattı: iki beden (`anatomy-core::Body`): BodyParts3D erkek (12 sistem, `models/<sistem>.glb`) + HRA güncel
  kadın seti (44 GLB -> 11 sistem, kas yok, `models/female/<sistem>.glb`; eşleme `HRA_FEMALE`).
  Saf Rust sadeleştirme (`simplify.rs`, QEM; harici C/C++ yok, kullanıcı kararı) ve AO (`ao.rs`).
  Renkler sRGB tanımlanır, glTF'ye doğrusal yazılır.
- Görüntüleyici: bevy 0.20.1 + bevy_egui 0.43.1 (sabit), seçim/ad/arama/katmanlar/Gizle/X-ray/Deri saydam,
  Beden: Erkek / Kadın (her bedende aynı katman paneli, katman durumu beden başına). Kendi orbit kameramız (dokunmatik). Gölge çalışmıyor, panelden kaldırıldı.
- Yazılımsal render yavaş: çok katmanlı ekran görüntüsü 5 dk'yı aşabilir.
- Görsel denetim: `--snapshot` + `scripts/snapshot.sh` (yazılımsal Vulkan). Görsel değişikliği kullanıcıya
  göstermeden önce ekran görüntüsüyle kontrol et.
- Sıradaki (kullanıcının seçtiği sıra): (1) HRA kadın seti YAPILDI (bkz. docs/veri-kaynaklari.md 3.3), (2) VHF bacak seti
  (`data/raw/vhf-legs/final-stl.zip`, site otomatik indirmeyi 403 ile engelliyor; kullanıcı elle yükleyecek),
  pelvisler üst üste oturtularak (ICP) yerleştirilecek, (3) üst gövde iskelet/kas erkekten uyarlanacak
  ("yaklaşık" işaretli; tıp hocalarına danışılacak), sonra doku 2. ve 3. adımlar.
- `anatomy-core::Part` henüz parts.json ile eşlenmedi.

## Git
Depo public (github.com/semihturker0/rustanatomy). Commit yazarı kullanıcı; Co-Authored-By satırı yok.
Sunucu yolları, kişisel bilgi, ham veri ve assets/ depoya girmez.
