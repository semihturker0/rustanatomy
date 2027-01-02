//! rustanatomy: 3D anatomi atlası (Bevy + egui).
//!
//! Varlıklar `anatomy-prep` çıktısıdır: <workspace>/assets/models/<sistem>.glb (kadın beden:
//! models/female/<sistem>.glb), parts.json,
//! terms.json (bkz. docs/mimari.md). Panel şimdilik tek pencere; arayüz düzeni sonra elden geçecek.

// Windows'ta yayın sürümü arkada konsol penceresi açmasın.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod camera;
mod data;
mod font;
mod hair;
mod layers;
mod lens;
mod panel;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod paths;
mod picking;
mod quiz;
#[cfg(not(target_arch = "wasm32"))]
mod snapshot;
mod status;
mod store;
mod text;
mod wake;

use bevy::light::CascadeShadowConfigBuilder;
use bevy::prelude::*;
use bevy_egui::EguiPlugin;
use camera::{OrbitCamera, OrbitCameraPlugin};
use data::DataPlugin;
use layers::LayersPlugin;
use picking::SelectionPlugin;
use quiz::QuizPlugin;

/// Masaüstünde programın yanındaki assets/ (`paths.rs`); web'de sayfanın yanındaki, Android'de paketin içindeki.
fn asset_dir() -> String {
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    return paths::asset_dir().to_string_lossy().into_owned();
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    return "assets".into();
}

/// Vücudun yaklaşık merkezi (glTF koordinatları, metre): boy ~1,7 m, Y yukarı.
const BODY_CENTER: Vec3 = Vec3::new(0.0, 0.85, 0.1);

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
    .add_plugins((
        EguiPlugin::default(),
        font::FontPlugin,
        panel::PanelPlugin,
        store::StorePlugin,
        wake::WakePlugin,
    ))
    .add_systems(Startup, setup);
    add_common(&mut app);
    app.run();
}

fn asset_plugin() -> AssetPlugin {
    AssetPlugin {
        file_path: asset_dir(),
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
        OrbitCamera::new(BODY_CENTER, 2.4),
        lens::Lens::projection(),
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
