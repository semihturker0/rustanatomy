//! Quiz: iki kip, panel arayüzü ve sahneyle bağı. Soru, çeldirici ve skor mantığı
//! `anatomy_core::quiz`'de (Bevy'siz, birim testli).
//!
//! - Sorular gösterilen bedenin açık sistemlerinden gelir; tur boyunca panelin geri kalanı (arama, seçim
//!   bilgisi) gizlenir, yoksa cevabı söylerdi. Deri her şeyi örttüğü için tur boyunca kapatılır.
//! - Bul: yalnız dışarıdan gerçekten görünen yapılar sorulur (`exposed`, ışınla denetlenir).
//! - Adını seç: işaretli yapı vurgulanır, diğerleri X-ray olur; derindeki yapı da böyle görünür.

use crate::camera::OrbitCamera;
use crate::data::{Parts, Terms};
use crate::layers::Layers;
use crate::picking::{ApplyView, RegionView, Selection, ViewMode};
use crate::store::Study;
use crate::text;
use anatomy_core::quiz::{options_lang, Item, Kind, Round, Score};
use anatomy_core::{Body, Lang, System};
use bevy::gltf::GltfMeshName;
use bevy::mesh::VertexAttributeValues;
use bevy::picking::mesh_picking::ray_cast::{MeshRayCast, MeshRayCastSettings, RayCastVisibility};
use bevy::prelude::*;
use bevy_egui::egui;
use std::collections::HashSet;

/// Bul kipinde bundan küçük yapı sorulmaz (en uzun kenar, metre): bütün bedende tıklanamaz.
const MIN_FIND_SIZE: f32 = 0.012;
/// Görünürlük denetimi: yapının bu kadar köşesine dışarıdan ışın yollanır...
const EXPOSURE_RAYS: usize = 32;
/// ...en az bu kadarı yapının kendisine çarpmalı.
const EXPOSURE_HITS: usize = 5;
/// Işının başlangıcı yüzeyden bu kadar uzakta (metre): bedenin dışında kalır.
const RAY_START: f32 = 3.0;
/// İşaretli/doğru yapıya odaklanınca en az bu kadar uzakta dur: çevresi de görünsün.
const MIN_FOCUS_DISTANCE: f32 = 0.5;
/// Görünüm değişince görünürlüklerin sahneye işlenmesi için beklenen kare.
const SETTLE_FRAMES: u8 = 2;

const GOOD: egui::Color32 = egui::Color32::from_rgb(110, 200, 120);
const BAD: egui::Color32 = egui::Color32::from_rgb(235, 110, 100);

enum Command {
    Start(Kind),
    /// Gösterilen bedende zorlanılan yapılardan tur; kapalıysa sistemleri tur boyunca açılır.
    Practice,
    Answer(String),
    Next,
    Skip,
    Finish,
}

/// Biten turun özeti; kapatılana kadar panelde durur.
enum Outcome {
    Done {
        score: Score,
        missed: Vec<String>,
        /// Yanlış bilinip tekrarında doğru bilinenler.
        learned: Vec<String>,
    },
    /// Açık sistemlerde sorulacak yeterli yapı yok.
    TooFew,
}

/// Tur başlamadan önceki görünüm; tur bitince geri konur.
struct SavedView {
    mode: ViewMode,
    /// Bedende açık olan sistemler.
    open: Vec<System>,
}

#[derive(Resource, Default)]
pub struct Quiz {
    round: Option<Round>,
    outcome: Option<Outcome>,
    command: Option<Command>,
    saved: Option<SavedView>,
    /// Kamerayı biz oynatmadan önceki yeri (hedef, uzaklık). Bul kipinde sonraki soruda, diğerinde tur
    /// bitince geri dönülür.
    saved_cam: Option<(Vec3, f32)>,
    settle: u8,
    /// "İlerlemeyi sil"e basıldı, onay bekleniyor.
    confirm_reset: bool,
}

impl Quiz {
    pub fn running(&self) -> bool {
        self.round.is_some()
    }

    /// Soru hazırlanıyor ya da işlenmeyi bekleyen bir düğme var: olay gelmese de kareler sürmeli.
    pub fn busy(&self) -> bool {
        self.command.is_some() || self.round.as_ref().is_some_and(|r| r.question().is_none())
    }

