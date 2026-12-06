# rustanatomy

Açık lisanslı insan anatomisi modellerini (BodyParts3D ve Human Reference Atlas, ikisi de CC BY 4.0) hafif,
hızlı ve çok platformlu bir 3D atlasa dönüştüren Rust projesi.
Arayüz dilleri: **İngilizce, Japonca, Türkçe**.

Durum (Aralık 2026): veri hazırlama hattı çalışıyor (Faz 1); görüntüleyici yapım aşamasında (Faz 2).
Ayrıntı: `docs/yol-haritasi.md`.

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
bash scripts/fetch-data.sh                              # ~145 MB indirir (BodyParts3D 4.0)
cargo run --release -p anatomy-prep -- data/raw assets  # assets/: 12 sistem .glb (~55 MB) + JSON
cargo run -p rustanatomy                                # masaüstü görüntüleyici
```

Tarayıcıda (WebAssembly):

```bash
rustup target add wasm32-unknown-unknown
cargo install --locked trunk
cd crates/rustanatomy && trunk serve                    # http://localhost:8080
```

Linux masaüstünde X11 geliştirme kütüphaneleri gerekir (bkz. bevy ve bevy_egui belgeleri).

## Lisans

- Kaynak kod: [MIT](LICENSE-MIT) veya [Apache-2.0](LICENSE-APACHE), hangisini isterseniz.
- 3D veri: her kaynağın kendi lisansı; atıflar `docs/lisans-atif.md` içinde ve
  uygulamanın "Hakkında" ekranında gösterilir.
