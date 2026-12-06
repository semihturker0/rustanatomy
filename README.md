# rustanatomy

Açık lisanslı insan anatomisi modellerini (öncelik: BodyParts3D, CC BY 4.0) hafif,
hızlı ve çok platformlu bir 3D atlasa dönüştüren Rust projesi.
Arayüz dilleri: **İngilizce, Japonca, Türkçe**.

Durum: taslak (6 Aralık 2026). Kod yazılmadı, veri indirilmedi.

## Neden

Ticari atlaslar pahalı; açık olanlar (ör. openanatomy.org) ağır ve erişimi zor.
Hedef: tarayıcıda kurulumsuz açılan, eski bilgisayarda ve telefonda akıcı çalışan,
öğrenciye yönelik (arama, izole et, sınav) bir araç.

## Yapı

```text
rustanatomy/
├── Cargo.toml              # workspace
├── crates/
│   ├── anatomy-core/       # ortak tipler: parça, sistem, dil, terim tablosu (bağımlılıksız)
│   ├── anatomy-prep/       # veri hazırlama aracı: OBJ -> sistem bazlı .glb + parts.json
│   └── rustanatomy/        # uygulama (Bevy + egui): görüntüleyici
├── scripts/fetch-data.sh   # ham veriyi data/raw/ altına indirir (elle çalıştırılır)
├── data/
│   ├── raw/                # indirilen ham veri (git'e girmez)
│   └── terms/              # terim tabloları (en/ja/tr), elle bakımı yapılır
├── assets/                 # anatomy-prep çıktısı: models/*.glb, parts.json (git'e girmez)
└── docs/
    ├── veri-kaynaklari.md  # hangi veri nereden, lisansı ne
    ├── mimari.md           # veri akışı, kimlikler, dil desteği, performans kararları
    ├── yol-haritasi.md     # fazlar
    └── lisans-atif.md      # zorunlu atıf metinleri
```

## Başlangıç

```bash
bash scripts/fetch-data.sh          # ~200 MB indirir (BodyParts3D 4.0)
cargo run -p anatomy-prep -- data/raw assets
cargo run -p rustanatomy
```

Uygulamanın bağımlılıkları henüz eklenmedi; bkz. `crates/rustanatomy/README.md`.

## Lisans

- Kaynak kod: MIT OR Apache-2.0 (öneri; karar senin).
- 3D veri: her kaynağın kendi lisansı; atıflar `docs/lisans-atif.md` içinde ve
  uygulamanın "Hakkında" ekranında gösterilir.