    /// Modelde bir yapıya tıklandı: yalnız Bul kipinde cevaptır.
    pub fn clicked(&mut self, id: &str) {
        if self.round.as_ref().is_some_and(|r| r.kind() == Kind::Find) {
            self.command = Some(Command::Answer(id.to_owned()));
        }
    }
}

pub struct QuizPlugin;

impl Plugin for QuizPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Quiz>()
            .init_resource::<Study>()
            .add_systems(
                Update,
                (run_command, next_question.run_if(waiting_for_question))
                    .chain()
                    .before(ApplyView),
            );
    }
}

fn waiting_for_question(quiz: Res<Quiz>) -> bool {
    quiz.round.as_ref().is_some_and(|r| r.question().is_none())
}

fn extent(p: &crate::data::PartInfo) -> f32 {
    (Vec3::from(p.max) - Vec3::from(p.min)).max_element()
}

/// Gösterilen bedende zorlanılan yapılar: kimlik ve sistem. Yayından kalkmış yapı sayılmaz.
fn struggling<'a>(
    study: &'a Study,
    parts: &'a Parts,
    body: Body,
    region: RegionView,
) -> impl Iterator<Item = (&'a str, System)> {
    study
        .0
         .0
        .iter()
        .filter(|(_, r)| r.struggling())
        .filter_map(move |(id, _)| {
            let p = parts
                .get(id)
                .filter(|p| p.body() == body && !parts.outside(region.0, id))?;
            let system = System::from_stem(&p.system)?;
            (system != System::Integumentary).then_some((id.as_str(), system))
        })
}

/// Gösterilen bedenin açık sistemlerindeki yapılar.
fn pool(
    kind: Kind,
    parts: &Parts,
    terms: &Terms,
    layers: &Layers,
    region: RegionView,
) -> Vec<Item> {
    let mut items: Vec<Item> = parts
        .values()
        .filter(|p| p.body() == layers.body() && !parts.outside(region.0, &p.fma))
        .filter(|p| kind == Kind::Name || extent(p) >= MIN_FIND_SIZE)
        .filter_map(|p| {
            let system = System::from_stem(&p.system)?;
            if system == System::Integumentary || !layers.is_visible(system) {
                return None;
            }
            let center = (Vec3::from(p.min) + Vec3::from(p.max)) / 2.0;
            Some(Item {
                id: p.fma.clone(),
                name: terms.name(&p.fma, Lang::En).0.to_owned(),
                system,
                parent: p.parent.clone(),
                center: center.to_array(),
            })
        })
        .collect();
    items.sort_by(|a, b| a.id.cmp(&b.id)); // HashMap sırası rastgele; tohum tek belirleyici olsun
    items
}

