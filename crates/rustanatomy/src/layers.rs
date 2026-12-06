//! Sistem katmanları: her sistem (= bir .glb) açılıp kapatılabilir.
//!
//! Tembel yükleme: bir sistem ilk açıldığında yüklenir, kapatılınca gizlenir (bellekte kalır,
//! yeniden açmak anında). Açılışta yalnız iskelet açık (docs/mimari.md, performans).

use anatomy_core::System;
use bevy::prelude::*;
use bevy::world_serialization::WorldAsset;
use std::collections::{BTreeMap, HashMap};

/// Bir katmanın durumu (panelde gösterilir).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LayerState {
    Off,
    Loading,
    Ready,
    Failed,
}

#[derive(Resource)]
pub struct Layers {
    /// İstenen görünürlük. Değiştirmek için `set`.
    visible: BTreeMap<System, bool>,
    /// Ayrı beden (HRA kadın) gösteriliyor mu.
    female: bool,
    /// Kadın bedenine geçerken erkek katmanlarının durumu (geri dönünce aynen açılır).
    saved_male: BTreeMap<System, bool>,
    /// Yüklenmeye başlamış sistemler: kök varlık ve sahne.
    spawned: HashMap<System, (Entity, Handle<WorldAsset>)>,
}

impl Default for Layers {
    fn default() -> Self {
        Layers {
            visible: BTreeMap::from([(System::Skeletal, true)]),
            female: false,
            saved_male: BTreeMap::new(),
            spawned: HashMap::new(),
        }
    }
}

impl Layers {
    pub fn is_visible(&self, s: System) -> bool {
        self.visible.get(&s).copied().unwrap_or(false)
    }

    pub fn set(&mut self, s: System, on: bool) {
        self.visible.insert(s, on);
    }

    pub fn is_female(&self) -> bool {
        self.female
    }

    /// Beden değiştir: kadın görünümünde yalnız HRA katmanı açık; erkeğe dönünce önceki katmanlar.
    pub fn set_female(&mut self, on: bool) {
        if on == self.female {
            return;
        }
        self.female = on;
        if on {
            self.saved_male = self
                .visible
                .iter()
                .filter(|(s, _)| !s.is_separate_body())
                .map(|(s, v)| (*s, *v))
                .collect();
            for v in self.visible.values_mut() {
                *v = false;
            }
            self.visible.insert(System::FemaleReproductive, true);
        } else {
            self.visible = std::mem::take(&mut self.saved_male);
            self.visible.insert(System::FemaleReproductive, false);
            if !self.visible.values().any(|v| *v) {
                self.visible.insert(System::Skeletal, true);
            }
        }
    }

    pub fn state(&self, s: System, assets: &AssetServer) -> LayerState {
        if !self.is_visible(s) {
            return LayerState::Off;
        }
        match self.spawned.get(&s) {
            None => LayerState::Loading,
            Some((_, h)) if assets.is_loaded_with_dependencies(h) => LayerState::Ready,
            Some((_, h)) if assets.load_state(h).is_failed() => LayerState::Failed,
            Some(_) => LayerState::Loading,
        }
    }
}

pub struct LayersPlugin;

impl Plugin for LayersPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Layers>()
            .add_systems(Update, sync_layers);
    }
}

fn sync_layers(
    mut commands: Commands,
    mut layers: ResMut<Layers>,
    assets: Res<AssetServer>,
    mut roots: Query<&mut Visibility>,
) {
    if !layers.is_changed() {
        return;
    }
    let wanted: Vec<(System, bool)> = layers.visible.iter().map(|(s, v)| (*s, *v)).collect();
    for (sys, on) in wanted {
        match layers.spawned.get(&sys) {
            None if on => {
                let path = format!("models/{}.glb", sys.file_stem());
                let handle: Handle<WorldAsset> =
                    assets.load(GltfAssetLabel::Scene(0).from_asset(path));
                let entity = commands
                    .spawn((
                        WorldAssetRoot(handle.clone()),
                        Name::new(sys.file_stem()),
                        Visibility::Inherited,
                    ))
                    .id();
                layers
                    .bypass_change_detection()
                    .spawned
                    .insert(sys, (entity, handle));
            }
            None => {}
            Some((entity, _)) => {
                if let Ok(mut v) = roots.get_mut(*entity) {
                    let want = if on {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    };
                    if *v != want {
                        *v = want;
                    }
                }
            }
        }
    }
}
