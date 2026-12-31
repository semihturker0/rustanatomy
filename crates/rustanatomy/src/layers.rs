//! Sistem katmanları: her bedende her sistem (= bir .glb) açılıp kapatılabilir.
//!
//! Tembel yükleme: bir sistem ilk açıldığında yüklenir, kapatılınca gizlenir (bellekte kalır,
//! yeniden açmak anında). Açılışta yalnız erkek iskelet açık (docs/mimari.md, performans).
//! İki bedenin katman durumu ayrı tutulur: bedenler arasında gidip gelince her biri kaldığı gibi açılır.

use anatomy_core::{Body, System};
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
    /// Gösterilen beden.
    body: Body,
    /// İstenen görünürlük, beden başına. Değiştirmek için `set`.
    visible: BTreeMap<(Body, System), bool>,
    /// Yüklenmeye başlamış katmanlar: kök varlık ve sahne.
    spawned: HashMap<(Body, System), (Entity, Handle<WorldAsset>)>,
}

impl Default for Layers {
    fn default() -> Self {
        Layers {
            body: Body::Male,
            visible: BTreeMap::from([
                ((Body::Male, System::Skeletal), true),
                // Kadın bedene ilk geçişte: kemikler ve üreme organları (önceki görünümün devamı).
                ((Body::Female, System::Skeletal), true),
                ((Body::Female, System::Reproductive), true),
            ]),
            spawned: HashMap::new(),
        }
    }
}

impl Layers {
    /// Gösterilen bedende sistem açık mı?
    pub fn is_visible(&self, s: System) -> bool {
        self.visible.get(&(self.body, s)).copied().unwrap_or(false)
    }

    /// Gösterilen bedende sistemi aç/kapat.
    pub fn set(&mut self, s: System, on: bool) {
        self.visible.insert((self.body, s), on);
    }

    pub fn body(&self) -> Body {
        self.body
    }

    /// Bedende açık olan sistemler.
    pub fn open_in(&self, b: Body) -> impl Iterator<Item = System> + '_ {
        System::ALL
            .into_iter()
            .filter(move |s| self.visible.get(&(b, *s)).copied().unwrap_or(false))
    }

    /// Bedenin açık sistemleri tam olarak bunlar olsun (kayıttan geri yükleme).
    pub fn restore(&mut self, b: Body, open: &[System]) {
        for s in System::ALL {
            self.visible.insert((b, s), open.contains(&s));
        }
    }

    /// Gösterilen bedende hiçbir sistem açık değilse iskeleti aç.
    pub fn never_empty(&mut self) {
        if self.open_in(self.body).next().is_none() {
            self.set(System::Skeletal, true);
        }
    }

    /// Beden değiştir: öteki bedenin katmanları gizlenir, bu bedeninkiler kaldığı gibi açılır.
    pub fn set_body(&mut self, b: Body) {
        if b == self.body {
            return;
        }
        self.body = b;
        self.never_empty();
    }

    /// Gösterilen bedende sistemin durumu.
    pub fn state(&self, s: System, assets: &AssetServer) -> LayerState {
        if !self.is_visible(s) {
            return LayerState::Off;
        }
        match self.spawned.get(&(self.body, s)) {
            None => LayerState::Loading,
            Some((_, h)) if assets.is_loaded_with_dependencies(h) => LayerState::Ready,
            Some((_, h)) if assets.load_state(h).is_failed() => LayerState::Failed,
            Some(_) => LayerState::Loading,
        }
    }
}

impl Layers {
    /// Gösterilen bedende yüklenmesi süren sistem var mı?
    pub fn loading(&self, assets: &AssetServer) -> bool {
        System::ALL
            .into_iter()
            .any(|s| self.state(s, assets) == LayerState::Loading)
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
    let body = layers.body;
    // Tüm bedenlerin tüm sistemleri: yalnız gösterilen bedende ve açık olanlar görünür.
    let all: Vec<((Body, System), bool)> = Body::ALL
        .into_iter()
        .flat_map(|b| System::ALL.into_iter().map(move |s| (b, s)))
        .map(|k| {
            (
                k,
                k.0 == body && layers.visible.get(&k).copied().unwrap_or(false),
            )
        })
        .collect();
    for ((b, sys), on) in all {
        match layers.spawned.get(&(b, sys)) {
            None if on => {
                let path = b.model_path(sys);
                let handle: Handle<WorldAsset> =
                    assets.load(GltfAssetLabel::Scene(0).from_asset(path));
                let entity = commands
                    .spawn((
                        WorldAssetRoot(handle.clone()),
                        Name::new(format!("{}/{}", b.code(), sys.file_stem())),
                        Visibility::Inherited,
                    ))
                    .id();
                layers
                    .bypass_change_detection()
                    .spawned
                    .insert((b, sys), (entity, handle));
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
