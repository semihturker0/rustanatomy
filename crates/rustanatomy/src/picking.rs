//! Tıklayınca parça seçimi ve vurgulama.
//!
//! glTF yükleyicisi her primitive'e mesh adını `GltfMeshName` olarak verir; anatomy-prep mesh adını
//! FMA id yazdığı için tıklanan varlıktan kavram doğrudan okunur. Kavramın tüm primitive'leri
//! (birden çok OBJ'den oluşanlar) birlikte vurgulanır.
//!
//! Görünüm modları (yalnız bir parça seçiliyken etkili):
//! - İzole: seçili olmayanlar gizlenir (gizli parça tıklanamaz).
//! - X-ray: seçili olmayanlar kendi renklerinin yarı saydam kopyasıyla çizilir.

use crate::camera::DragDistance;
use crate::data::Parts;
use crate::hair::HairView;
use crate::layers::Layers;
use crate::quiz::Quiz;
use anatomy_core::region::Region;
use anatomy_core::{Body, System};
use bevy::gltf::GltfMeshName;
use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::input::touch::Touches;
use bevy::input::InputSystems;
use bevy::picking::events::PointerClick;
use bevy::picking::mesh_picking::MeshPickingSettings;
use bevy::picking::pointer::PointerButton;
use bevy::picking::PickingSystems;
use bevy::prelude::*;
use std::collections::{HashMap, HashSet};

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

/// Seçili olmayan parçaların nasıl gösterileceği.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    #[default]
    Normal,
    Isolate,
    XRay,
}

/// X-ray'da saydamlık (0 = görünmez, 1 = opak).
const XRAY_ALPHA: f32 = 0.12;

/// Deri yarı saydam mı (seçimden bağımsız). Deriye çok yakın damar ve fasyalar derinin üstüne
/// taşabiliyor (kaynak veri); deri saydamken hem bu görünmez hem iç yapılar görünür.
#[derive(Resource, Default, PartialEq)]
pub struct SkinXRay(pub bool);

/// Tek tek gizlenen yapılar (kasları soymak için). Seçilen yapı gizliyse de görünür.
#[derive(Resource, Default)]
pub struct Hidden(pub HashSet<String>);

impl Hidden {
    /// Gösterilen bedende kaç yapı gizli? Öbür bedende gizlenenler orada kalır.
    pub fn count(&self, parts: &Parts, body: Body) -> usize {
        self.0.iter().filter(|id| of_body(parts, id, body)).count()
    }

    /// Yalnız gösterilen bedenin gizlilerini geri getir.
    pub fn show_all(&mut self, parts: &Parts, body: Body) {
        self.0.retain(|id| !of_body(parts, id, body));
    }
}

/// Listede olmayan yapı her bedende sayılır: geri getirilemez kalmasın.
fn of_body(parts: &Parts, id: &str, body: Body) -> bool {
    parts.get(id).is_none_or(|p| p.body() == body)
}

/// Gösterilen bölge; `None` bütün beden. Dışındaki yapılar gizlenir ve sorulmaz.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct RegionView(pub Option<Region>);

/// Özgün materyal -> yarı saydam kopyası (sistem başına bir kez üretilir).
#[derive(Resource, Default)]
struct XRayMaterials(HashMap<AssetId<StandardMaterial>, Handle<StandardMaterial>>);

/// Seçim ve moda göre materyal/görünürlük uygulanan adım (quiz bundan önce çalışır).
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ApplyView;

pub struct SelectionPlugin;

impl Plugin for SelectionPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MeshPickingPlugin)
            .init_resource::<Selection>()
            .init_resource::<ViewMode>()
            .init_resource::<XRayMaterials>()
            .init_resource::<SkinXRay>()
            .init_resource::<Hidden>()
            .init_resource::<HairView>()
            .init_resource::<RegionView>()
            .add_systems(
                PreUpdate,
                pick_when_needed
                    .after(InputSystems)
                    .before(PickingSystems::Backend),
            )
            .add_systems(Startup, create_highlight)
            .add_systems(
                Update,
                (
                    remember_base,
                    clear_on_escape,
                    drop_hidden_selection,
                    apply_view.in_set(ApplyView),
                )
                    .chain(),
            )
            .add_observer(on_click);
    }
}