#[allow(clippy::too_many_arguments)]
fn run_command(
    mut quiz: ResMut<Quiz>,
    mut study: ResMut<Study>,
    time: Res<Time<Real>>,
    parts: Res<Parts>,
    terms: Res<Terms>,
    region: Res<RegionView>,
    mut layers: ResMut<Layers>,
    mut selection: ResMut<Selection>,
    mut mode: ResMut<ViewMode>,
    mut cams: Query<&mut OrbitCamera>,
) {
    if quiz.command.is_none() {
        return;
    }
    let quiz = &mut *quiz;
    match quiz.command.take() {
        Some(c @ (Command::Start(_) | Command::Practice)) => {
            let body = layers.body();
            let open: Vec<System> = layers.open_in(body).collect();
            // Tohum: düğmeye basılan an (nanosaniye).
            let seed = time.elapsed().as_nanos() as u64;
            let round = if let Command::Start(kind) = c {
                Round::new(kind, pool(kind, &parts, &terms, &layers, *region), seed)
            } else {
                let (targets, systems): (HashSet<String>, HashSet<System>) =
                    struggling(&study, &parts, body, *region)
                        .map(|(id, s)| (id.to_owned(), s))
                        .unzip();
                for s in systems {
                    layers.set(s, true);
                }
                let items = pool(Kind::Name, &parts, &terms, &layers, *region);
                Round::practice(Kind::Name, items, &targets, seed)
            };
            let Some(round) = round else {
                layers.restore(body, &open);
                quiz.outcome = Some(Outcome::TooFew);
                return;
            };
            quiz.round = Some(round);
            quiz.outcome = None;
            quiz.saved = Some(SavedView { mode: *mode, open });
            layers.set(System::Integumentary, false);
            selection.0 = None;
            *mode = ViewMode::Normal;
            quiz.settle = SETTLE_FRAMES;
        }
        Some(Command::Answer(id)) => {
            let Some(round) = &mut quiz.round else {
                return;
            };
            let Some(correct) = round.answer(&id) else {
                return;
            };
            // Bul kipinde doğru yapı şimdi gösterilir; yanlışta kamera da oraya gider.
            let target = round.question().map(|q| q.target.clone());
            if let Some(q) = round.question().filter(|q| !q.repeat) {
                study.0.answered(&q.target, correct);
            }
            if round.kind() == Kind::Find {
                if !correct {
                    *mode = ViewMode::XRay;
                    if let (Some(p), Ok(mut cam)) = (
                        target.as_ref().and_then(|t| parts.get(t)),
                        cams.single_mut(),
                    ) {
                        quiz.saved_cam = Some((cam.target, cam.distance));
                        look_at(&mut cam, p);
                    }
                }
                selection.0 = target;
            }
        }
        Some(c @ (Command::Next | Command::Skip)) => {
            let Some(round) = &mut quiz.round else {
                return;
            };
            match c {
                Command::Next => round.advance(),
                _ => round.skip(),
            }
            // Adını seç kipinde sıradaki soru aynı karede gelir; görünüm arada normale dönüp titremesin.
            if round.kind() == Kind::Find {
                selection.0 = None;
                *mode = ViewMode::Normal;
                restore_camera(quiz, &mut cams);
                quiz.settle = SETTLE_FRAMES;
            }
        }
        Some(Command::Finish) => {
            finish(quiz, &mut layers, &mut selection, &mut mode);
            restore_camera(quiz, &mut cams);
        }
        None => {}
    }
}

fn look_at(cam: &mut OrbitCamera, p: &crate::data::PartInfo) {
    cam.focus(Vec3::from(p.min), Vec3::from(p.max));
    cam.distance = cam.distance.max(MIN_FOCUS_DISTANCE);
}

fn restore_camera(quiz: &mut Quiz, cams: &mut Query<&mut OrbitCamera>) {
    if let (Some((target, distance)), Ok(mut cam)) = (quiz.saved_cam.take(), cams.single_mut()) {
        cam.target = target;
        cam.distance = distance;
    }
}

/// Turu kapat, özeti bırak, görünümü geri koy.
fn finish(quiz: &mut Quiz, layers: &mut Layers, selection: &mut Selection, mode: &mut ViewMode) {
    if let Some(round) = quiz.round.take() {
        quiz.outcome = Some(Outcome::Done {
            score: round.score(),
            missed: round.missed().to_vec(),
            learned: round.learned().to_vec(),
        });
    }
    if let Some(saved) = quiz.saved.take() {
        *mode = saved.mode;
        let body = layers.body(); // tur sırasında beden değiştirilemez
        layers.restore(body, &saved.open);
    }
    selection.0 = None;
}

/// Soru yokken: karede bir aday denetler, uygunsa sorar; tur bittiyse kapatır.
#[allow(clippy::too_many_arguments)]
fn next_question(
    mut quiz: ResMut<Quiz>,
    parts: Res<Parts>,
    assets: Res<AssetServer>,
    mut layers: ResMut<Layers>,
    mut selection: ResMut<Selection>,
    mut mode: ResMut<ViewMode>,
    mut cams: Query<&mut OrbitCamera>,
    named: Query<(Entity, &GltfMeshName, &Mesh3d, &GlobalTransform)>,
    meshes: Res<Assets<Mesh>>,
    mut ray_cast: MeshRayCast,
) {
    // Çalışma turu kapalı sistemleri açar: yüklenmeden soru işaretlenemez.
    if layers.loading(&assets) {
        return;
    }
    if quiz.settle > 0 {
        quiz.settle -= 1;
        return;
    }
    let quiz = &mut *quiz;
    let Some(round) = &mut quiz.round else {
        return;
    };
    if round.finished() {
        finish(quiz, &mut layers, &mut selection, &mut mode);
        restore_camera(quiz, &mut cams);
        return;
    }
    match round.kind() {
        Kind::Find => {
            let Some(id) = round.candidate().map(|c| c.id.clone()) else {
                return;
            };
            if exposed(&id, &named, &meshes, &mut ray_cast) {
                round.ask();
            } else {
                round.reject();
            }
        }
        Kind::Name => {
            round.ask();
            if let Some(q) = round.question() {
                *mode = ViewMode::XRay;
                selection.0 = Some(q.target.clone());
                if let (Some(p), Ok(mut cam)) = (parts.get(&q.target), cams.single_mut()) {
                    // Turdan önceki kamera; tur bitince geri konur.
                    quiz.saved_cam.get_or_insert((cam.target, cam.distance));
                    look_at(&mut cam, p);
                }
            }
        }
    }
}

