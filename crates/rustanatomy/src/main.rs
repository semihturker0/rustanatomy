//! rustanatomy: 3D anatomi atlası (Bevy + egui).
//!
//! Faz 2, adım 1: iskeleti yükle, orbit kamera, yan panel.
//! Varlıklar `anatomy-prep` çıktısıdır: <workspace>/assets/models/<sistem>.glb (bkz. docs/mimari.md).

mod camera;

use anatomy_core::{Lang, System};
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPlugin, EguiPrimaryContextPass};
use camera::{OrbitCamera, OrbitCameraPlugin};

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
        .add_plugins((EguiPlugin::default(), OrbitCameraPlugin))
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

fn side_panel(mut contexts: EguiContexts) -> Result {
    // Köşeye sabit, katlanabilir pencere: telefonda modeli kapatmasın diye katlanabilir.
    egui::Window::new("rustanatomy")
        .anchor(egui::Align2::LEFT_TOP, [8.0, 8.0])
        .resizable(false)
        .show(contexts.ctx_mut()?, |ui| {
            ui.label(format!(
                "diller: {}",
                Lang::ALL.map(|l| l.code()).join(" / ")
            ));
            ui.separator();
            ui.label(
                "Sol sürükle: döndür\nSağ sürükle: kaydır\nTekerlek / iki parmak: yakınlaştır",
            );
            ui.separator();
            ui.small("BodyParts3D © DBCLS, CC BY 4.0 (değiştirildi)");
        });
    Ok(())
}