/// Işın denetimi açık katmanların bütün üçgenlerine bakar; fare gezerken ya da model döndürülürken gereksiz.
/// Yalnız tıklama (basıştan bırakışa, sürükleme sayılana kadar) ve yakınlaşma (imlecin altındaki yüzey) için
/// yapılır. Bevy tıklamayı bırakıştan **önceki** karenin sonucuna göre verir: basılıyken açık kalmalı.
fn pick_when_needed(
    buttons: Res<ButtonInput<MouseButton>>,
    scroll: Res<AccumulatedMouseScroll>,
    touches: Res<Touches>,
    drag: Res<DragDistance>,
    mut settings: ResMut<MeshPickingSettings>,
) {
    let pressed =
        buttons.get_just_pressed().next().is_some() || touches.iter_just_pressed().next().is_some();
    let held = buttons.get_pressed().next().is_some() || touches.iter().next().is_some();
    let needed = pressed || scroll.delta.y != 0.0 || (held && drag.0 <= CLICK_SLOP);
    // İşaretli kamera yok: `require_markers` açıkken hiç ışın yollanmaz.
    settings.require_markers = !needed;
}

/// Seçili yapının sistemi ya da kıl düğmesi kapatıldıysa ya da yapı seçilen bölgenin dışındaysa seçimi kaldır. Yoksa "diğerleri gizli" kipinde ekran
/// bomboş kalıyordu.
fn drop_hidden_selection(
    layers: Res<Layers>,
    hair: Res<HairView>,
    region: Res<RegionView>,
    parts: Res<Parts>,
    mut selection: ResMut<Selection>,
) {
    if !layers.is_changed() && !hair.is_changed() && !region.is_changed() {
        return;
    }
    let gone = selection
        .0
        .as_deref()
        .and_then(|id| parts.get(id))
        .is_some_and(|p| {
            p.body() != layers.body()
                || System::from_stem(&p.system).is_some_and(|s| !layers.is_visible(s))
                || hair.hides(parts.hair(&p.fma))
                || parts.outside(region.0, &p.fma)
        });
    if gone {
        selection.0 = None;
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
    mut quiz: ResMut<Quiz>,
) {
    // Olay ebeveynlere yayılır; ilk (tıklanan) varlıkta işleyip yayılmayı durdur.
    click.propagate(false);
    if click.button != PointerButton::Primary || drag.0 > CLICK_SLOP {
        return;
    }
    if let Ok(name) = names.get(click.event_target()) {
        // Quiz sırasında tıklama seçim değil cevaptır.
        if quiz.running() {
            quiz.clicked(&name.0);
        } else {
            selection.0 = Some(name.0.clone());
        }
    }
}

fn clear_on_escape(
    keys: Res<ButtonInput<KeyCode>>,
    quiz: Res<Quiz>,
    mut selection: ResMut<Selection>,
) {
    // Quiz'de işaret sorunun kendisi: Esc silmesin.
    if quiz.running() {
        return;
    }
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

#[allow(clippy::too_many_arguments)]
fn apply_view(
    selection: Res<Selection>,
    mode: Res<ViewMode>,
    skin: Res<SkinXRay>,
    hidden: Res<Hidden>,
    hair: Res<HairView>,
    region: Res<RegionView>,
    parts: Res<Parts>,
    highlight: Res<HighlightMaterial>,
    mut xray: ResMut<XRayMaterials>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    added: Query<(), Added<BaseMaterial>>,
    mut meshes: Query<(
        &GltfMeshName,
        &BaseMaterial,
        &mut MeshMaterial3d<StandardMaterial>,
        &mut Visibility,
    )>,
) {
    // Seçim ya da mod değişince ya da yeni sistem yüklenince.
    if !selection.is_changed()
        && !mode.is_changed()
        && !skin.is_changed()
        && !hidden.is_changed()
        && !hair.is_changed()
        && !region.is_changed()
        && !parts.is_changed()
        && added.is_empty()
    {
        return;
    }
    let selected = selection.0.as_deref();
    for (name, base, mut material, mut visibility) in &mut meshes {
        let is_selected = selected == Some(name.0.as_str());
        let (want, vis) = match (is_selected, selected.is_some(), *mode) {
            (true, _, _) => (highlight.0.clone(), Visibility::Inherited),
            _ if hidden.0.contains(&name.0)
                || hair.hides(parts.hair(&name.0))
                || parts.outside(region.0, &name.0) =>
            {
                (base.0.clone(), Visibility::Hidden)
            }
            (false, true, ViewMode::Isolate) => (base.0.clone(), Visibility::Hidden),
            (false, true, ViewMode::XRay) => (
                xray_of(&base.0, &mut xray, &mut materials),
                Visibility::Inherited,
            ),
            _ => (base.0.clone(), Visibility::Inherited),
        };
        let is_skin = parts
            .get(&name.0)
            .is_some_and(|p| p.system == "integumentary");
        let want = if skin.0 && is_skin && !is_selected && vis != Visibility::Hidden {
            xray_of(&base.0, &mut xray, &mut materials)
        } else {
            want
        };
        if material.0 != want {
            material.0 = want;
        }
        if *visibility != vis {
            *visibility = vis;
        }
    }
}

/// `base`'in yarı saydam kopyası; ilk istekte üretilir.
fn xray_of(
    base: &Handle<StandardMaterial>,
    cache: &mut XRayMaterials,
    materials: &mut Assets<StandardMaterial>,
) -> Handle<StandardMaterial> {
    if let Some(h) = cache.0.get(&base.id()) {
        return h.clone();
    }
    let mut m = materials.get(base).cloned().unwrap_or_default();
    m.base_color = m.base_color.with_alpha(XRAY_ALPHA);
    m.alpha_mode = AlphaMode::Blend;
    let h = materials.add(m);
    cache.0.insert(base.id(), h.clone());
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::PartInfo;
    use crate::hair::Hair;

    /// Erkekte gizlenen kas kadında "1 gizli" diye görünüyordu; orada basılınca erkekteki de açılıyordu.
    #[test]
    fn hidden_structures_belong_to_their_body() {
        let part = |fma: &str, body: &str| PartInfo {
            fma: fma.into(),
            name: Some(fma.into()),
            system: "muscular".into(),
            body: body.into(),
            parent: None,
            files: Vec::new(),
            min: [0.0; 3],
            max: [0.1; 3],
        };
        let parts = Parts::new(vec![
            part("M1", "male"),
            part("M2", "male"),
            part("F", "female"),
        ]);
        let mut hidden = Hidden(["M1", "M2", "F"].map(String::from).into());
        assert_eq!(hidden.count(&parts, Body::Male), 2);
        assert_eq!(hidden.count(&parts, Body::Female), 1);
        hidden.show_all(&parts, Body::Female);
        assert_eq!(hidden.count(&parts, Body::Female), 0);
        assert_eq!(hidden.count(&parts, Body::Male), 2);
    }

    #[test]
    fn turning_hair_off_drops_its_selection() {
        let part = |fma: &str, name: &str| PartInfo {
            fma: fma.into(),
            name: Some(name.into()),
            system: "integumentary".into(),
            body: String::new(),
            parent: None,
            files: Vec::new(),
            min: [0.0; 3],
            max: [0.1; 3],
        };
        let mut layers = Layers::default();
        layers.set(System::Integumentary, true);
        let mut app = App::new();
        app.insert_resource(layers)
            .insert_resource(Parts::new(vec![
                part("H", "hair of head"),
                part("S", "skin"),
            ]))
            .init_resource::<HairView>()
            .init_resource::<RegionView>()
            .init_resource::<Selection>()
            .add_systems(Update, drop_hidden_selection);
        let mut selected_after = |id: &str, on: bool| {
            app.world_mut().resource_mut::<Selection>().0 = Some(id.into());
            app.world_mut()
                .resource_mut::<HairView>()
                .set(Hair::Head, on);
            app.update();
            app.world().resource::<Selection>().0.clone()
        };
        assert_eq!(selected_after("H", true).as_deref(), Some("H"));
        assert_eq!(selected_after("H", false), None);
        assert_eq!(selected_after("S", false).as_deref(), Some("S"));
    }
}
