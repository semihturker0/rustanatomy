//! Sol üstteki panel: dil, bakış, beden, arama, sistemler, quiz, seçili yapı ve kaynak atfı.

use crate::camera::OrbitCamera;
use crate::data::{LoadProblems, Parts, Search, Terms};
use crate::font;
use crate::hair::{Hair, HairView};
use crate::layers::{LayerState, Layers};
use crate::picking::{Hidden, RegionView, Selection, SkinXRay, ViewMode};
use crate::quiz::{self, Quiz};
use crate::store::Study;
use crate::text;
use anatomy_core::region::Region;
use anatomy_core::{Body, Lang, System};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy_egui::egui::collapsing_header::CollapsingState;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use std::f32::consts::{FRAC_PI_2, PI};

/// Arama sonuç listesinin uzunluğu.
const SEARCH_LIMIT: usize = 8;
/// Basıp bırakma en çok bu kadar sürebilir (saniye). egui'nin 0,8'i yavaş karede (açılış, eski tablet) tıklamayı
/// yutuyordu: süre parmağın değil karelerin arasından ölçülür.
const MAX_CLICK_TIME: f64 = 2.5;
const WARNING: egui::Color32 = egui::Color32::from_rgb(230, 180, 80);

/// Bundan dar ekranda (nokta) panel kendiliğinden kapanır.
const NARROW: f32 = 600.0;
/// Pencerenin başlığı ve kimliği.
const PANEL: &str = "rustanatomy";
const PANEL_WIDTH: f32 = 290.0;

#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    #[default]
    Explore,
    /// İlerleme ve zorlanılan yapılar.
    Study,
    Quiz,
}

impl Tab {
    pub const ALL: [Tab; 3] = [Tab::Explore, Tab::Study, Tab::Quiz];

    pub fn code(self) -> &'static str {
        match self {
            Tab::Explore => "explore",
            Tab::Study => "study",
            Tab::Quiz => "quiz",
        }
    }

    pub fn from_code(s: &str) -> Option<Tab> {
        Tab::ALL.into_iter().find(|t| t.code() == s)
    }
}

/// Seçili arayüz/terim dili.
#[derive(Resource)]
pub struct UiLang(pub Lang);

/// Arama kutusu. Sonuçlar yalnız metin ya da dizin değişince yeniden hesaplanır.
#[derive(Default)]
struct SearchBox {
    text: String,
    searched: String,
    hits: Vec<String>,
}

/// Yüklenen verinin panelde okunan kısmı.
#[derive(SystemParam)]
struct Atlas<'w> {
    assets: Res<'w, AssetServer>,
    parts: Res<'w, Parts>,
    terms: Res<'w, Terms>,
    search: Res<'w, Search>,
    problems: Res<'w, LoadProblems>,
    ja_font: Res<'w, font::JaFont>,
}

/// Panelin değiştirdiği görünüm. Bevy değişikliği her yazmada işaretler: yalnız değer değişince yazılır,
/// yoksa sahne her karede yeniden işlenir ve uygulama uyuyamaz.
#[derive(SystemParam)]
struct Scene<'w> {
    lang: ResMut<'w, UiLang>,
    selection: ResMut<'w, Selection>,
    mode: ResMut<'w, ViewMode>,
    skin: ResMut<'w, SkinXRay>,
    hidden: ResMut<'w, Hidden>,
    hair: ResMut<'w, HairView>,
    region: ResMut<'w, RegionView>,
    layers: ResMut<'w, Layers>,
}

/// Panelde istenen, pencere kapandıktan sonra uygulanan işler.
#[derive(Default)]
struct Actions {
    body: Option<Body>,
    /// İçteki `None`: bütün beden.
    region: Option<Option<Region>>,
    /// Seç + sistemini aç + odakla (arama sonucu, "Odakla" ve quiz özeti).
    go_to: Option<String>,
    look_from: Option<f32>,
    free: Option<bool>,
    reset_view: bool,
}

pub struct PanelPlugin;

impl Plugin for PanelPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(UiLang(Lang::En))
            .init_resource::<Tab>()
            .add_systems(EguiPrimaryContextPass, side_panel);
    }
}

