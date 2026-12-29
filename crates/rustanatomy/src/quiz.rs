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
use crate::picking::{ApplyView, Selection, ViewMode};
use anatomy_core::quiz::{options_lang, Item, Kind, Round, Score};
use anatomy_core::{Lang, System};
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

/// Seçim bilgisindekiyle aynı not (main.rs).
const NO_TRANSLATION: &str = "(bu dilde çeviri yok, İngilizce gösteriliyor)";

const GOOD: egui::Color32 = egui::Color32::from_rgb(110, 200, 120);
const BAD: egui::Color32 = egui::Color32::from_rgb(235, 110, 100);

enum Command {
    Start(Kind),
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
    },
    /// Açık sistemlerde sorulacak yeterli yapı yok.
    TooFew,
}

/// Tur başlamadan önceki görünüm; tur bitince geri konur.
struct SavedView {
    mode: ViewMode,
    skin_layer: bool,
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
}

impl Quiz {
    pub fn running(&self) -> bool {
        self.round.is_some()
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
        app.init_resource::<Quiz>().add_systems(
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

/// Gösterilen bedenin açık sistemlerindeki yapılar.
fn pool(kind: Kind, parts: &Parts, terms: &Terms, layers: &Layers) -> Vec<Item> {
    let mut items: Vec<Item> = parts
        .0
        .values()
        .filter(|p| p.body() == layers.body())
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
    time: Res<Time<Real>>,
    parts: Res<Parts>,
    terms: Res<Terms>,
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
        Some(Command::Start(kind)) => {
            let items = pool(kind, &parts, &terms, &layers);
            // Tohum: düğmeye basılan an (nanosaniye).
            let Some(round) = Round::new(kind, items, time.elapsed().as_nanos() as u64) else {
                quiz.outcome = Some(Outcome::TooFew);
                return;
            };
            quiz.round = Some(round);
            quiz.outcome = None;
            quiz.saved = Some(SavedView {
                mode: *mode,
                skin_layer: layers.is_visible(System::Integumentary),
            });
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
            if round.kind() == Kind::Find {
                if !correct {
                    *mode = ViewMode::XRay;
                    if let (Some(p), Ok(mut cam)) = (
                        target.as_ref().and_then(|t| parts.0.get(t)),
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
        });
    }
    if let Some(saved) = quiz.saved.take() {
        *mode = saved.mode;
        layers.set(System::Integumentary, saved.skin_layer);
    }
    selection.0 = None;
}

/// Soru yokken: karede bir aday denetler, uygunsa sorar; tur bittiyse kapatır.
#[allow(clippy::too_many_arguments)]
fn next_question(
    mut quiz: ResMut<Quiz>,
    parts: Res<Parts>,
    mut layers: ResMut<Layers>,
    mut selection: ResMut<Selection>,
    mut mode: ResMut<ViewMode>,
    mut cams: Query<&mut OrbitCamera>,
    named: Query<(Entity, &GltfMeshName, &Mesh3d, &GlobalTransform)>,
    meshes: Res<Assets<Mesh>>,
    mut ray_cast: MeshRayCast,
) {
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
                if let (Some(p), Ok(mut cam)) = (parts.0.get(&q.target), cams.single_mut()) {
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

/// Tur dışında: biten turun özeti ya da başlatma düğmeleri. `ready`: açık katmanlar yüklendi.
/// Özetteki bir yapıya tıklanırsa kimliğini döndürür (seç + odakla).
pub fn menu_ui(
    ui: &mut egui::Ui,
    quiz: &mut Quiz,
    terms: &Terms,
    lang: Lang,
    ready: bool,
) -> Option<String> {
    let tr = lang == Lang::Tr;
    let mut go_to = None;
    let mut close = false;
    match &quiz.outcome {
        None => {}
        Some(Outcome::TooFew) => {
            ui.label(if tr {
                "Açık sistemlerde yeterli yapı yok. \"Sistemler\"den bir sistem aç."
            } else {
                "Not enough structures in the open systems. Turn one on under \"Systems\"."
            });
            ui.separator();
        }
        Some(Outcome::Done { score, missed }) => {
            ui.strong(if tr { "Quiz bitti" } else { "Quiz finished" });
            score_ui(ui, *score, tr);
            if score.asked() == 0 {
                ui.small(if tr {
                    "Cevaplanan soru yok."
                } else {
                    "No questions answered."
                });
            }
            if !missed.is_empty() {
                ui.label(if tr {
                    "Yanlış bilinenler (görmek için tıkla):"
                } else {
                    "Missed (click to view):"
                });
                for id in missed {
                    if ui.selectable_label(false, terms.name(id, lang).0).clicked() {
                        go_to = Some(id.clone());
                    }
                }
            }
            close = ui
                .button(if tr { "Özeti kapat" } else { "Close summary" })
                .clicked();
            ui.separator();
        }
    }
    if close {
        quiz.outcome = None;
    }
    egui::CollapsingHeader::new("Quiz")
        .default_open(false)
        .show(ui, |ui| {
            ui.small(if tr {
                "Sorular açık sistemlerden gelir."
            } else {
                "Questions come from the open systems."
            });
            ui.add_enabled_ui(ready, |ui| {
                for (kind, label) in [
                    (
                        Kind::Find,
                        if tr {
                            "Adı verilen yapıyı bul"
                        } else {
                            "Find the named structure"
                        },
                    ),
                    (
                        Kind::Name,
                        if tr {
                            "İşaretli yapının adını seç"
                        } else {
                            "Name the marked structure"
                        },
                    ),
                ] {
                    if ui.button(label).clicked() {
                        quiz.command = Some(Command::Start(kind));
                    }
                }
            });
            if !ready {
                ui.small("yükleniyor…");
            }
        });
    go_to
}

fn score_ui(ui: &mut egui::Ui, score: Score, tr: bool) {
    ui.horizontal(|ui| {
        let (c, w, s) = if tr {
            ("Doğru", "Yanlış", "Geçilen")
        } else {
            ("Correct", "Wrong", "Skipped")
        };
        ui.colored_label(GOOD, format!("{c}: {}", score.correct));
        ui.colored_label(BAD, format!("{w}: {}", score.wrong));
        ui.label(format!("{s}: {}", score.skipped));
    });
}

/// Tur sırasında panelin içeriği.
pub fn round_ui(ui: &mut egui::Ui, quiz: &mut Quiz, terms: &Terms, lang: Lang) {
    let tr = lang == Lang::Tr;
    let Some(round) = &quiz.round else {
        return;
    };
    let mut command = None;
    let score = round.score();
    let question = round.question();
    let answered = question.is_some_and(|q| q.given.is_some());
    let number = (score.asked() + usize::from(!answered)).min(round.length());
    ui.strong(format!(
        "{} {number}/{}",
        if tr { "Soru" } else { "Question" },
        round.length()
    ));
    score_ui(ui, score, tr);
    ui.separator();

    match question {
        None => {
            ui.label(if tr {
                "Soru hazırlanıyor…"
            } else {
                "Preparing…"
            });
        }
        Some(q) => {
            match round.kind() {
                Kind::Find => {
                    ui.label(if tr {
                        "Modelde bul ve tıkla:"
                    } else {
                        "Find and click:"
                    });
                    let (name, missing) = terms.name(&q.target, lang);
                    ui.heading(name);
                    if missing {
                        ui.small(NO_TRANSLATION);
                    }
                    // Çeviri başka bir yapıyla aynı olabilir; İngilizce ad tekildir.
                    let en = terms.name(&q.target, Lang::En).0;
                    if en != name {
                        ui.small(en);
                    }
                }
                Kind::Name => {
                    ui.label(if tr {
                        "İşaretli yapının adı ne?"
                    } else {
                        "What is the marked structure?"
                    });
                    let shown = options_lang(&terms.0, &q.options, lang);
                    if shown != lang {
                        ui.small(NO_TRANSLATION);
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
                            .min_size(egui::vec2(ui.available_width(), 28.0));
                        if ui.add(button).clicked() && !answered {
                            command = Some(Command::Answer(id.clone()));
                        }
                    }
                }
            }
            if let Some(given) = &q.given {
                ui.separator();
                if *given == q.target {
                    ui.colored_label(GOOD, if tr { "Doğru!" } else { "Correct!" });
                } else {
                    ui.colored_label(BAD, if tr { "Yanlış." } else { "Wrong." });
                    if round.kind() == Kind::Find {
                        ui.label(format!(
                            "{} {}",
                            if tr {
                                "Tıkladığın:"
                            } else {
                                "You clicked:"
                            },
                            terms.name(given, lang).0
                        ));
                        ui.label(if tr {
                            "Doğru yapı modelde işaretlendi."
                        } else {
                            "The right structure is now marked."
                        });
                    }
                }
            }
        }
    }

    ui.separator();
    ui.horizontal(|ui| {
        if answered {
            let last = score.asked() >= round.length();
            let label = match (last, tr) {
                (true, true) => "Sonucu gör",
                (true, false) => "See result",
                (false, true) => "Sonraki",
                (false, false) => "Next",
            };
            if ui.button(label).clicked() {
                command = Some(Command::Next);
            }
        } else if ui
            .add_enabled(
                question.is_some(),
                egui::Button::new(if tr { "Geç" } else { "Skip" }),
            )
            .clicked()
        {
            command = Some(Command::Skip);
        }
        if ui.button(if tr { "Bitir" } else { "Finish" }).clicked() {
            command = Some(Command::Finish);
        }
    });
    if command.is_some() {
        quiz.command = command;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anatomy_core::quiz::OPTIONS;
    use anatomy_core::Body;

    /// Gerçek varlıklarla her bedenin her sisteminde tur kurulur mu, örnek sorular yazdırılır:
    /// `cargo test -p rustanatomy -- --ignored --nocapture gercek`.
    #[test]
    #[ignore]
    fn gercek_veriyle_soru_uretilir() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/parts.json");
        let bytes = std::fs::read(path).unwrap();
        let list: Vec<crate::data::PartInfo> = serde_json::from_slice(&bytes).unwrap();
        // `PartInfo` adı okumaz (uygulama adları terms.json'dan alır).
        let raw: Vec<serde_json::Value> = serde_json::from_slice(&bytes).unwrap();
        let names: std::collections::HashMap<String, String> = raw
            .iter()
            .map(|p| {
                let text = |k: &str| p[k].as_str().unwrap().to_owned();
                (text("fma"), text("name"))
            })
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
