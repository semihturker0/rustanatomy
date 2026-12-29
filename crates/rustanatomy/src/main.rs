//! rustanatomy: 3D anatomi atlası (Bevy + egui).
//!
//! Varlıklar `anatomy-prep` çıktısıdır: <workspace>/assets/models/<sistem>.glb (kadın beden:
//! models/female/<sistem>.glb), parts.json,
//! terms.json (bkz. docs/mimari.md). Panel şimdilik tek pencere; arayüz düzeni sonra elden geçecek.

mod camera;
mod data;
mod font;
mod layers;
mod picking;
mod quiz;
#[cfg(not(target_arch = "wasm32"))]
mod snapshot;

use anatomy_core::{Body, Lang, System};
use bevy::light::CascadeShadowConfigBuilder;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPlugin, EguiPrimaryContextPass};
use camera::{OrbitCamera, OrbitCameraPlugin};
use data::{DataPlugin, Parts, Search, Terms};
use layers::{LayerState, Layers, LayersPlugin};
use picking::{Selection, SelectionPlugin, SkinXRay, ViewMode};
use quiz::{Quiz, QuizPlugin};

/// Masaüstünde workspace kökündeki assets/; web'de sayfanın yanındaki assets/.
#[cfg(not(target_arch = "wasm32"))]
const ASSET_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets");
#[cfg(target_arch = "wasm32")]
const ASSET_DIR: &str = "assets";

/// Vücudun yaklaşık merkezi (glTF koordinatları, metre): boy ~1,7 m, Y yukarı.
const BODY_CENTER: Vec3 = Vec3::new(0.0, 0.85, 0.1);

/// Arama sonuç listesinin uzunluğu.
const SEARCH_LIMIT: usize = 8;

fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(args) = snapshot::parse() {
        run_snapshot(args);
        return;
    }
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(asset_plugin()).set(WindowPlugin {
        primary_window: Some(Window {
            title: "rustanatomy".into(),
            canvas: Some("#bevy".into()),
            fit_canvas_to_parent: true,
            ..default()
        }),
        ..default()
    }))
    .add_plugins((EguiPlugin::default(), font::FontPlugin))
    .add_systems(Startup, setup)
    .add_systems(EguiPrimaryContextPass, side_panel);
    add_common(&mut app);
    app.run();
}

fn asset_plugin() -> AssetPlugin {
    AssetPlugin {
        file_path: ASSET_DIR.into(),
        // .meta dosyamız yok. Web sunucuları (trunk dahil) olmayan dosyaya 404 yerine
        // index.html döndürebiliyor; Bevy onu meta sanıp yüklemeyi bırakıyordu.
        meta_check: bevy::asset::AssetMetaCheck::Never,
        ..default()
    }
}

/// Işık düzeni. WebGL2'de Bevy yalnız **1** yönlü ışık çiziyor (tarayıcı günlüğü: "The amount of
/// directional lights of 3 is exceeding the supported limit of 1"; 7 Ara 2026). Masaüstünde üç noktalı ışık;
/// web'de tek ana ışık biraz daha önden, eksik dolgu/arka ışığı daha güçlü ortam ışığı karşılar.
#[cfg(not(target_arch = "wasm32"))]
const AMBIENT: f32 = 220.0;
#[cfg(target_arch = "wasm32")]
const AMBIENT: f32 = 700.0;
#[cfg(not(target_arch = "wasm32"))]
const KEY_LUX: f32 = 7000.0;
#[cfg(target_arch = "wasm32")]
const KEY_LUX: f32 = 9000.0;
#[cfg(not(target_arch = "wasm32"))]
const KEY_DIR: Vec3 = Vec3::new(-0.55, -0.6, -0.6);
#[cfg(target_arch = "wasm32")]
const KEY_DIR: Vec3 = Vec3::new(-0.4, -0.45, -0.8);

/// Pencereli uygulama ile ekran görüntüsü modunun ortak parçaları.
fn add_common(app: &mut App) {
    app.add_plugins((OrbitCameraPlugin, DataPlugin, SelectionPlugin, LayersPlugin))
        .add_plugins(QuizPlugin)
        .insert_resource(UiLang(Lang::En))
        .insert_resource(ClearColor(Color::srgb(0.12, 0.13, 0.15)))
        // Ortam ışığı modelin karanlık kalmaması için yeterli; hacmi yönlü ışıklar verir.
        .insert_resource(GlobalAmbientLight {
            brightness: AMBIENT,
            ..default()
        })
        .insert_resource(Shadows(false))
        .add_systems(Update, apply_shadows);
}

