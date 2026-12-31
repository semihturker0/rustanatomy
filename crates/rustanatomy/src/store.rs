//! Kapanınca silinmeyenler: quiz ilerlemesi, dil, beden, açık katmanlar ve görünüm seçenekleri.
//!
//! Tek JSON metni. Masaüstünde kullanıcının veri klasöründeki `rustanatomy/save.json`, web önizlemesinde tarayıcının
//! yerel deposu. Hesap ve ağ yok. Android'de henüz saklanmaz (klasör paketleme turunda bağlanacak).

use crate::camera::OrbitCamera;
use crate::data::LoadProblems;
use crate::hair::{Hair, HairView};
use crate::layers::Layers;
use crate::panel::{Tab, UiLang};
use crate::picking::{RegionView, SkinXRay};
use crate::quiz::Quiz;
use crate::text;
use anatomy_core::progress::{Progress, Record};
use anatomy_core::region::Region;
use anatomy_core::{Body, Lang, System};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Dosya biçimi. Alan eklemek sürümü değiştirmez (eksik alan varsayılanını alır); anlamı değişirse artırılır.
const VERSION: u32 = 1;

#[derive(Resource, Default)]
pub struct Study(pub Progress);

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
struct Save {
    version: u32,
    /// Katmanlar yüklenirken `true`. Açılışta `true` bulunursa önceki açılış yarıda kalmış demektir: katmanlar geri
    /// yüklenmez, yoksa belleği aşan bir seçim uygulamayı her açılışta çökertirdi.
    opening: bool,
    lang: String,
    tab: String,
    body: String,
    /// Gösterilen bölge; boş: bütün beden.
    region: String,
    /// Beden -> açık sistemler (dosya adlarıyla).
    layers: BTreeMap<String, Vec<String>>,
    transparent_skin: bool,
    free_movement: bool,
    hair: bool,
    pubic_hair: bool,
    /// Yapı -> [doğru, yanlış, üst üste doğru].
    progress: BTreeMap<String, [u32; 3]>,
}

impl Default for Save {
    fn default() -> Self {
        let hair = HairView::default();
        Save {
            version: VERSION,
            opening: false,
            lang: Lang::En.code().into(),
            tab: Tab::default().code().into(),
            body: Body::default().code().into(),
            region: String::new(),
            layers: BTreeMap::new(),
            transparent_skin: false,
            free_movement: true,
            hair: hair.is_on(Hair::Head),
            pubic_hair: hair.is_on(Hair::Pubic),
            progress: BTreeMap::new(),
        }
    }
}

impl Save {
    fn progress(&self) -> Progress {
        let record = |[right, wrong, streak]: [u32; 3]| Record {
            right,
            wrong,
            streak,
        };
        Progress(
            self.progress
                .iter()
                .map(|(id, r)| (id.clone(), record(*r)))
                .collect(),
        )
    }

    fn set_progress(&mut self, p: &Progress) {
        self.progress =
            p.0.iter()
                .map(|(id, r)| (id.clone(), [r.right, r.wrong, r.streak]))
                .collect();
    }

    fn set_layers(&mut self, layers: &Layers) {
        self.body = layers.body().code().into();
        self.layers = Body::ALL
            .into_iter()
            .map(|b| {
                let open = layers.open_in(b).map(|s| s.file_stem().to_owned());
                (b.code().to_owned(), open.collect())
            })
            .collect();
    }

    fn restore_layers(&self, layers: &mut Layers) {
        if self.opening {
            return;
        }
        for (body, open) in &self.layers {
            if let Some(b) = Body::from_code(body) {
                let open: Vec<System> = open.iter().filter_map(|s| System::from_stem(s)).collect();
                layers.restore(b, &open);
            }
        }
        layers.set_body(Body::from_code(&self.body).unwrap_or_default());
        layers.never_empty();
    }
}

/// Okunan metin ne çıktı?
enum Read {
    /// Daha önce kaydedilmemiş.
    Nothing,
    Good(Box<Save>),
    /// Okunamıyor: kenara alınır, yenisi yazılır.
    Broken,
    /// Uygulamanın daha yeni bir sürümü yazmış: dokunulmaz.
    Newer,
}

fn read(text: Option<&str>) -> Read {
    let Some(text) = text else {
        return Read::Nothing;
    };
    match serde_json::from_str::<Save>(text) {
        Ok(s) if s.version > VERSION => Read::Newer,
        Ok(s) => Read::Good(Box::new(s)),
        Err(_) => Read::Broken,
    }
}

/// Son yazılan hâl; değişiklik yoksa yeniden yazılmaz.
#[derive(Resource)]
struct Store {
    saved: Save,
    /// Bu oturumda yazılabilir mi.
    enabled: bool,
}

pub struct StorePlugin;

