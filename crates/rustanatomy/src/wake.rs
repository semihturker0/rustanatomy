//! Yalnız gerektiğinde çizim: girdi, kamera hareketi, yükleme ya da görünüm değişikliği yokken uygulama
//! uyur (işlemci, ekran kartı ve pil boşa harcanmaz).
//!
//! Pencere olayları (fare, dokunma, tuş) Bevy'yi kendiliğinden uyandırır. Olaysız süren işler için
//! `keep_awake` bir sonraki kareyi ister.

use crate::camera::OrbitCamera;
use crate::data;
use crate::font;
use crate::hair::HairView;
use crate::layers::Layers;
use crate::picking::{Hidden, RegionView, Selection, SkinXRay, ViewMode};
use crate::quiz::Quiz;
use bevy::prelude::*;
use bevy::window::RequestRedraw;
use bevy::winit::{UpdateMode, WinitSettings};
use std::time::Duration;

/// Son değişiklikten sonra çizim bu kadar sürer: materyal ve görünürlük işlensin, çizim hatları derlensin.
/// Yavaş cihazda süre birkaç karede dolar, hızlıda birkaç kare yetmez: ikisi de aranır.
const SETTLE_FRAMES: u32 = 4;
const SETTLE_TIME: f32 = 0.5;
/// Hiç olay yokken en geç bu arada bir kare (kaçan bir değişiklik ekranda takılı kalmasın).
const IDLE: Duration = Duration::from_secs(1);

pub struct WakePlugin;

impl Plugin for WakePlugin {
    fn build(&self, app: &mut App) {
        // Pencere dışındaki fare hareketi uyandırmaz.
        app.insert_resource(WinitSettings {
            focused_mode: UpdateMode::reactive_low_power(IDLE),
            unfocused_mode: UpdateMode::reactive_low_power(IDLE),
        })
        .add_systems(Last, keep_awake);
    }
}

#[allow(clippy::too_many_arguments)]
fn keep_awake(
    pending_data: Option<Res<data::Pending>>,
    pending_font: Option<Res<font::PendingFont>>,
    layers: Res<Layers>,
    assets: Res<AssetServer>,
    cams: Query<Ref<OrbitCamera>>,
    quiz: Res<Quiz>,
    selection: Res<Selection>,
    mode: Res<ViewMode>,
    skin: Res<SkinXRay>,
    hidden: Res<Hidden>,
    hair: Res<HairView>,
    region: Res<RegionView>,
    time: Res<Time<Real>>,
    mut settle: Local<Settle>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    let busy = pending_data.is_some()
        || pending_font.is_some()
        || layers.loading(&assets)
        // Değişti: tuşla uçarken her kare yeni bir yer demek, kamera hedefinde görünse de sürmeli.
        || cams.iter().any(|c| c.moving() || c.is_changed())
        || quiz.busy()
        || layers.is_changed()
        || selection.is_changed()
        || mode.is_changed()
        || skin.is_changed()
        || hidden.is_changed()
        || hair.is_changed()
        || region.is_changed();
    if settle.next(busy, time.delta_secs()) {
        redraw.write(RequestRedraw);
    }
}

/// Son değişiklikten beri geçen kare ve süre.
#[derive(Default)]
struct Settle {
    frames: u32,
    time: f32,
}

impl Settle {
    /// Bir kare daha çizilsin mi?
    fn next(&mut self, busy: bool, dt: f32) -> bool {
        if busy {
            *self = Settle::default();
            return true;
        }
        self.frames = self.frames.saturating_add(1);
        self.time += dt;
        self.frames < SETTLE_FRAMES || self.time < SETTLE_TIME
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames_until_sleep(dt: f32) -> u32 {
        let mut s = Settle::default();
        assert!(s.next(true, dt));
        (1..1000).find(|_| !s.next(false, dt)).unwrap()
    }

    #[test]
    fn sleeps_soon_on_fast_and_slow_devices() {
        assert!((29..=32).contains(&frames_until_sleep(1.0 / 60.0)));
        assert_eq!(frames_until_sleep(1.0), SETTLE_FRAMES);
    }
}
