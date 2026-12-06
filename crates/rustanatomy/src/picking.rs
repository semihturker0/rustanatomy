//! Tıklayınca parça seçimi ve vurgulama.
//!
//! glTF yükleyicisi her primitive'e mesh adını `GltfMeshName` olarak verir; anatomy-prep mesh adını
//! FMA id yazdığı için tıklanan varlıktan kavram doğrudan okunur. Kavramın tüm primitive'leri
//! (birden çok OBJ'den oluşanlar) birlikte vurgulanır.

use crate::camera::DragDistance;
use bevy::gltf::GltfMeshName;
use bevy::picking::events::PointerClick;
use bevy::picking::pointer::PointerButton;
use bevy::prelude::*;

/// Sürükleme bundan uzunsa (piksel) tıklama sayılmaz: kamerayı döndürürken seçim değişmesin.
const CLICK_SLOP: f32 = 6.0;

/// Seçili kavramın FMA id'si.
#[derive(Resource, Default)]
pub struct Selection(pub Option<String>);

/// Primitive'in glTF'den gelen özgün materyali (vurgu kalkınca geri konur).
#[derive(Component)]
struct BaseMaterial(Handle<StandardMaterial>);

#[derive(Resource)]
struct HighlightMaterial(Handle<StandardMaterial>);

pub struct SelectionPlugin;

impl Plugin for SelectionPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MeshPickingPlugin)
            .init_resource::<Selection>()
            .add_systems(Startup, create_highlight)
            .add_systems(
                Update,
                (remember_base, clear_on_escape, apply_highlight).chain(),
            )
            .add_observer(on_click);
    }
}

fn create_highlight(mut commands: Commands, mut materials: ResMut<Assets<StandardMaterial>>) {
    let handle = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.72, 0.15),
        emissive: LinearRgba::rgb(0.25, 0.15, 0.0),
        perceptual_roughness: 0.6,
        ..default()
    });
    commands.insert_resource(HighlightMaterial(handle));
}

fn on_click(
    mut click: On<PointerClick>,
    names: Query<&GltfMeshName>,
    drag: Res<DragDistance>,
    mut selection: ResMut<Selection>,
) {
    // Olay ebeveynlere yayılır; ilk (tıklanan) varlıkta işleyip yayılmayı durdur.
    click.propagate(false);
    if click.button != PointerButton::Primary || drag.0 > CLICK_SLOP {
        return;
    }
    if let Ok(name) = names.get(click.event_target()) {
        selection.0 = Some(name.0.clone());
    }
}

fn clear_on_escape(keys: Res<ButtonInput<KeyCode>>, mut selection: ResMut<Selection>) {
    if keys.just_pressed(KeyCode::Escape) && selection.0.is_some() {
        selection.0 = None;
    }
}

/// Henüz özgün materyali kaydedilmemiş glTF primitive'leri.
type NewMeshes<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static MeshMaterial3d<StandardMaterial>),
    (With<GltfMeshName>, Without<BaseMaterial>),
>;

fn remember_base(mut commands: Commands, new: NewMeshes) {
    for (entity, material) in &new {
        commands
            .entity(entity)
            .insert(BaseMaterial(material.0.clone()));
    }
}

fn apply_highlight(
    selection: Res<Selection>,
    highlight: Res<HighlightMaterial>,
    added: Query<(), Added<BaseMaterial>>,
    mut meshes: Query<(
        &GltfMeshName,
        &BaseMaterial,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    // Seçim değişince ya da yeni sistem yüklenince.
    if !selection.is_changed() && added.is_empty() {
        return;
    }
    for (name, base, mut material) in &mut meshes {
        let want = if selection.0.as_deref() == Some(name.0.as_str()) {
            &highlight.0
        } else {
            &base.0
        };
        if material.0 != *want {
            material.0 = want.clone();
        }
    }
}