impl Plugin for StorePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, restore)
            .add_systems(PostStartup, restore_camera)
            .add_systems(Last, save_changes);
    }
}

/// Hem geri yüklemenin hem kaydın gördüğü durum.
#[derive(SystemParam)]
struct State<'w> {
    lang: ResMut<'w, UiLang>,
    tab: ResMut<'w, Tab>,
    layers: ResMut<'w, Layers>,
    skin: ResMut<'w, SkinXRay>,
    hair: ResMut<'w, HairView>,
    region: ResMut<'w, RegionView>,
    study: ResMut<'w, Study>,
}

fn restore(mut commands: Commands, mut state: State, mut problems: ResMut<LoadProblems>) {
    let mut enabled = true;
    let save = match backend::load().map(|t| read(t.as_deref())) {
        Ok(Read::Good(s)) => *s,
        Ok(Read::Nothing) => Save::default(),
        Ok(Read::Broken) => {
            backend::set_aside();
            problems.0.push(text::SAVE_BROKEN);
            Save::default()
        }
        Ok(Read::Newer) => {
            enabled = false;
            problems.0.push(text::SAVE_NEWER);
            Save::default()
        }
        Err(e) => {
            // Okunamayan ama var olan kaydın üstüne yazılmaz.
            warn!("kayıt okunamadı: {e}");
            enabled = false;
            problems.0.push(text::SAVE_FAILED);
            Save::default()
        }
    };
    if let Some(l) = Lang::ALL.into_iter().find(|l| l.code() == save.lang) {
        state.lang.0 = l;
    }
    *state.tab = Tab::from_code(&save.tab).unwrap_or_default();
    save.restore_layers(&mut state.layers);
    state.region.0 = Region::from_code(&save.region);
    state.skin.0 = save.transparent_skin;
    state.hair.set(Hair::Head, save.hair);
    state.hair.set(Hair::Pubic, save.pubic_hair);
    state.study.0 = save.progress();
    commands.insert_resource(Store {
        saved: save,
        enabled,
    });
}

/// Kamera `Startup`ta doğar, ondan sonra.
fn restore_camera(store: Res<Store>, mut cams: Query<&mut OrbitCamera>) {
    for mut cam in &mut cams {
        cam.free = store.saved.free_movement;
    }
}