/// `--snapshot`: pencere yok, kamera resme çizer, PNG kaydedip çıkar (bkz. snapshot.rs).
#[cfg(not(target_arch = "wasm32"))]
fn run_snapshot(args: snapshot::SnapshotArgs) {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(asset_plugin())
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: bevy::window::ExitCondition::DontExit,
                ..default()
            })
            .disable::<bevy::winit::WinitPlugin>(),
    )
    .add_plugins(bevy::app::ScheduleRunnerPlugin::run_loop(
        std::time::Duration::from_secs_f64(1.0 / 30.0),
    ))
    .add_plugins(snapshot::SnapshotPlugin)
    .insert_resource(args)
    .add_systems(Startup, setup_snapshot);
    add_common(&mut app);
    app.run();
}

#[cfg(not(target_arch = "wasm32"))]
fn setup_snapshot(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    args: Res<snapshot::SnapshotArgs>,
) {
    let (target, handle) = snapshot::target(&mut images, &args);
    commands.insert_resource(snapshot::SnapshotImage(handle));
    spawn_camera(&mut commands, Some(target));
}

/// Gölge: panelden kaldırıldı (tarayıcıda rengi söndürüyordu, sebep araştırılıyor);
/// yalnız ekran görüntüsü modunda `--shadows` ile denenir.
#[derive(Resource, PartialEq)]
struct Shadows(bool);

/// Gölge düşüren ana ışık.
#[derive(Component)]
struct KeyLight;

fn setup(mut commands: Commands) {
    spawn_camera(&mut commands, None);
}

/// Kamera ve ona bağlı ışıklar. `target`: ekran görüntüsü modunda resim hedefi.
fn spawn_camera(commands: &mut Commands, target: Option<bevy::camera::RenderTarget>) {
    // Üç noktalı ışık, hepsi kameraya bağlı: model hangi açıdan bakılırsa bakılsın aynı aydınlanır.
    // Ana ışık sağ üstten, dolgu soldan (gölgeleri yumuşatır), arka ışık arkadan (kenarları ayırır).
    // Modeller layers.rs'ten yüklenir (açılışta yalnız iskelet).
    let mut cam = commands.spawn((
        Camera3d::default(),
        OrbitCamera {
            target: BODY_CENTER,
            yaw: 0.0,
            pitch: 0.0,
            distance: 2.4,
        },
        Transform::default(),
    ));
    if let Some(t) = target {
        cam.insert(t);
    }
    cam.with_children(|cam| {
        cam.spawn((
            KeyLight,
            DirectionalLight {
                illuminance: KEY_LUX,
                shadow_maps_enabled: false,
                ..default()
            },
            // Sahne ~2 m: tek kademe ve kısa mesafe gölgeyi keskin tutar.
            CascadeShadowConfigBuilder {
                num_cascades: 1,
                minimum_distance: 0.01,
                maximum_distance: 6.0,
                ..default()
            }
            .build(),
            // Sağ üstten ~45°: önden gelen ışık hacmi yok eder, yandan gelen girinti ve çıkıntıyı gösterir.
            Transform::default().looking_to(KEY_DIR, Vec3::Y),
        ));
        // WebGL2 tek yönlü ışık destekliyor: dolgu ve arka ışık yalnız masaüstünde.
        if cfg!(target_arch = "wasm32") {
            return;
        }
        cam.spawn((
            DirectionalLight {
                illuminance: 2200.0,
                color: Color::srgb(0.9, 0.93, 1.0), // hafif soğuk dolgu
                ..default()
            },
            Transform::default().looking_to(Vec3::new(0.75, 0.1, -0.5), Vec3::Y),
        ));
        cam.spawn((
            DirectionalLight {
                illuminance: 2500.0,
                ..default()
            },
            // Arkadan kameraya doğru, biraz yukarıdan.
            Transform::default().looking_to(Vec3::new(-0.2, -0.45, 1.0), Vec3::Y),
        ));
    });
}

fn apply_shadows(shadows: Res<Shadows>, mut lights: Query<&mut DirectionalLight, With<KeyLight>>) {
    if !shadows.is_changed() {
        return;
    }
    for mut l in &mut lights {
        l.shadow_maps_enabled = shadows.0;
    }
}

/// Seçili arayüz/terim dili.
#[derive(Resource)]
struct UiLang(Lang);

/// Dil düğmesinin yazısı. "日本語" egui'nin varsayılan fontunda yok: Japonca font (`font.rs`) yüklenene kadar
/// Latin harfle.
fn lang_label(l: Lang, ja_font: bool) -> &'static str {
    match l {
        Lang::En => "English",
        Lang::Ja if ja_font => "日本語",
        Lang::Ja => "Japanese",
        Lang::Tr => "Türkçe",
    }
}

