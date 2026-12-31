//! anatomy-prep çıktısındaki parts.json ve terms.json'u yükler (biçim: anatomy-prep/src/main.rs).
//!
//! Bevy varlık sistemiyle yüklenir: masaüstünde dosyadan, web'de HTTP'den aynı kodla.

use crate::hair::Hair;
use crate::text::{self, Text};
use anatomy_core::region::{self, Region};
use anatomy_core::search::SearchIndex;
use anatomy_core::{Body, FmaId, Lang, System, Term, TermTable};
use bevy::asset::{io::Reader, AssetLoader, LoadContext};
use bevy::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;

/// parts.json'daki bir kavram.
#[derive(Debug, Clone, Deserialize)]
pub struct PartInfo {
    pub fma: String,
    /// İngilizce ad; yalnız kılları ve bölgeyi bulmak için. Gösterilen adlar terms.json'dan gelir.
    #[serde(default)]
    pub name: Option<String>,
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

/// Yüklenmiş parçalar: FMA id -> bilgi. Panelin her karede sorduğu sayımlar yüklenirken bir kez yapılır.
#[derive(Resource, Default)]
pub struct Parts {
    by_id: HashMap<String, PartInfo>,
    counts: HashMap<(Body, System), usize>,
    bounds: HashMap<Body, (Vec3, Vec3)>,
    hairs: HashMap<String, Hair>,
    regions: HashMap<String, Region>,
}

impl Parts {
    pub(crate) fn new(list: Vec<PartInfo>) -> Self {
        let mut parts = Parts::default();
        for body in Body::ALL {
            let (ids, shapes): (Vec<&str>, Vec<region::Shape>) = list
                .iter()
                .filter(|p| p.body() == body)
                .filter_map(|p| {
                    let shape = region::Shape {
                        name: p.name.as_deref().unwrap_or_default(),
                        system: System::from_stem(&p.system)?,
                        min: p.min,
                        max: p.max,
                    };
                    Some((p.fma.as_str(), shape))
                })
                .unzip();
            for (id, r) in ids.into_iter().zip(region::assign(&shapes)) {
                if let Some(r) = r {
                    parts.regions.insert(id.to_owned(), r);
                }
            }
        }
        for p in list {
            if let Some(s) = System::from_stem(&p.system) {
                *parts.counts.entry((p.body(), s)).or_default() += 1;
            }
            let (min, max) = (Vec3::from(p.min), Vec3::from(p.max));
            let b = parts.bounds.entry(p.body()).or_insert((min, max));
            *b = (b.0.min(min), b.1.max(max));
            if let Some(h) = Hair::of(&p.system, p.name.as_deref().unwrap_or_default()) {
                parts.hairs.insert(p.fma.clone(), h);
            }
            parts.by_id.insert(p.fma.clone(), p);
        }
        parts
    }

    pub fn get(&self, id: &str) -> Option<&PartInfo> {
        self.by_id.get(id)
    }

    pub fn values(&self) -> impl Iterator<Item = &PartInfo> {
        self.by_id.values()
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    pub fn count(&self, body: Body, system: System) -> usize {
        self.counts.get(&(body, system)).copied().unwrap_or(0)
    }

    /// Parça kılsa türü.
    pub fn hair(&self, id: &str) -> Option<Hair> {
        self.hairs.get(id).copied()
    }

    /// Bedende bu türden kıl var mı?
    pub fn has_hair(&self, body: Body, hair: Hair) -> bool {
        self.hairs
            .iter()
            .any(|(id, h)| *h == hair && self.get(id).is_some_and(|p| p.body() == body))
    }

    /// Yapının bölgesi; bütün bedeni kaplayanda (deri) yok.
    pub fn region(&self, id: &str) -> Option<Region> {
        self.regions.get(id).copied()
    }

    /// Seçili bölge bu yapıyı gizliyor mu?
    pub fn outside(&self, view: Option<Region>, id: &str) -> bool {
        view.is_some_and(|r| self.region(id) != Some(r))
    }

    /// Bölgenin kemiklerinin sınır kutusu (kamera için); bölge yoksa bütün beden.
    pub fn bounds_of(&self, body: Body, view: Option<Region>) -> Option<(Vec3, Vec3)> {
        if view.is_none() {
            return self.bounds(body);
        }
        self.values()
            .filter(|p| p.body() == body && p.system == System::Skeletal.file_stem())
            .filter(|p| !self.outside(view, &p.fma))
            .map(|p| (Vec3::from(p.min), Vec3::from(p.max)))
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    }

    /// Bedenin sınır kutusu.
    pub fn bounds(&self, body: Body) -> Option<(Vec3, Vec3)> {
        self.bounds.get(&body).copied()
    }
}

/// Yüklenemeyen veri dosyaları; panelde uyarı olarak görünür.
#[derive(Resource, Default)]
pub struct LoadProblems(pub Vec<Text>);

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

/// Yüklenmesi süren veri dosyaları; ikisi de bitince (ya da başarısız olunca) kaldırılır.
#[derive(Resource)]
pub struct Pending {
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
            .init_resource::<LoadProblems>()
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

#[allow(clippy::too_many_arguments)]
fn finish_loading(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut problems: ResMut<LoadProblems>,
    mut pending: ResMut<Pending>,
    mut parts_files: ResMut<Assets<PartsFile>>,
    mut terms_files: ResMut<Assets<TermsFile>>,
    mut parts: ResMut<Parts>,
    mut terms: ResMut<Terms>,
    mut search: ResMut<Search>,
) {
    if let Some(file) = pending.parts.as_ref().and_then(|h| parts_files.remove(h)) {
        *parts = Parts::new(file.0);
        pending.parts = None;
        info!("parts.json: {} kavram", parts.by_id.len());
    } else if pending
        .parts
        .as_ref()
        .is_some_and(|h| assets.load_state(h).is_failed())
    {
        pending.parts = None;
        problems.0.push(text::PARTS_FAILED);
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
    } else if pending
        .terms
        .as_ref()
        .is_some_and(|h| assets.load_state(h).is_failed())
    {
        pending.terms = None;
        problems.0.push(text::TERMS_FAILED);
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Gerçek varlıklarda bölgeleri yazdırır (gözle denetim için):
    /// `cargo test -p rustanatomy -- --ignored --nocapture bolgeler`.
    #[test]
    #[ignore]
    fn gercek_veride_bolgeler() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/parts.json");
        let list: Vec<PartInfo> = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let parts = Parts::new(list.clone());
        for p in &list {
            let r = parts.region(&p.fma).map_or("-", Region::code);
            let name = p.name.as_deref().unwrap_or_default();
            println!("{}\t{r}\t{}\t{name}", p.body().code(), p.system);
        }
    }
}