/// Yapı dışarıdan görünüyor mu? Yüzeyine dağılmış köşelere, köşe normali boyunca dışarıdan ışın yollar;
/// ilk çarpılan yapının kendisi olmalı (kullanıcının tıklaması da aynı yolu izler).
fn exposed(
    id: &str,
    named: &Query<(Entity, &GltfMeshName, &Mesh3d, &GlobalTransform)>,
    meshes: &Assets<Mesh>,
    ray_cast: &mut MeshRayCast,
) -> bool {
    let mut own = HashSet::new();
    let mut points: Vec<(Vec3, Vec3)> = Vec::new();
    for (entity, name, mesh, transform) in named {
        if name.0 != id {
            continue;
        }
        own.insert(entity);
        let Some(mesh) = meshes.get(&mesh.0) else {
            continue;
        };
        if let (
            Some(VertexAttributeValues::Float32x3(pos)),
            Some(VertexAttributeValues::Float32x3(nor)),
        ) = (
            mesh.attribute(Mesh::ATTRIBUTE_POSITION),
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL),
        ) {
            let m = transform.affine();
            points.extend(pos.iter().zip(nor).map(|(p, n)| {
                (
                    m.transform_point3(Vec3::from(*p)),
                    m.transform_vector3(Vec3::from(*n)),
                )
            }));
        }
    }
    let settings = MeshRayCastSettings::default().with_visibility(RayCastVisibility::Visible);
    let step = (points.len() / EXPOSURE_RAYS).max(1);
    let mut hits = 0;
    for (p, n) in points.into_iter().step_by(step) {
        let Ok(dir) = Dir3::new(-n) else {
            continue;
        };
        let ray = Ray3d::new(p - dir * RAY_START, dir);
        if ray_cast
            .cast_ray(ray, &settings)
            .first()
            .is_some_and(|(e, _)| own.contains(e))
        {
            hits += 1;
            if hits >= EXPOSURE_HITS {
                return true;
            }
        }
    }
    false
}

/// Biten turun özeti (varsa). Özetteki bir yapıya tıklanırsa kimliğini döndürür (seç + odakla).
pub fn outcome_ui(ui: &mut egui::Ui, quiz: &mut Quiz, terms: &Terms, lang: Lang) -> Option<String> {
    let mut go_to = None;
    let mut close = false;
    match &quiz.outcome {
        None => {}
        Some(Outcome::TooFew) => {
            ui.label(text::QUIZ_TOO_FEW.get(lang));
            ui.separator();
        }
        Some(Outcome::Done {
            score,
            missed,
            learned,
        }) => {
            ui.strong(text::QUIZ_DONE.get(lang));
            score_ui(ui, *score, lang);
            if score.asked() == 0 {
                ui.small(text::QUIZ_NONE_ANSWERED.get(lang));
            }
            if !missed.is_empty() {
                ui.label(text::QUIZ_MISSED.get(lang));
                for id in missed {
                    let mut label = egui::RichText::new(terms.name(id, lang).0);
                    if learned.contains(id) {
                        label = label.color(GOOD); // tekrarında doğru bilindi
                    }
                    if ui.selectable_label(false, label).clicked() {
                        go_to = Some(id.clone());
                    }
                }
                if !learned.is_empty() {
                    ui.small(text::QUIZ_LEARNED.get(lang));
                }
            }
            close = ui.button(text::QUIZ_CLOSE.get(lang)).clicked();
            ui.separator();
        }
    }
    if close {
        quiz.outcome = None;
    }
    go_to
}

