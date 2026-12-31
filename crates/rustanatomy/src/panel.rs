//! Sol üstteki panel: dil, bakış, beden, arama, sistemler, quiz, seçili yapı ve kaynak atfı.

use crate::camera::OrbitCamera;
use crate::data::{LoadProblems, Parts, Search, Terms};
use crate::font;
use crate::hair::{Hair, HairView};
use crate::layers::{LayerState, Layers};
use crate::picking::{Hidden, Selection, SkinXRay, ViewMode};
use crate::quiz::{self, Quiz};
use crate::store::Study;
use crate::text;
use anatomy_core::{Body, Lang, System};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use std::f32::consts::{FRAC_PI_2, PI};

/// Arama sonuç listesinin uzunluğu.
const SEARCH_LIMIT: usize = 8;
const WARNING: egui::Color32 = egui::Color32::from_rgb(230, 180, 80);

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
    layers: ResMut<'w, Layers>,
}

/// Panelde istenen, pencere kapandıktan sonra uygulanan işler.
#[derive(Default)]
struct Actions {
    body: Option<Body>,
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

fn side_panel(
    mut contexts: EguiContexts,
    atlas: Atlas,
    mut scene: Scene,
    mut quiz: ResMut<Quiz>,
    mut study: ResMut<Study>,
    mut search_box: Local<SearchBox>,
    mut cams: Query<&mut OrbitCamera>,
) -> Result {
    let mut act = Actions::default();
    let free = cams.single().is_ok_and(|c| c.free);

    // Köşeye sabit, katlanabilir pencere: telefonda modeli kapatmasın diye katlanabilir.
    egui::Window::new("rustanatomy")
        .anchor(egui::Align2::LEFT_TOP, [8.0, 8.0])
        .resizable(false)
        .default_width(270.0)
        .show(contexts.ctx_mut()?, |ui| {
            // Alçak ekranda (yatay telefon) panel taşmasın, kaysın. Pay: başlık ve kenarlar.
            let height = (ui.ctx().content_rect().height() - 64.0).max(80.0);
            egui::ScrollArea::vertical()
                .max_height(height)
                .show(ui, |ui| {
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
                    view_ui(ui, free, lang, &mut act);
                    ui.separator();

                    // Quiz sürerken panelin geri kalanı gizli: arama ve seçim bilgisi cevabı söyler.
                    if quiz.running() {
                        quiz::round_ui(ui, &mut quiz, &atlas.terms, lang);
                    } else {
                        body_ui(ui, &atlas, &mut scene, lang, &mut act);
                        ui.separator();
                        search_ui(ui, &atlas, &scene, &mut search_box, lang, &mut act);
                        ui.separator();
                        systems_ui(ui, &atlas, &mut scene, lang);
                        ui.separator();
                        // Quiz: açık katmanlar ve terimler yüklenmeden başlatılamaz.
                        let ready = !atlas.parts.is_empty()
                            && !atlas.search.0.is_empty()
                            && !scene.layers.loading(&atlas.assets);
                        if let Some(id) = quiz::menu_ui(ui, &mut quiz, &atlas.terms, lang, ready) {
                            act.go_to = Some(id);
                        }
                        let body = scene.layers.body();
                        quiz::progress_ui(ui, &mut quiz, &mut study, &atlas.parts, body, lang);
                        ui.separator();
                        selection_ui(ui, &atlas, &mut scene, lang, &mut act);
                    }
                    ui.separator();
                    footer(ui, scene.layers.body(), free, lang);
                });
        });

    if let Ok(mut cam) = cams.single_mut() {
        apply(act, &atlas, &mut scene, &mut cam);
    }
    Ok(())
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

/// Beden: BodyParts3D erkek ya da HRA kadın (ayrı kaynak, birlikte gösterilmez).
fn body_ui(ui: &mut egui::Ui, atlas: &Atlas, scene: &mut Scene, lang: Lang, act: &mut Actions) {
    let now = scene.layers.body();
    ui.horizontal(|ui| {
        ui.label(text::BODY.get(lang));
        for b in Body::ALL {
            if ui.selectable_label(now == b, text::body(b, lang)).clicked() {
                act.body = Some(b);
            }
        }
    });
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
        ui.label(text::PICK_SOMETHING.get(lang));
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
    ui.small(help.get(lang));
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
        if let Some((min, max)) = atlas.parts.bounds(scene.layers.body()) {
            cam.show_body(min, max);
        }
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
    if let Some((min, max)) = atlas.parts.bounds(body) {
        cam.show_body(min, max);
    }
}
