# rustanatomy (uygulama)

Bevy 0.20.1 + bevy_egui 0.43.1 (bevy_egui destek tablosuna göre birlikte seçildi; sürümler sabit,
yükseltme ayrı iş). Ses ve gamepad özellikleri kapalı.

Önce varlıkları üret: `cargo run --release -p anatomy-prep -- data/raw assets` (workspace kökünden).

```bash
cargo run -p rustanatomy        # masaüstü; varlıklar <workspace>/assets
trunk serve                     # bu klasörden; web, http://localhost:8080 (assets/ dist'e kopyalanır)
```

| Dosya | İş |
|---|---|
| `main.rs` | uygulama kurulumu, ışık, glb yükleme, egui paneli |
| `camera.rs` | orbit kamera: fare (sol döndür, sağ kaydır, tekerlek) + dokunmatik (1 parmak döndür, 2 parmak yakınlaştır/kaydır) |
| `quiz.rs` | quiz: "adı verilen yapıyı bul" ve "işaretli yapının adını seç"; mantık ve testler `anatomy-core/src/quiz.rs` |
| `index.html` | trunk giriş sayfası (canvas `#bevy`) |

Planlanan: `loader.rs` (parts.json, terms.json, tembel sistem yükleme), `picking.rs` (tıkla, vurgula,
izole et, X-ray), `ui/` (dil, arama, katmanlar, bilgi kartı, Hakkında), `i18n/`.

Japonca için CJK destekli font gerekir (egui varsayılan fontu Japonca göstermez).