/// Tur başlatma düğmeleri. `ready`: açık katmanlar yüklendi.
pub fn start_ui(ui: &mut egui::Ui, quiz: &mut Quiz, lang: Lang, ready: bool) {
    ui.add_enabled_ui(ready, |ui| {
        for (kind, label) in [(Kind::Name, text::QUIZ_NAME), (Kind::Find, text::QUIZ_FIND)] {
            if big_button(ui, label.get(lang)) {
                quiz.command = Some(Command::Start(kind));
            }
        }
    });
    let note = if ready {
        text::QUIZ_SOURCE
    } else {
        text::LOADING
    };
    ui.small(note.get(lang));
}

/// Panel genişliğinde düğme.
fn big_button(ui: &mut egui::Ui, label: impl Into<egui::WidgetText>) -> bool {
    let size = egui::vec2(ui.available_width(), 38.0);
    ui.add(egui::Button::new(label).wrap().min_size(size))
        .clicked()
}

/// "Çalış" sekmesi: bütün turlardan biriken ilerleme ve gösterilen beden ile bölgede zorlanılan yapılar.
/// Listedeki bir yapıya tıklanırsa kimliğini döndürür.
#[allow(clippy::too_many_arguments)]
pub fn progress_ui(
    ui: &mut egui::Ui,
    quiz: &mut Quiz,
    study: &mut ResMut<Study>,
    parts: &Parts,
    terms: &Terms,
    body: Body,
    region: RegionView,
    lang: Lang,
) -> Option<String> {
    let c = study.0.counts();
    if c.asked == 0 {
        ui.label(text::STUDY_EMPTY.get(lang));
        return None;
    }
    ui.label(format!("{}: {}", text::STUDY_ASKED.get(lang), c.asked));
    ui.colored_label(
        GOOD,
        format!("{}: {}", text::STUDY_KNOWN.get(lang), c.known),
    );
    ui.small(text::STUDY_KNOWN_HELP.get(lang));
    ui.colored_label(
        BAD,
        format!("{}: {}", text::STUDY_STRUGGLING.get(lang), c.struggling),
    );
    let mut go_to = None;
    let mut weak: Vec<&str> = struggling(study, parts, body, region)
        .map(|(id, _)| id)
        .collect();
    if weak.is_empty() {
        if c.struggling > 0 {
            ui.small(text::STUDY_ELSEWHERE.get(lang));
        }
    } else {
        if big_button(ui, format!("{} ({})", text::PRACTICE.get(lang), weak.len())) {
            quiz.command = Some(Command::Practice);
        }
        ui.small(text::PRACTICE_HELP.get(lang));
        weak.sort_by_key(|id| terms.name(id, lang).0);
        for id in weak {
            if ui.selectable_label(false, terms.name(id, lang).0).clicked() {
                go_to = Some(id.to_owned());
            }
        }
    }
    ui.separator();
    if quiz.confirm_reset {
        ui.label(text::RESET_SURE.get(lang));
        ui.horizontal(|ui| {
            if ui.button(text::RESET_YES.get(lang)).clicked() {
                study.0 = Default::default();
                quiz.confirm_reset = false;
            }
            if ui.button(text::RESET_NO.get(lang)).clicked() {
                quiz.confirm_reset = false;
            }
        });
    } else if ui.button(text::RESET.get(lang)).clicked() {
        quiz.confirm_reset = true;
    }
    go_to
}

fn score_ui(ui: &mut egui::Ui, score: Score, lang: Lang) {
    ui.horizontal(|ui| {
        let (c, w, s) = (
            text::CORRECT.get(lang),
            text::WRONG.get(lang),
            text::SKIPPED.get(lang),
        );
        ui.colored_label(GOOD, format!("{c}: {}", score.correct));
        ui.colored_label(BAD, format!("{w}: {}", score.wrong));
        ui.label(format!("{s}: {}", score.skipped));
    });
}

