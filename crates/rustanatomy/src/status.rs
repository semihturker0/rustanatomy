//! "Proje durumu" penceresi: sürümde neyin bittiği, neyin eksik ya da kusurlu olduğu. Eksikler saklanmaz: öğrenci de
//! danışman da modele ne kadar güveneceğini bilmeli. Sayılar yüklenen veriden gelir; iş bittikçe satırlar güncellenir.

use crate::data::Parts;
use crate::text::{self, Text};
use anatomy_core::{Body, Lang, System};
use bevy_egui::egui;

const DONE: egui::Color32 = egui::Color32::from_rgb(110, 200, 120);
const PARTIAL: egui::Color32 = egui::Color32::from_rgb(230, 180, 80);
const TODO: egui::Color32 = egui::Color32::from_rgb(150, 170, 200);

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Veriden sayılanlar.
#[derive(Debug, Default, PartialEq, Eq)]
struct Numbers {
    male: usize,
    female: usize,
    female_muscles: usize,
    /// Kadın bedende erkekten uyarlanan kaslar.
    adapted_muscles: usize,
}

impl Numbers {
    fn of(parts: &Parts) -> Numbers {
        let mut n = Numbers::default();
        for p in parts.values() {
            match p.body() {
                Body::Male => n.male += 1,
                Body::Female => {
                    n.female += 1;
                    if System::from_stem(&p.system) == Some(System::Muscular) {
                        n.female_muscles += 1;
                        n.adapted_muscles += usize::from(p.fma.starts_with("MALE:"));
                    }
                }
            }
        }
        n
    }

    /// Metindeki yer tutucuları doldurur.
    fn fill(&self, text: &str) -> String {
        text.replace("{male}", &self.male.to_string())
            .replace("{female}", &self.female.to_string())
            .replace("{muscles}", &self.female_muscles.to_string())
            .replace("{adapted}", &self.adapted_muscles.to_string())
    }
}

const SECTIONS: [(Text, egui::Color32, &[Text]); 3] = [
    (
        text::STATUS_DONE,
        DONE,
        &[
            text::DONE_BODIES,
            text::DONE_EXPLORE,
            text::DONE_QUIZ,
            text::DONE_PROGRESS,
            text::DONE_SKIN,
        ],
    ),
    (
        text::STATUS_PARTIAL,
        PARTIAL,
        &[
            text::PARTIAL_BONE,
            text::PARTIAL_ADAPTED,
            text::PARTIAL_MOUTH,
            text::PARTIAL_MISSING,
            text::PARTIAL_ORGANS,
            text::PARTIAL_REGION,
            text::PARTIAL_NAMES,
            text::PARTIAL_DEVICES,
        ],
    ),
    (
        text::STATUS_TODO,
        TODO,
        &[text::TODO_EXPERT, text::TODO_FEMALE, text::TODO_PLATFORMS],
    ),
];

/// Ortada, ekrana sığan pencere. `open` kapatma düğmesiyle `false` olur.
pub fn window(ctx: &egui::Context, open: &mut bool, parts: &Parts, lang: Lang) {
    if !*open {
        return;
    }
    let numbers = Numbers::of(parts);
    let screen = ctx.content_rect();
    egui::Window::new(format!("{} · {VERSION} alpha", text::STATUS.get(lang)))
        .id(egui::Id::new("status"))
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .default_width(520.0_f32.min(screen.width() - 32.0))
        .default_height(screen.height())
        .open(open)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .max_height((screen.height() - 90.0).max(80.0))
                .show(ui, |ui| {
                    ui.label(text::STATUS_INTRO.get(lang));
                    for (title, color, lines) in SECTIONS {
                        ui.separator();
                        ui.label(
                            egui::RichText::new(format!("{} ({})", title.get(lang), lines.len()))
                                .color(color)
                                .size(17.0)
                                .strong(),
                        );
                        for line in lines {
                            ui.label(format!("•  {}", numbers.fill(line.get(lang))));
                        }
                    }
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_come_from_the_data_and_leave_no_placeholder() {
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
        let n = Numbers::of(&Parts::new(vec![
            part("A", "muscular", "male"),
            part("MALE:A", "muscular", "female"),
            part("VHF:B", "muscular", "female"),
            part("MALE:C", "skeletal", "female"),
        ]));
        assert_eq!(
            n,
            Numbers {
                male: 1,
                female: 3,
                female_muscles: 2,
                adapted_muscles: 1
            }
        );
        for (_, _, lines) in SECTIONS {
            for line in lines {
                for lang in Lang::ALL {
                    assert!(!n.fill(line.get(lang)).contains(['{', '}']));
                }
            }
        }
    }
}