/// Dil düğmesinin yazısı. "日本語" egui'nin varsayılan fontunda yok: Japonca font (`font.rs`) yüklenene kadar
/// Latin harfle.
fn lang_label(l: Lang, ja_font: bool) -> &'static str {
    match l {
        Lang::En => "English",
        Lang::Ja if ja_font => "日本語",
        Lang::Ja => "Japanese",
        Lang::Tr => "Türkçe",
    }
}

#[allow(clippy::too_many_arguments)]
fn side_panel(
    mut contexts: EguiContexts,
    atlas: Atlas,
    mut scene: Scene,
    mut tab: ResMut<Tab>,
    mut quiz: ResMut<Quiz>,
    mut study: ResMut<Study>,
    mut search_box: Local<SearchBox>,
    mut styled: Local<bool>,
    mut was_narrow: Local<bool>,
    mut cams: Query<&mut OrbitCamera>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    if !*styled {
        set_style(ctx);
        *styled = true;
    }
    let mut act = Actions::default();
    let free = cams.single().is_ok_and(|c| c.free);
    // Modelde bir yapıya tıklandı (ya da özetten seçildi): bilgisi Keşfet'te.
    if scene.selection.is_changed() && scene.selection.0.is_some() && !quiz.running() {
        go_to_tab(&mut tab, Tab::Explore);
    }

    let screen = ctx.content_rect();
    // Dar ekranda (telefon) panel kapanır: önce model görünsün. Ekran boyutu ilk karede bilinmeyebilir, telefon
    // dönünce de değişir: yalnız geçiş anında uygulanır, sonrası kullanıcının.
    let window_id = egui::Id::new(PANEL);
    let narrow = screen.width() < NARROW;
    if narrow != *was_narrow {
        *was_narrow = narrow;
        let id = window_id.with("collapsing"); // egui penceresinin kendi anahtarı
        let mut state = CollapsingState::load_with_default_open(ctx, id, !narrow);
        state.set_open(!narrow);
        state.store(ctx);
    }
    // Köşeye sabit, katlanabilir pencere.
    egui::Window::new(PANEL)
        .id(window_id)
        .anchor(egui::Align2::LEFT_TOP, [8.0, 8.0])
        .resizable(false)
        // İçerik kısaysa pencere yine küçülür; verilmezse egui ~400 noktada kesiyor.
        .default_height(screen.height())
        .default_width(PANEL_WIDTH.min(screen.width() - 32.0))
        .show(ctx, |ui| {
            let mut lang = scene.lang.0;
            ui.horizontal(|ui| {
                for l in Lang::ALL {
                    ui.selectable_value(&mut lang, l, lang_label(l, atlas.ja_font.0));
                }
            });
            if lang != scene.lang.0 {
                scene.lang.0 = lang;
            }
            for problem in &atlas.problems.0 {
                ui.colored_label(WARNING, problem.get(lang));
            }
            // Quiz sürerken panelin geri kalanı gizli: arama ve seçim bilgisi cevabı söyler.
            if !quiz.running() {
                tabs_ui(ui, &mut tab, lang);
            }
            ui.separator();
            // Sekmeler yerinde durur, yalnız altı kayar. Pay: başlık, dil, sekmeler ve kenarlar.
            let height = (screen.height() - 170.0).max(80.0);
            egui::ScrollArea::vertical()
                .id_salt(tab.code())
                .max_height(height)
                .show(ui, |ui| {
                    if quiz.running() {
                        quiz::round_ui(ui, &mut quiz, &atlas.terms, lang);
                    } else {
                        match *tab {
                            Tab::Explore => {
                                if scene.selection.0.is_some() {
                                    selection_ui(ui, &atlas, &mut scene, lang, &mut act);
                                    ui.separator();
                                }
                                search_ui(ui, &atlas, &scene, &mut search_box, lang, &mut act);
                                ui.separator();
                                scope_ui(ui, &scene, lang, &mut act);
                                skin_ui(ui, &atlas, &mut scene, lang);
                                systems_ui(ui, &atlas, &mut scene, lang);
                            }
                            Tab::Study | Tab::Quiz => {
                                let id = quiz::outcome_ui(ui, &mut quiz, &atlas.terms, lang)
                                    .or_else(|| {
                                        scope_ui(ui, &scene, lang, &mut act);
                                        ui.separator();
                                        practice_tabs_ui(
                                            ui, *tab, &atlas, &mut scene, &mut quiz, &mut study,
                                            lang,
                                        )
                                    });
                                if id.is_some() {
                                    act.go_to = id;
                                }
                            }
                        }
                    }
                    ui.separator();
                    view_ui(ui, free, lang, &mut act);
                    footer(ui, scene.layers.body(), free, lang);
                });
        });

    if let Ok(mut cam) = cams.single_mut() {
        apply(act, &atlas, &mut scene, &mut cam);
    }
    Ok(())
}

