//! rustanatomy: 3D anatomi atlası (Bevy + egui).
//!
//! Faz 2, adım 1: iskeleti yükle, orbit kamera, yan panel.
//! Varlıklar `anatomy-prep` çıktısıdır: <workspace>/assets/models/<sistem>.glb (bkz. docs/mimari.md).

mod camera;
mod data;
mod picking;

use anatomy_core::{Lang, System};
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPlugin, EguiPrimaryContextPass};
use camera::{OrbitCamera, OrbitCameraPlugin};
use data::{DataPlugin, Parts, Terms};
use picking::{Selection, SelectionPlugin, ViewMode};

/// Masaüstünde workspace kökündeki assets/; web'de sayfanın yanındaki assets/.
#[cfg(not(target_arch = "wasm32"))]
const ASSET_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets");
#[cfg(target_arch = "wasm32")]
const ASSET_DIR: &str = "assets";

/// Vücudun yaklaşık merkezi (glTF koordinatları, metre): boy ~1,7 m, Y yukarı.
const BODY_CENTER: Vec3 = Vec3::new(0.0, 0.85, 0.1);

fn main() {
    App::new()
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: ASSET_DIR.into(),
                    // .meta dosyamız yok. Web sunucuları (trunk dahil) olmayan dosyaya 404 yerine
                    // index.html döndürebiliyor; Bevy onu meta sanıp yüklemeyi bırakıyordu.
                    meta_check: bevy::asset::AssetMetaCheck::Never,
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "rustanatomy".into(),
                        canvas: Some("#bevy".into()),
                        fit_canvas_to_parent: true,
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins((
            EguiPlugin::default(),
            OrbitCameraPlugin,
            DataPlugin,
            SelectionPlugin,
        ))
        .insert_resource(UiLang(Lang::En))
        .insert_resource(ClearColor(Color::srgb(0.12, 0.13, 0.15)))
        .insert_resource(GlobalAmbientLight {
            brightness: 300.0,
            ..default()
        })
        .add_systems(Startup, setup)
        .add_systems(EguiPrimaryContextPass, side_panel)
        .run();
}

fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    // Işık kameraya bağlı: model hangi açıdan bakılırsa bakılsın önden aydınlanır.
    commands
        .spawn((
            Camera3d::default(),
            OrbitCamera {
                target: BODY_CENTER,
                yaw: 0.0,
                pitch: 0.0,
                distance: 2.4,
            },
            Transform::default(),
        ))
        .with_child((
            DirectionalLight {
                illuminance: 6000.0,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_xyz(0.3, 0.5, 0.0).looking_at(Vec3::NEG_Z, Vec3::Y),
        ));

    let path = format!("models/{}.glb", System::Skeletal.file_stem());
    commands.spawn(WorldAssetRoot(
        assets.load(GltfAssetLabel::Scene(0).from_asset(path)),
    ));
}

/// Seçili arayüz/terim dili.
#[derive(Resource)]
struct UiLang(Lang);

fn lang_label(l: Lang) -> &'static str {
    match l {
        Lang::En => "English",
        // "日本語" egui varsayılan fontunda yok (kare kutu); CJK font gelene kadar Latin harfle.
        Lang::Ja => "Japanese",
        Lang::Tr => "Türkçe",
    }
}

fn side_panel(
    mut contexts: EguiContexts,
    mut lang: ResMut<UiLang>,
    mut selection: ResMut<Selection>,
    mut mode: ResMut<ViewMode>,
    parts: Res<Parts>,
    terms: Res<Terms>,
    mut cams: Query<&mut OrbitCamera>,
) -> Result {
    // Köşeye sabit, katlanabilir pencere: telefonda modeli kapatmasın diye katlanabilir.
    egui::Window::new("rustanatomy")
        .anchor(egui::Align2::LEFT_TOP, [8.0, 8.0])
        .resizable(false)
        .default_width(260.0)
        .show(contexts.ctx_mut()?, |ui| {
            ui.horizontal(|ui| {
                for l in Lang::ALL {
                    ui.selectable_value(&mut lang.0, l, lang_label(l));
                }
            });
            ui.separator();

            match selection.0.clone() {
                None => {
                    ui.label("Bir parçaya tıkla.");
                }
                Some(fma) => {
                    let (name, missing) = terms.name(&fma, lang.0);
                    ui.heading(name);
                    if missing {
                        ui.small("(bu dilde çeviri yok, İngilizce gösteriliyor)");
                    }
                    if let Some(p) = parts.0.get(&fma) {
                        ui.label(format!("sistem: {}", p.system));
                        if let Some(parent) = &p.parent {
                            ui.label(format!("üst yapı: {}", terms.name(parent, lang.0).0));
                        }
                    }
                    ui.small(format!(
                        "{fma} · {} OBJ",
                        parts.0.get(&fma).map_or(0, |p| p.files.len())
                    ));
                    ui.horizontal(|ui| {
                        if let Some(p) = parts.0.get(&fma) {
                            if ui.button("Odakla").clicked() {
                                if let Ok(mut cam) = cams.single_mut() {
                                    let (min, max) = (Vec3::from(p.min), Vec3::from(p.max));
                                    cam.target = (min + max) / 2.0;
                                    // Kutunun en uzun kenarı ekranı rahat dolduracak kadar uzaklık.
                                    cam.distance = ((max - min).max_element() * 2.5).max(0.08);
                                }
                            }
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
            ui.small("Sol sürükle: döndür · Sağ: kaydır · Tekerlek / iki parmak: yakınlaştır");
            ui.small("BodyParts3D © DBCLS, CC BY 4.0 (değiştirildi)");
        });
    Ok(())
}