/// Sistem adları. Japonca'da şimdilik İngilizce (Japonca karşılıkları ve fontta glifleri eklenmedi).
fn system_label(s: System, lang: Lang) -> &'static str {
    let tr = lang == Lang::Tr;
    match s {
        System::Skeletal => {
            if tr {
                "İskelet"
            } else {
                "Skeletal"
            }
        }
        System::Muscular => {
            if tr {
                "Kas"
            } else {
                "Muscular"
            }
        }
        System::Nervous => {
            if tr {
                "Sinir"
            } else {
                "Nervous"
            }
        }
        System::Cardiovascular => {
            if tr {
                "Dolaşım"
            } else {
                "Cardiovascular"
            }
        }
        System::Respiratory => {
            if tr {
                "Solunum"
            } else {
                "Respiratory"
            }
        }
        System::Digestive => {
            if tr {
                "Sindirim"
            } else {
                "Digestive"
            }
        }
        System::Urinary => {
            if tr {
                "Üriner"
            } else {
                "Urinary"
            }
        }
        System::Reproductive => {
            if tr {
                "Üreme"
            } else {
                "Reproductive"
            }
        }
        System::Sensory => {
            if tr {
                "Duyu (göz)"
            } else {
                "Sensory (eye)"
            }
        }
        System::Endocrine => {
            if tr {
                "Endokrin"
            } else {
                "Endocrine"
            }
        }
        System::Integumentary => {
            if tr {
                "Deri"
            } else {
                "Integumentary"
            }
        }
        System::Other => {
            if tr {
                "Diğer"
            } else {
                "Other"
            }
        }
    }
}

fn body_label(b: Body, lang: Lang) -> &'static str {
    match (b, lang == Lang::Tr) {
        (Body::Male, true) => "Erkek",
        (Body::Male, false) => "Male",
        (Body::Female, true) => "Kadın",
        (Body::Female, false) => "Female",
    }
}

