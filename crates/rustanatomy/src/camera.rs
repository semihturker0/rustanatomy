//! Basit orbit kamera: fare ve dokunmatik.
//!
//! - Fare: sol sürükle = döndür, sağ sürükle = kaydır, tekerlek = yakınlaştır.
//! - Dokunmatik: tek parmak = döndür, iki parmak = sıkıştır (yakınlaştır) + kaydır.
//!
//! egui işaretçiyi kullanırken (panel üstünde) kamera girişi yok sayılır.
//!
//! Neden kendimiz: bevy 0.20'nin `pan_orbit_camera`'sı ayrı bir giriş eklentisi istiyor ve
//! dokunmatik desteklemiyor; hedef cihazların çoğu telefon.

use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::input::touch::Touches;
use bevy::prelude::*;
use bevy_egui::input::EguiWantsInput;

/// Hedef noktanın etrafında dönen kamera. Açılar radyan, mesafe metre.
#[derive(Component)]
pub struct OrbitCamera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
}

impl OrbitCamera {
    /// Sınır kutusunu (glTF koordinatları, metre) ekranı rahat dolduracak şekilde ortala.
    pub fn focus(&mut self, min: Vec3, max: Vec3) {
        self.target = (min + max) / 2.0;
        self.distance = ((max - min).max_element() * 2.5).clamp(0.08, MAX_DISTANCE);
    }
}

const ORBIT_SPEED: f32 = 0.006; // radyan / piksel
const PAN_SPEED: f32 = 0.0012; // mesafe başına / piksel
const MIN_DISTANCE: f32 = 0.05;
const MAX_DISTANCE: f32 = 8.0;

/// Son basıştan beri işaretçinin kat ettiği yol (piksel). Seçim, sürüklemeyi tıklama saymasın diye bakar.
#[derive(Resource, Default)]
pub struct DragDistance(pub f32);

pub struct OrbitCameraPlugin;

impl Plugin for OrbitCameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DragDistance>().add_systems(
            Update,
            (
                track_drag,
                orbit_input.run_if(pointer_free),
                apply_transform,
            )
                .chain(),
        );
    }
}

fn orbit_input(
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    buttons: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    mut cams: Query<(&mut OrbitCamera, &Transform)>,
) {
    let Ok((mut cam, transform)) = cams.single_mut() else {
        return;
    };

    let mut orbit = Vec2::ZERO;
    let mut pan = Vec2::ZERO;
    let mut zoom = 1.0; // mesafe çarpanı

    // Fare
    if buttons.pressed(MouseButton::Left) {
        orbit += motion.delta;
    } else if buttons.pressed(MouseButton::Right) || buttons.pressed(MouseButton::Middle) {
        pan += motion.delta;
    }
    let wheel = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y * 0.1,
        MouseScrollUnit::Pixel => scroll.delta.y * 0.002,
    };
    zoom *= (1.0 - wheel).clamp(0.5, 1.5);

    // Dokunmatik
    let fingers: Vec<_> = touches.iter().collect();
    match fingers.as_slice() {
        [t] => orbit += t.delta(),
        [a, b] => {
            let before = a.previous_position().distance(b.previous_position());
            let after = a.position().distance(b.position());
            if before > 1.0 && after > 1.0 {
                zoom *= before / after;
            }
            pan += (a.delta() + b.delta()) / 2.0;
        }
        _ => {}
    }

    if orbit != Vec2::ZERO {
        cam.yaw -= orbit.x * ORBIT_SPEED;
        cam.pitch = (cam.pitch - orbit.y * ORBIT_SPEED).clamp(-1.5, 1.5);
    }
    if pan != Vec2::ZERO {
        let k = cam.distance * PAN_SPEED;
        let delta = (-transform.right() * pan.x + transform.up() * pan.y) * k;
        cam.target += delta;
    }
    cam.distance = (cam.distance * zoom).clamp(MIN_DISTANCE, MAX_DISTANCE);
}

fn apply_transform(mut cams: Query<(&OrbitCamera, &mut Transform), Changed<OrbitCamera>>) {
    for (cam, mut transform) in &mut cams {
        let rot = Quat::from_euler(EulerRot::YXZ, cam.yaw, cam.pitch, 0.0);
        *transform = Transform::from_translation(cam.target + rot * Vec3::Z * cam.distance)
            .looking_at(cam.target, Vec3::Y);
    }
}

fn track_drag(
    motion: Res<AccumulatedMouseMotion>,
    buttons: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    mut drag: ResMut<DragDistance>,
) {
    if buttons.get_just_pressed().next().is_some() || touches.iter_just_pressed().next().is_some() {
        drag.0 = 0.0;
    }
    if buttons.get_pressed().next().is_some() {
        drag.0 += motion.delta.length();
    }
    drag.0 += touches.iter().map(|t| t.delta().length()).sum::<f32>();
}

/// İşaretçi egui panelinde değil mi? egui yoksa (ekran görüntüsü modu) her zaman serbest.
fn pointer_free(egui: Option<Res<EguiWantsInput>>) -> bool {
    egui.is_none_or(|e| !e.wants_any_pointer_input())
}
