# rustanatomy (uygulama)

Bağımlılıklar bilerek eklenmedi: Bevy her sürümde API'yi değiştiriyor ve `bevy_egui`
belirli bir Bevy sürümüne bağlı. Sürümü kafadan yazmak yerine:

1. `bevy_egui` README'sindeki uyumluluk tablosundan Bevy sürümünü seç.
2. `cargo add -p rustanatomy bevy@<sürüm> bevy_egui@<uyumlu sürüm>`
3. Sürümü sabit tut; yükseltmeyi ayrı bir iş olarak yap.

Plan edilen modüller (`src/`):

| Dosya | İş |
|---|---|
| `main.rs` | uygulama kurulumu, eklentiler |
| `camera.rs` | orbit / pan / zoom, parçaya odaklanma |
| `loader.rs` | `parts.json`, `terms.json`, sistem .glb'lerini tembel yükleme |
| `picking.rs` | tıklanan parçayı bulma, vurgulama, izole et, X-ray |
| `ui/` | egui: dil seçimi, arama, katman ağacı, bilgi kartı, Hakkında (atıflar) |
| `quiz.rs` | sınav modları |
| `i18n/{en,ja,tr}.toml` | arayüz metinleri |

Japonca için CJK destekli font gerekir (egui varsayılan fontu Japonca göstermez).