/// Parmakla basılabilecek büyüklükte düğmeler; yavaş karede tıklama kaybolmasın.
fn set_style(ctx: &egui::Context) {
    ctx.options_mut(|o| o.input_options.max_click_duration = MAX_CLICK_TIME);
    ctx.all_styles_mut(|s| {
        s.spacing.interact_size.y = 28.0;
        s.spacing.button_padding = egui::vec2(9.0, 5.0);
        s.spacing.item_spacing = egui::vec2(6.0, 6.0);
        s.spacing.icon_width = 18.0;
    });
}

/// Yalnız değer değişince yazılır (bkz. `Scene`).
fn go_to_tab(tab: &mut ResMut<Tab>, to: Tab) {
    if **tab != to {
        **tab = to;
    }
}

/// Panelin genişliğini üçe bölen sekme düğmeleri.
fn tabs_ui(ui: &mut egui::Ui, tab: &mut ResMut<Tab>, lang: Lang) {
    ui.columns(Tab::ALL.len(), |columns| {
        for (ui, t) in columns.iter_mut().zip(Tab::ALL) {
            let label = egui::RichText::new(text::tab(t, lang)).strong();
            let button = egui::Button::selectable(**tab == t, label)
                .min_size(egui::vec2(ui.available_width(), 34.0));
            if ui.add(button).clicked() {
                go_to_tab(tab, t);
            }
        }
    });
}

/// Çalış ve Quiz sekmelerinin kendi içeriği; bir yapıya tıklanırsa kimliğini döndürür.
fn practice_tabs_ui(
    ui: &mut egui::Ui,
    tab: Tab,
    atlas: &Atlas,
    scene: &mut Scene,
    quiz: &mut Quiz,
    study: &mut ResMut<Study>,
    lang: Lang,
) -> Option<String> {
    if tab == Tab::Quiz {
        // Açık katmanlar ve terimler yüklenmeden başlatılamaz.
        let ready = !atlas.parts.is_empty()
            && !atlas.search.0.is_empty()
            && !scene.layers.loading(&atlas.assets);
        quiz::start_ui(ui, quiz, lang, ready);
        ui.separator();
        systems_ui(ui, atlas, scene, lang);
        return None;
    }
    let (body, region) = (scene.layers.body(), *scene.region);
    quiz::progress_ui(
        ui,
        quiz,
        study,
        &atlas.parts,
        &atlas.terms,
        body,
        region,
        lang,
    )
}

/// Hazır bakış açıları. Sağ/sol bedenin kendi sağı ve solu (sağ taraf -X'te, bkz. docs/mimari.md).
fn view_ui(ui: &mut egui::Ui, free: bool, lang: Lang, act: &mut Actions) {
    ui.horizontal_wrapped(|ui| {
        ui.label(text::VIEW.get(lang));
        for (label, yaw) in [
            (text::VIEW_FRONT, 0.0),
            (text::VIEW_BACK, PI),
            (text::VIEW_RIGHT, -FRAC_PI_2),
            (text::VIEW_LEFT, FRAC_PI_2),
        ] {
            if ui.small_button(label.get(lang)).clicked() {
                act.look_from = Some(yaw);
            }
        }
        if ui.small_button(text::VIEW_RESET.get(lang)).clicked() {
            act.reset_view = true;
        }
    });
    let mut on = free;
    if ui.checkbox(&mut on, text::FREE_MOVE.get(lang)).changed() {
        act.free = Some(on);
    }
}