/// Tur sırasında panelin içeriği.
pub fn round_ui(ui: &mut egui::Ui, quiz: &mut Quiz, terms: &Terms, lang: Lang) {
    let Some(round) = &quiz.round else {
        return;
    };
    let mut command = None;
    let score = round.score();
    let question = round.question();
    let answered = question.is_some_and(|q| q.given.is_some());
    if question.is_some_and(|q| q.repeat) {
        ui.strong(text::REPEAT.get(lang));
    } else {
        let number = (score.asked() + usize::from(!answered)).min(round.length());
        ui.strong(format!(
            "{} {number}/{}",
            text::QUESTION.get(lang),
            round.length()
        ));
    }
    score_ui(ui, score, lang);
    ui.separator();

    match question {
        None => {
            ui.label(text::PREPARING.get(lang));
        }
        Some(q) => {
            match round.kind() {
                Kind::Find => {
                    ui.label(text::FIND_PROMPT.get(lang));
                    let (name, missing) = terms.name(&q.target, lang);
                    ui.heading(name);
                    if missing {
                        ui.small(text::NO_TRANSLATION.get(lang));
                    }
                    // Çeviri başka bir yapıyla aynı olabilir; İngilizce ad tekildir.
                    let en = terms.name(&q.target, Lang::En).0;
                    if en != name {
                        ui.small(en);
                    }
                }
                Kind::Name => {
                    ui.label(text::NAME_PROMPT.get(lang));
                    let shown = options_lang(&terms.0, &q.options, lang);
                    if shown != lang {
                        ui.small(text::NO_TRANSLATION.get(lang));
                    }
                    for id in &q.options {
                        let mut text = egui::RichText::new(terms.name(id, shown).0);
                        if answered && *id == q.target {
                            text = text.color(GOOD).strong();
                        } else if q.given.as_deref() == Some(id.as_str()) {
                            text = text.color(BAD).strikethrough();
                        }
                        let button = egui::Button::new(text)
                            .wrap()
                            .min_size(egui::vec2(ui.available_width(), 36.0));
                        if ui.add(button).clicked() && !answered {
                            command = Some(Command::Answer(id.clone()));
                        }
                    }
                }
            }
            if let Some(given) = &q.given {
                ui.separator();
                if *given == q.target {
                    ui.colored_label(GOOD, text::IS_CORRECT.get(lang));
                } else {
                    ui.colored_label(BAD, text::IS_WRONG.get(lang));
                    if round.kind() == Kind::Find {
                        ui.label(format!(
                            "{} {}",
                            text::YOU_CLICKED.get(lang),
                            terms.name(given, lang).0
                        ));
                        ui.label(text::NOW_MARKED.get(lang));
                    }
                }
            }
        }
    }

    ui.separator();
    ui.horizontal(|ui| {
        if answered {
            let label = if round.is_last() {
                text::SEE_RESULT
            } else {
                text::NEXT
            }
            .get(lang);
            if ui.button(label).clicked() {
                command = Some(Command::Next);
            }
        } else if ui
            .add_enabled(question.is_some(), egui::Button::new(text::SKIP.get(lang)))
            .clicked()
        {
            command = Some(Command::Skip);
        }
        if ui.button(text::FINISH.get(lang)).clicked() {
            command = Some(Command::Finish);
        }
    });
    if command.is_some() {
        quiz.command = command;
    }
}

/// Testler için: sorusu henüz hazırlanan bir "adını seç" turu; bütün adlar `name` ile başlar.
#[cfg(test)]
pub fn sample(name: &str) -> (Quiz, Terms) {
    let mut terms = Terms::default();
    let items = (0..20u8)
        .map(|i| {
            let id = format!("T{i}");
            let name = format!("{name} {}", char::from(b'a' + i));
            let term = anatomy_core::Term {
                name: name.clone(),
                synonyms: Vec::new(),
            };
            terms
                .0
                .insert(anatomy_core::FmaId(id.clone()), Lang::En, term);
            Item {
                id,
                name,
                system: System::Skeletal,
                parent: None,
                center: [f32::from(i) * 0.1, 0.0, 0.0],
            }
        })
        .collect();
    let quiz = Quiz {
        round: Round::new(Kind::Name, items, 1),
        ..default()
    };
    (quiz, terms)
}

/// Testler için: soruyu sorar ve yanlış cevaplar.
#[cfg(test)]
pub fn answer_wrong(quiz: &mut Quiz) {
    let round = quiz.round.as_mut().unwrap();
    round.ask();
    let question = round.question().unwrap();
    let wrong = question.options.iter().find(|o| **o != question.target);
    let wrong = wrong.unwrap().clone();
    round.answer(&wrong);
}

#[cfg(test)]
mod tests {
    use super::*;
    use anatomy_core::quiz::OPTIONS;