/// Bedenin sınır kutusu: beden değişince kamera buraya odaklanır.
fn body_bounds(parts: &Parts, body: Body) -> Option<(Vec3, Vec3)> {
    parts
        .0
        .values()
        .filter(|p| p.body() == body)
        .map(|p| (Vec3::from(p.min), Vec3::from(p.max)))
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

/// Panelin altı: kamera yardımı ve kaynak atfı.
fn footer(ui: &mut egui::Ui, body: Body) {
    ui.small("Sol sürükle: döndür · Sağ: kaydır · Tekerlek / iki parmak: yakınlaştır");
    match body {
        Body::Female => {
            // Metinler docs/lisans-atif.md ile aynı tutulur (CC BY 4.0 ve NLM şartları).
            ui.small("Veriler (CC BY 4.0, hepsi değiştirildi):");
            ui.small("• Human Reference Atlas (HuBMAP), 3D Reference Organs, female");
            ui.small("• BodyParts3D, © The Database Center for Life Science (erkekten uyarlanan parçalar)");
            ui.small("• Visible-Human-3d-Models, S. H. Alavi, M. Asseln, 2026, doi:10.57967/hf/10464");
            ui.small("• Andreassen vd. 2023, Sci Data 10, 34, doi:10.1038/s41597-022-01905-2");
            ui.small("Courtesy of the U.S. National Library of Medicine. NLM bu uygulamayı onaylamamıştır; modeller NLM'nin en güncel verisini yansıtmayabilir.");
        }
        Body::Male => {
            ui.small("BodyParts3D © DBCLS, CC BY 4.0 (değiştirildi)");
        }
    }
}

/// Arama kutusunun metni (kareler arasında kalır).
#[derive(Default)]
struct SearchText(String);

#[allow(clippy::too_many_arguments)]
fn side_panel(
    mut contexts: EguiContexts,
    mut lang: ResMut<UiLang>,
    mut selection: ResMut<Selection>,
    mut mode: ResMut<ViewMode>,
    mut skin: ResMut<SkinXRay>,
    mut layers: ResMut<Layers>,
    assets: Res<AssetServer>,
    parts: Res<Parts>,
    terms: Res<Terms>,
    search: Res<Search>,
    mut query: Local<SearchText>,
    ja_font: Res<font::JaFont>,
    mut cams: Query<&mut OrbitCamera>,
    mut quiz: ResMut<Quiz>,
) -> Result {
    let lang_now = lang.0;
    let tr = lang_now == Lang::Tr;
    let body_now = layers.body();
    // Beden değişimi pencere kapandıktan sonra uygulanır (kamera da yeniden odaklanır).
    let mut switch_body: Option<Body> = None;
    // Seç + sistemini aç + odakla (arama sonucu ve "Odakla" düğmesi).
    let mut go_to: Option<String> = None;

    // Köşeye sabit, katlanabilir pencere: telefonda modeli kapatmasın diye katlanabilir.
    egui::Window::new("rustanatomy")
        .anchor(egui::Align2::LEFT_TOP, [8.0, 8.0])
        .resizable(false)
        .default_width(270.0)
        .show(contexts.ctx_mut()?, |ui| {
            ui.horizontal(|ui| {
                for l in Lang::ALL {
                    ui.selectable_value(&mut lang.0, l, lang_label(l, ja_font.0));
                }
            });
            ui.separator();

            // Quiz sürerken panelin geri kalanı gizli: arama ve seçim bilgisi cevabı söyler.
            if quiz.running() {
                quiz::round_ui(ui, &mut quiz, &terms, lang_now);
                ui.separator();
                footer(ui, body_now);
                return;
            }

            // Beden: BodyParts3D erkek ya da HRA kadın (ayrı kaynak, birlikte gösterilmez).
            ui.horizontal(|ui| {
                ui.label(if tr { "Beden:" } else { "Body:" });
                for b in Body::ALL {
                    if ui
                        .selectable_label(body_now == b, body_label(b, lang_now))
                        .clicked()
                    {
                        switch_body = Some(b);
                    }
                }
            });
            // Deri saydam: iç yapılar görünür, deriye taşan damar/fasya sorunu da kaybolur.
            let mut s = skin.0;
            if ui
                .checkbox(
                    &mut s,
                    if tr {
                        "Deri saydam"
                    } else {
                        "Transparent skin"
                    },
                )
                .changed()
            {
                skin.0 = s;
            }
            ui.separator();

            // Arama
            ui.add(
                egui::TextEdit::singleline(&mut query.0)
                    .hint_text("Ara: femur, kalça, heart…")
                    .desired_width(f32::INFINITY),
            );
            if !query.0.trim().is_empty() {
                let hits = search.0.query(&query.0, SEARCH_LIMIT);
                if hits.is_empty() {
                    ui.small("Sonuç yok.");
                }
                for id in hits {
                    let part = parts.0.get(&id.0);
                    let sys = part.and_then(|p| System::from_stem(&p.system));
                    // Aynı organ iki bedende de olabilir (kalp): beden adı da yazılır.
                    let label = format!(
                        "{}  ·  {}  ·  {}",
                        terms.name(&id.0, lang_now).0,
                        sys.map_or("?", |s| system_label(s, lang_now)),
                        part.map_or("?", |p| body_label(p.body(), lang_now))
                    );
                    if ui
                        .selectable_label(selection.0.as_deref() == Some(id.0.as_str()), label)
                        .clicked()
                    {
                        go_to = Some(id.0.clone());
                    }
                }
            }
            ui.separator();

            // Sistemler
            egui::CollapsingHeader::new(if lang_now == Lang::Tr {
                "Sistemler"
            } else {
                "Systems"
            })
            .default_open(false)
            .show(ui, |ui| {
                for sys in System::ALL {
                    // Bu bedende parçası olmayan sistem (kadında kas) listelenmez.
                    let count = parts
                        .0
                        .values()
                        .filter(|p| p.system == sys.file_stem() && p.body() == body_now)
                        .count();
                    if count == 0 {
                        continue;
                    }
                    let mut on = layers.is_visible(sys);
                    ui.horizontal(|ui| {
                        if ui
                            .checkbox(
                                &mut on,
                                format!("{} ({count})", system_label(sys, lang_now)),
                            )
                            .changed()
                        {
                            layers.set(sys, on);
                        }
                        match layers.state(sys, &assets) {
                            LayerState::Loading => {
                                ui.small("yükleniyor…");
                            }
                            LayerState::Failed => {
                                ui.small("yüklenemedi");
                            }
                            LayerState::Off | LayerState::Ready => {}
                        }
                    });
                }
            });
            ui.separator();

            // Quiz: açık katmanlar ve terimler yüklenmeden başlatılamaz.
            let ready = !parts.0.is_empty()
                && !search.0.is_empty()
                && System::ALL
                    .iter()
                    .all(|s| layers.state(*s, &assets) != LayerState::Loading);
            if let Some(id) = quiz::menu_ui(ui, &mut quiz, &terms, lang_now, ready) {
                go_to = Some(id);
            }
            ui.separator();

            // Seçili parça
            match selection.0.clone() {
                None => {
                    ui.label("Bir parçaya tıkla ya da ara.");
                }
                Some(fma) => {
                    let (name, missing) = terms.name(&fma, lang_now);
                    ui.heading(name);
                    if missing {
                        ui.small("(bu dilde çeviri yok, İngilizce gösteriliyor)");
                    }
                    // `MALE:` anahtarı: kadın bedeninde eksik olan yapı erkek modelden uyarlandı.
                    if fma.starts_with("MALE:") {
                        ui.colored_label(
                            egui::Color32::from_rgb(230, 180, 80),
                            if tr {
                                "yaklaşık: erkek modelden uyarlandı"
                            } else {
                                "approximate: adapted from the male model"
                            },
                        );
                    } else if fma.starts_with("DONOR:") {
                        // `DONOR:` anahtarı: başka bir kadının taramasından uyarlandı (ör. Utah humerusu).
                        ui.colored_label(
                            egui::Color32::from_rgb(230, 180, 80),
                            if tr {
                                "yaklaşık: başka bir kadının taramasından uyarlandı"
                            } else {
                                "approximate: adapted from another woman's scan"
                            },
                        );
                    } else if fma.starts_with("CT:") {
                        // `CT:` anahtarı: aynı kadının BT'sinden bu projede segmente edildi (ör. hyoid).
                        ui.small(if tr {
                            "kaynak: bu kadının BT'sinden çıkarıldı"
                        } else {
                            "source: segmented from this woman's CT"
                        });
                    } else if fma.starts_with("NLM:") {
                        // `NLM:` anahtarı: aynı kadının NLM renkli kesitlerinden bu projede segmente edildi (kaslar).
                        ui.small(if tr {
                            "kaynak: bu kadının renkli kesitlerinden"
                        } else {
                            "source: this woman's color cryosections"
                        });
                    }
                    if let Some(p) = parts.0.get(&fma) {
                        if let Some(s) = System::from_stem(&p.system) {
                            ui.label(format!("sistem: {}", system_label(s, lang_now)));
                        }
                        if let Some(parent) = &p.parent {
                            ui.label(format!("üst yapı: {}", terms.name(parent, lang_now).0));
                        }
                    }
                    ui.small(format!(
                        "{fma} · {} OBJ",
                        parts.0.get(&fma).map_or(0, |p| p.files.len())
                    ));
                    ui.horizontal(|ui| {
                        if ui.button("Odakla").clicked() {
                            go_to = Some(fma.clone());
                        }
                        if ui.button("Seçimi kaldır (Esc)").clicked() {
                            selection.0 = None;
                        }
                    });
                    // Diğer parçalar nasıl görünsün: Bevy değişikliği yalnız değer değişince görür.
                    let mut m = *mode;
                    ui.horizontal(|ui| {
                        ui.label("Diğerleri:");
                        ui.selectable_value(&mut m, ViewMode::Normal, "Normal");
                        ui.selectable_value(&mut m, ViewMode::Isolate, "Gizle");
                        ui.selectable_value(&mut m, ViewMode::XRay, "X-ray");
                    });
                    if m != *mode {
                        *mode = m;
                    }
                }
            }

            ui.separator();
            footer(ui, body_now);
        });

    if let Some(body) = switch_body {
        if body != layers.body() {
            layers.set_body(body);
            selection.0 = None; // seçim öteki bedende kalmasın
            if let Ok(mut cam) = cams.single_mut() {
                match (body, body_bounds(&parts, body)) {
                    (Body::Female, Some((min, max))) => cam.focus(min, max),
                    _ => {
                        cam.target = BODY_CENTER;
                        cam.distance = 2.4;
                    }
                }
                cam.yaw = 0.0;
                cam.pitch = 0.0;
            }
        }
    }

    if let Some(fma) = go_to {
        if let Some(p) = parts.0.get(&fma) {
            if p.body() != layers.body() {
                layers.set_body(p.body()); // sonuç öteki bedendeyse oraya geç
            }
            if let Some(s) = System::from_stem(&p.system) {
                if !layers.is_visible(s) {
                    layers.set(s, true); // kapalı sistemdeki parça seçilince sistemi aç
                }
            }
            if let Ok(mut cam) = cams.single_mut() {
                cam.focus(Vec3::from(p.min), Vec3::from(p.max));
            }
        }
        if selection.0.as_deref() != Some(fma.as_str()) {
            selection.0 = Some(fma);
        }
    }
    Ok(())
}