/// Neye bakılıyor: beden ve bölge; üç sekmede de geçerli.
/// Beden: BodyParts3D erkek ya da HRA kadın (ayrı kaynak, birlikte gösterilmez).
fn scope_ui(ui: &mut egui::Ui, scene: &Scene, lang: Lang, act: &mut Actions) {
    let now = scene.layers.body();
    ui.horizontal(|ui| {
        ui.label(text::BODY.get(lang));
        for b in Body::ALL {
            if ui.selectable_label(now == b, text::body(b, lang)).clicked() {
                act.body = Some(b);
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(text::REGION.get(lang));
        for r in std::iter::once(None).chain(Region::ALL.map(Some)) {
            let chosen = scene.region.0 == r;
            if ui.selectable_label(chosen, text::region(r, lang)).clicked() && !chosen {
                act.region = Some(r);
            }
        }
    });
}

/// Deri, kıllar ve tek tek gizlenen yapılar.
fn skin_ui(ui: &mut egui::Ui, atlas: &Atlas, scene: &mut Scene, lang: Lang) {
    let now = scene.layers.body();
    // Deri saydam: iç yapılar görünür, deriye taşan damar/fasya sorunu da kaybolur.
    ui.horizontal_wrapped(|ui| {
        let mut skin = scene.skin.0;
        if ui
            .checkbox(&mut skin, text::TRANSPARENT_SKIN.get(lang))
            .changed()
        {
            scene.skin.0 = skin;
        }
        // Kıl parçası olmayan bedende düğmesi de yok.
        for h in Hair::ALL {
            if !atlas.parts.has_hair(now, h) {
                continue;
            }
            let mut on = scene.hair.is_on(h);
            if ui.checkbox(&mut on, text::hair(h, lang)).changed() {
                scene.hair.set(h, on);
            }
        }
    });
    if !scene.hidden.0.is_empty() {
        let label = format!("{} ({})", text::SHOW_HIDDEN.get(lang), scene.hidden.0.len());
        if ui.button(label).clicked() {
            scene.hidden.0.clear();
        }
    }
}

fn search_ui(
    ui: &mut egui::Ui,
    atlas: &Atlas,
    scene: &Scene,
    search: &mut SearchBox,
    lang: Lang,
    act: &mut Actions,
) {
    if scene.selection.0.is_none() {
        ui.label(text::PICK_SOMETHING.get(lang));
    }
    ui.add(
        egui::TextEdit::singleline(&mut search.text)
            .hint_text(text::SEARCH_HINT.get(lang))
            .desired_width(f32::INFINITY),
    );
    if search.text != search.searched || atlas.search.is_changed() {
        search.searched.clone_from(&search.text);
        search.hits = atlas
            .search
            .0
            .query(&search.text, SEARCH_LIMIT)
            .into_iter()
            .map(|id| id.0.clone())
            .collect();
    }
    if search.text.trim().is_empty() {
        return;
    }
    if search.hits.is_empty() {
        ui.small(text::NO_RESULTS.get(lang));
    }
    for id in &search.hits {
        let part = atlas.parts.get(id);
        let sys = part.and_then(|p| System::from_stem(&p.system));
        // Aynı organ iki bedende de olabilir (kalp): beden adı da yazılır.
        let label = format!(
            "{}  ·  {}  ·  {}",
            atlas.terms.name(id, lang).0,
            sys.map_or("?", |s| text::system(s, lang)),
            part.map_or("?", |p| text::body(p.body(), lang))
        );
        let selected = scene.selection.0.as_ref() == Some(id);
        if ui.selectable_label(selected, label).clicked() {
            act.go_to = Some(id.clone());
        }
    }
}

fn systems_ui(ui: &mut egui::Ui, atlas: &Atlas, scene: &mut Scene, lang: Lang) {
    egui::CollapsingHeader::new(text::SYSTEMS.get(lang))
        .id_salt("systems") // dil değişince açık kalsın
        .default_open(false)
        .show(ui, |ui| {
            for sys in System::ALL {
                // Bu bedende parçası olmayan sistem listelenmez.
                let count = atlas.parts.count(scene.layers.body(), sys);
                if count == 0 {
                    continue;
                }
                let mut on = scene.layers.is_visible(sys);
                ui.horizontal(|ui| {
                    let label = format!("{} ({count})", text::system(sys, lang));
                    if ui.checkbox(&mut on, label).changed() {
                        scene.layers.set(sys, on);
                    }
                    match scene.layers.state(sys, &atlas.assets) {
                        LayerState::Loading => {
                            ui.small(text::LOADING.get(lang));
                        }
                        LayerState::Failed => {
                            ui.colored_label(WARNING, text::LOAD_FAILED.get(lang));
                        }
                        LayerState::Off | LayerState::Ready => {}
                    }
                });
            }
        });
}

/// Yapının nereden geldiği, anahtarının önekinden (docs/mimari.md); (metin, yaklaşık mı).
fn origin(id: &str) -> Option<(text::Text, bool)> {
    match id.split_once(':')?.0 {
        "MALE" => Some((text::FROM_MALE, true)),
        "DONOR" => Some((text::FROM_DONOR, true)),
        "CT" => Some((text::FROM_CT, false)),
        "NLM" => Some((text::FROM_CRYO, false)),
        _ => None,
    }
}

fn selection_ui(
    ui: &mut egui::Ui,
    atlas: &Atlas,
    scene: &mut Scene,
    lang: Lang,
    act: &mut Actions,
) {
    let Some(id) = scene.selection.0.clone() else {
        return;
    };
    let (name, missing) = atlas.terms.name(&id, lang);
    ui.heading(name);
    if missing {
        ui.small(text::NO_TRANSLATION.get(lang));
    }
    match origin(&id) {
        Some((t, true)) => {
            ui.colored_label(WARNING, t.get(lang));
        }
        Some((t, false)) => {
            ui.small(t.get(lang));
        }
        None => {}
    }
    let part = atlas.parts.get(&id);
    if let Some(p) = part {
        if let Some(s) = System::from_stem(&p.system) {
            ui.label(format!(
                "{} {}",
                text::SYSTEM.get(lang),
                text::system(s, lang)
            ));
        }
        if let Some(parent) = &p.parent {
            // Modelde olmayan üst yapının adı bulunmayabilir; kodunu yazmak bir şey anlatmaz.
            let name = atlas.terms.name(parent, lang).0;
            if name != parent {
                ui.label(format!("{} {name}", text::PARENT.get(lang)));
            }
        }
    }
    ui.small(format!("{id} · {} OBJ", part.map_or(0, |p| p.files.len())));
    ui.horizontal(|ui| {
        if ui.button(text::FOCUS.get(lang)).clicked() {
            act.go_to = Some(id.clone());
        }
        // Gizle: altındaki yapı görünür ve tıklanır (kasları tek tek soymak için).
        if ui.button(text::HIDE.get(lang)).clicked() {
            scene.hidden.0.insert(id.clone());
            scene.selection.0 = None;
        }
        if ui.button(text::DESELECT.get(lang)).clicked() {
            scene.selection.0 = None;
        }
    });
    let mut mode = *scene.mode;
    ui.horizontal(|ui| {
        ui.label(text::OTHERS.get(lang));
        for (m, label) in [
            (ViewMode::Normal, text::OTHERS_NORMAL),
            (ViewMode::Isolate, text::OTHERS_HIDDEN),
            (ViewMode::XRay, text::OTHERS_XRAY),
        ] {
            ui.selectable_value(&mut mode, m, label.get(lang));
        }
    });
    if mode != *scene.mode {
        *scene.mode = mode;
    }
}

/// Panelin altı: kamera yardımı ve kaynak atfı.
fn footer(ui: &mut egui::Ui, body: Body, free: bool, lang: Lang) {
    let help = if free {
        text::FREE_HELP
    } else {
        text::CAMERA_HELP
    };
    egui::CollapsingHeader::new(text::HELP.get(lang))
        .id_salt("help")
        .show(ui, |ui| ui.small(help.get(lang)));
    egui::CollapsingHeader::new(text::SOURCES.get(lang))
        .id_salt("sources")
        .show(ui, |ui| sources_ui(ui, body, lang));
}

/// Kaynak atfı (CC BY 4.0).
fn sources_ui(ui: &mut egui::Ui, body: Body, lang: Lang) {
    match body {
        Body::Female => {
            // Metinler docs/lisans-atif.md ile aynı tutulur (CC BY 4.0 ve NLM şartları).
            ui.small(text::DATA_FEMALE.get(lang));
            ui.small("• Human Reference Atlas (HuBMAP), 3D Reference Organs, female");
            ui.small(text::DATA_BP3D.get(lang));
            ui.small(
                "• Visible-Human-3d-Models, S. H. Alavi, M. Asseln, 2026, doi:10.57967/hf/10464",
            );
            ui.small("• Andreassen vd. 2023, Sci Data 10, 34, doi:10.1038/s41597-022-01905-2");
            ui.small(format!(
                "Courtesy of the U.S. National Library of Medicine. {}",
                text::DATA_NLM.get(lang)
            ));
        }
        Body::Male => {
            ui.small(text::DATA_MALE.get(lang));
        }
    }
}

fn apply(act: Actions, atlas: &Atlas, scene: &mut Scene, cam: &mut Mut<OrbitCamera>) {
    // Parça listesi ilk geldiğinde bedenin gerçek ölçüsüne otur.
    if atlas.parts.is_changed() {
        show_region(atlas, scene, cam);
    }
    if let Some(r) = act.region {
        scene.region.0 = r;
        show_region(atlas, scene, cam);
    }
    if let Some(body) = act.body.filter(|b| *b != scene.layers.body()) {
        switch_body(body, atlas, scene, cam);
        scene.selection.0 = None; // seçim öteki bedende kalmasın
    }
    if let Some(yaw) = act.look_from {
        cam.look_from(yaw, 0.0);
    }
    if let Some(free) = act.free {
        cam.free = free;
    }
    if act.reset_view {
        cam.go_home();
    }
    if let Some(id) = act.go_to {
        if let Some(p) = atlas.parts.get(&id) {
            if p.body() != scene.layers.body() {
                switch_body(p.body(), atlas, scene, cam); // sonuç öteki bedendeyse oraya geç
            }
            if let Some(s) = System::from_stem(&p.system) {
                if !scene.layers.is_visible(s) {
                    scene.layers.set(s, true); // kapalı sistemdeki parça seçilince sistemi aç
                }
            }
            if atlas.parts.outside(scene.region.0, &id) {
                scene.region.0 = None; // bölge dışındaki sonuç da görünsün
            }
            if let Some(h) = atlas.parts.hair(&id) {
                if !scene.hair.is_on(h) {
                    scene.hair.set(h, true); // kapalı kıl da seçilince açılır
                }
            }
            cam.focus(Vec3::from(p.min), Vec3::from(p.max));
        }
        if scene.hidden.0.contains(&id) {
            scene.hidden.0.remove(&id);
        }
        if scene.selection.0.as_ref() != Some(&id) {
            scene.selection.0 = Some(id);
        }
    }
}

fn switch_body(body: Body, atlas: &Atlas, scene: &mut Scene, cam: &mut Mut<OrbitCamera>) {
    scene.layers.set_body(body);
    show_region(atlas, scene, cam);
}

/// Kamerayı gösterilen bölgeye (yoksa bütün bedene) oturt; "Başa dön" de oraya döner.
fn show_region(atlas: &Atlas, scene: &Scene, cam: &mut Mut<OrbitCamera>) {
    let body = scene.layers.body();
    if let Some((min, max)) = atlas.parts.bounds_of(body, scene.region.0) {
        cam.show_body(min, max);
    }
}