    /// Deri (kıl, kulak ve dudak dahil) açık olsa da sorulmaz.
    #[test]
    fn skin_and_hair_are_never_asked() {
        let part = |fma: &str, name: &str, system: &str| crate::data::PartInfo {
            fma: fma.into(),
            name: Some(name.into()),
            system: system.into(),
            body: String::new(),
            parent: None,
            files: Vec::new(),
            min: [0.0; 3],
            max: [0.1; 3],
        };
        let parts = Parts::new(vec![
            part("A", "femur", "skeletal"),
            part("B", "pubic hair", "integumentary"),
            part("C", "hair of head", "integumentary"),
        ]);
        let mut layers = Layers::default();
        layers.set(System::Integumentary, true);
        for kind in [Kind::Find, Kind::Name] {
            let ids: Vec<String> = pool(kind, &parts, &Terms::default(), &layers, RegionView(None))
                .into_iter()
                .map(|i| i.id)
                .collect();
            assert_eq!(ids, ["A"]);
        }
    }

    /// Çalışma turu yalnız gösterilen bedenin zorlanılan yapılarını sayar; bilinen, silinmiş ve deri sayılmaz.
    #[test]
    fn practice_counts_only_weak_structures_of_this_body() {
        let part = |fma: &str, system: &str, body: &str| crate::data::PartInfo {
            fma: fma.into(),
            name: Some(fma.into()),
            system: system.into(),
            body: body.into(),
            parent: None,
            files: Vec::new(),
            min: [0.0; 3],
            max: [0.1; 3],
        };
        let parts = Parts::new(vec![
            part("A", "muscular", "male"),
            part("B", "skeletal", "male"),
            part("F", "skeletal", "female"),
            part("S", "integumentary", "male"),
        ]);
        let mut study = Study::default();
        for id in ["A", "B", "F", "S", "yok"] {
            study.0.answered(id, false);
        }
        study.0.answered("B", true);
        study.0.answered("B", true);
        let weak: Vec<_> = struggling(&study, &parts, Body::Male, RegionView(None)).collect();
        assert_eq!(weak, [("A", System::Muscular)]);
        // Adından başta sayılan "B" kemiğinin yanında; bölge dışında kalınca sorulmaz.
        let leg = RegionView(Some(anatomy_core::region::Region::Leg));
        assert_eq!(struggling(&study, &parts, Body::Male, leg).count(), 0);
    }

    /// Gerçek varlıklarla her bedenin her sisteminde tur kurulur mu, örnek sorular yazdırılır:
    /// `cargo test -p rustanatomy -- --ignored --nocapture gercek`.
    #[test]
    #[ignore]
    fn gercek_veriyle_soru_uretilir() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/parts.json");
        let bytes = std::fs::read(path).unwrap();
        let list: Vec<crate::data::PartInfo> = serde_json::from_slice(&bytes).unwrap();
        let names: std::collections::HashMap<String, String> = list
            .iter()
            .map(|p| (p.fma.clone(), p.name.clone().unwrap()))
            .collect();
        for body in Body::ALL {
            for system in System::ALL {
                let items: Vec<Item> = list
                    .iter()
                    .filter(|p| p.body() == body && p.system == system.file_stem())
                    .map(|p| Item {
                        id: p.fma.clone(),
                        name: names[&p.fma].clone(),
                        system,
                        parent: p.parent.clone(),
                        center: ((Vec3::from(p.min) + Vec3::from(p.max)) / 2.0).to_array(),
                    })
                    .collect();
                let total = items.len();
                let Some(mut round) = Round::new(Kind::Name, items, 1) else {
                    println!("{body:?} {system:?}: {total} yapı, tur kurulamadı");
                    continue;
                };
                println!("{body:?} {system:?}: {total} yapı");
                let mut asked = 0;
                while round.candidate().is_some() {
                    round.ask();
                    let Some(q) = round.question() else { continue };
                    assert_eq!(q.options.len(), OPTIONS);
                    if asked < 3 {
                        let o: Vec<_> = q.options.iter().map(|o| names[o].as_str()).collect();
                        println!("  {} <- {o:?}", names[&q.target]);
                    }
                    asked += 1;
                    round.skip();
                }
                println!("  soru: {asked}/{}", round.length());
            }
        }
    }
}