/// Değişen durumu hemen yazar: uygulama her an kapatılabilir (telefonda haber de verilmez).
fn save_changes(
    state: State,
    quiz: Res<Quiz>,
    cams: Query<&OrbitCamera>,
    assets: Res<AssetServer>,
    mut store: ResMut<Store>,
    mut problems: ResMut<LoadProblems>,
) {
    if !store.enabled {
        return;
    }
    let mut now = store.saved.clone();
    now.version = VERSION;
    now.opening = state.layers.loading(&assets);
    now.lang = state.lang.0.code().into();
    now.tab = state.tab.code().into();
    // Quiz turu katmanları geçici olarak değiştirir; turdan önceki hâl kayıtlı kalır.
    if !quiz.running() {
        now.set_layers(&state.layers);
    }
    now.region = state.region.0.map_or("", Region::code).into();
    now.transparent_skin = state.skin.0;
    if let Ok(cam) = cams.single() {
        now.free_movement = cam.free;
    }
    now.hair = state.hair.is_on(Hair::Head);
    now.pubic_hair = state.hair.is_on(Hair::Pubic);
    if state.study.is_changed() {
        now.set_progress(&state.study.0);
    }
    if now == store.saved {
        return;
    }
    let result = serde_json::to_string(&now)
        .map_err(|e| e.to_string())
        .and_then(|t| backend::write(&t));
    if let Err(e) = result {
        warn!("kayıt yazılamadı: {e}");
        store.enabled = false; // her karede yeniden denenmesin; panelde yazar
        problems.0.push(text::SAVE_FAILED);
    }
    store.saved = now;
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod backend {
    use std::ffi::OsString;
    use std::fs;
    use std::io::ErrorKind;
    use std::path::{Path, PathBuf};

    const FILE: &str = "save.json";

    /// İşletim sisteminin uygulama verisi için ayırdığı klasör.
    fn dir(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
        let var = |k| var(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        let base = if cfg!(windows) {
            var("APPDATA")
        } else if cfg!(target_os = "macos") {
            var("HOME").map(|h| h.join("Library/Application Support"))
        } else {
            var("XDG_DATA_HOME").or_else(|| var("HOME").map(|h| h.join(".local/share")))
        };
        base.map(|b| b.join("rustanatomy"))
    }

    fn here() -> Result<PathBuf, String> {
        dir(|k| std::env::var_os(k)).ok_or_else(|| "kullanıcı klasörü bilinmiyor".into())
    }

    pub fn load() -> Result<Option<String>, String> {
        load_from(&here()?)
    }

    pub fn write(text: &str) -> Result<(), String> {
        write_to(&here()?, text)
    }

    pub fn set_aside() {
        if let Ok(d) = here() {
            let _ = fs::rename(d.join(FILE), d.join("save-broken.json"));
        }
    }

    pub(super) fn load_from(dir: &Path) -> Result<Option<String>, String> {
        match fs::read(dir.join(FILE)) {
            // Bozuk harf de "okunamayan kayıt"tır, ayrıştırıcı yakalar.
            Ok(b) => Ok(Some(String::from_utf8_lossy(&b).into_owned())),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Önce yan dosyaya: yazarken kapanırsa eski kayıt sağlam kalır.
    pub(super) fn write_to(dir: &Path, text: &str) -> Result<(), String> {
        let tmp = dir.join("save.json.tmp");
        fs::create_dir_all(dir)
            .and_then(|()| fs::write(&tmp, text))
            .and_then(|()| fs::rename(&tmp, dir.join(FILE)))
            .map_err(|e| e.to_string())
    }
}

#[cfg(target_arch = "wasm32")]
mod backend {
    const KEY: &str = "rustanatomy-save";

    fn storage() -> Result<web_sys::Storage, String> {
        web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .ok_or_else(|| "tarayıcı yerel depoya izin vermiyor".into())
    }

    pub fn load() -> Result<Option<String>, String> {
        storage()?.get_item(KEY).map_err(|e| format!("{e:?}"))
    }

    pub fn write(text: &str) -> Result<(), String> {
        storage()?.set_item(KEY, text).map_err(|e| format!("{e:?}"))
    }

    pub fn set_aside() {
        if let (Ok(s), Ok(Some(t))) = (storage(), load()) {
            let _ = s.set_item("rustanatomy-save-broken", &t);
        }
    }
}

#[cfg(target_os = "android")]
mod backend {
    pub fn load() -> Result<Option<String>, String> {
        Ok(None)
    }

    pub fn write(_: &str) -> Result<(), String> {
        Ok(())
    }

    pub fn set_aside() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn good(text: &str) -> Save {
        match read(Some(text)) {
            Read::Good(s) => *s,
            _ => panic!("okunamadı: {text}"),
        }
    }

    #[test]
    fn everything_survives_a_restart() {
        let mut layers = Layers::default();
        layers.set(System::Muscular, true);
        layers.set(System::Skeletal, false);
        layers.set_body(Body::Female);
        layers.set(System::Digestive, true);
        let mut progress = Progress::default();
        progress.answered("FMA1", true);
        progress.answered("MALE:FMA2", false);
        let mut save = Save::default();
        save.set_layers(&layers);
        save.set_progress(&progress);

        let back = good(&serde_json::to_string(&save).unwrap());
        assert_eq!(back, save);
        assert_eq!(back.progress(), progress);
        let mut restored = Layers::default();
        back.restore_layers(&mut restored);
        assert_eq!(restored.body(), Body::Female);
        for b in Body::ALL {
            assert_eq!(
                restored.open_in(b).collect::<Vec<_>>(),
                layers.open_in(b).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn interrupted_start_keeps_progress_but_not_layers() {
        let s = good(r#"{"opening":true,"layers":{"male":["nervous"]},"progress":{"A":[1,0,1]}}"#);
        let mut layers = Layers::default();
        s.restore_layers(&mut layers);
        assert!(layers.is_visible(System::Skeletal) && !layers.is_visible(System::Nervous));
        assert!(s.progress().0.contains_key("A"));
    }

    #[test]
    fn old_new_and_broken_files_are_told_apart() {
        assert_eq!(good("{}"), Save::default()); // eksik alanlar
        good(r#"{"version":1,"ileride":5}"#); // bilinmeyen alan
        assert!(matches!(read(None), Read::Nothing));
        assert!(matches!(read(Some("")), Read::Broken));
        assert!(matches!(read(Some("{\"lang\":")), Read::Broken));
        assert!(matches!(read(Some("{\"version\":99}")), Read::Newer));
    }

    #[test]
    fn restored_body_is_never_empty() {
        let s = good(r#"{"layers":{"male":["bilinmeyen"]}}"#);
        let mut layers = Layers::default();
        s.restore_layers(&mut layers);
        assert!(layers.is_visible(System::Skeletal));
    }

    #[test]
    fn file_is_replaced_whole() {
        let dir = std::env::temp_dir().join(format!("rustanatomy-kayıt-{}", std::process::id()));
        assert_eq!(backend::load_from(&dir), Ok(None));
        backend::write_to(&dir, "uzun ilk kayıt").unwrap();
        backend::write_to(&dir, "ikinci").unwrap();
        assert_eq!(backend::load_from(&dir), Ok(Some("ikinci".into())));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1); // geçici dosya kalmadı
        std::fs::remove_dir_all(dir).unwrap();
    }
}
