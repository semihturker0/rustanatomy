//! anatomy-prep çıktısındaki parts.json ve terms.json'u yükler (biçim: anatomy-prep/src/main.rs).
//!
//! Bevy varlık sistemiyle yüklenir: masaüstünde dosyadan, web'de HTTP'den aynı kodla.

use anatomy_core::search::SearchIndex;
use anatomy_core::{Body, FmaId, Lang, Term, TermTable};
use bevy::asset::{io::Reader, AssetLoader, LoadContext};
use bevy::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;

/// parts.json'daki bir kavram.
#[derive(Debug, Clone, Deserialize)]
pub struct PartInfo {
    pub fma: String,
    pub system: String,
    /// "male" ya da "female"; erkekte yazılmaz.
    #[serde(default)]
    pub body: String,
    pub parent: Option<String>,
    /// OBJ dosya kimlikleri (glb'de bu kavramın primitive'leri).
    pub files: Vec<String>,
    /// Sınır kutusu, glTF koordinatlarında (metre).
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl PartInfo {
    pub fn body(&self) -> Body {
        Body::from_code(&self.body).unwrap_or_default()
    }
}

#[derive(Deserialize)]
struct TermJson {
    name: String,
    #[serde(default)]
    synonyms: Vec<String>,
}

#[derive(Asset, TypePath)]
struct PartsFile(Vec<PartInfo>);

/// FMA id -> dil kodu -> terim.
#[derive(Asset, TypePath)]
struct TermsFile(HashMap<String, HashMap<String, TermJson>>);

/// Yüklenmiş parçalar: FMA id -> bilgi.
#[derive(Resource, Default)]
pub struct Parts(pub HashMap<String, PartInfo>);

/// Yüklenmiş terimler (eksik çeviri İngilizceye düşer).
#[derive(Resource, Default)]
pub struct Terms(pub TermTable);

/// Terimler yüklenince kurulan arama dizini (tüm diller + eş anlamlılar).
#[derive(Resource, Default)]
pub struct Search(pub SearchIndex);

impl Terms {
    /// Ad ve "çeviri eksik mi" bayrağı. Hiç ad yoksa FMA id'nin kendisi.
    pub fn name<'a>(&'a self, fma: &'a str, lang: Lang) -> (&'a str, bool) {
        self.0
            .name(&FmaId(fma.to_owned()), lang)
            .unwrap_or((fma, lang != Lang::En))
    }
}

#[derive(Resource)]
struct Pending {
    parts: Option<Handle<PartsFile>>,
    terms: Option<Handle<TermsFile>>,
}

pub struct DataPlugin;

impl Plugin for DataPlugin {
    fn build(&self, app: &mut App) {
        app.init_asset::<PartsFile>()
            .init_asset::<TermsFile>()
            .register_asset_loader(JsonLoader::<PartsFile>::new(|b| {
                Ok(PartsFile(serde_json::from_slice(b)?))
            }))
            .register_asset_loader(JsonLoader::<TermsFile>::new(|b| {
                Ok(TermsFile(serde_json::from_slice(b)?))
            }))
            .init_resource::<Parts>()
            .init_resource::<Terms>()
            .init_resource::<Search>()
            .add_systems(Startup, start_loading)
            .add_systems(Update, finish_loading.run_if(resource_exists::<Pending>));
    }
}

fn start_loading(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(Pending {
        parts: Some(assets.load("parts.json")),
        terms: Some(assets.load("terms.json")),
    });
}

fn finish_loading(
    mut commands: Commands,
    mut pending: ResMut<Pending>,
    mut parts_files: ResMut<Assets<PartsFile>>,
    mut terms_files: ResMut<Assets<TermsFile>>,
    mut parts: ResMut<Parts>,
    mut terms: ResMut<Terms>,
    mut search: ResMut<Search>,
) {
    if let Some(file) = pending.parts.as_ref().and_then(|h| parts_files.remove(h)) {
        parts.0 = file.0.into_iter().map(|p| (p.fma.clone(), p)).collect();
        pending.parts = None;
        info!("parts.json: {} kavram", parts.0.len());
    }
    if let Some(file) = pending.terms.as_ref().and_then(|h| terms_files.remove(h)) {
        let mut table = TermTable::default();
        for (fma, langs) in file.0 {
            for (code, t) in langs {
                let Some(lang) = Lang::ALL.into_iter().find(|l| l.code() == code) else {
                    continue;
                };
                table.insert(
                    FmaId(fma.clone()),
                    lang,
                    Term {
                        name: t.name,
                        synonyms: t.synonyms,
                    },
                );
            }
        }
        search.0 = SearchIndex::build(&table);
        terms.0 = table;
        pending.terms = None;
        info!("terms.json: arama dizini {} kavram", search.0.len());
    }
    if pending.parts.is_none() && pending.terms.is_none() {
        commands.remove_resource::<Pending>();
    }
}

/// `.json` dosyasını verilen fonksiyonla bir varlığa çeviren yükleyici.
/// Aynı uzantı için iki yükleyici var; Bevy istenen varlık türüne göre doğru olanı seçer.
#[derive(TypePath)]
struct JsonLoader<A: Asset> {
    parse: fn(&[u8]) -> Result<A, serde_json::Error>,
}

impl<A: Asset> JsonLoader<A> {
    fn new(parse: fn(&[u8]) -> Result<A, serde_json::Error>) -> Self {
        Self { parse }
    }
}

impl<A: Asset> AssetLoader for JsonLoader<A> {
    type Asset = A;
    type Settings = ();
    type Error = std::io::Error;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &(),
        _ctx: &mut LoadContext<'_>,
    ) -> Result<A, Self::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        (self.parse)(&bytes).map_err(std::io::Error::other)
    }

    fn extensions(&self) -> &[&str] {
        &["json"]
    }
}
