//! Orbit kamera: fare ve dokunmatik.
//!
//! - Fare: sol sürükle = döndür, sağ/orta sürükle = kaydır, tekerlek = yakınlaştır.
//! - Dokunmatik: tek parmak = döndür, iki parmak = sıkıştır (yakınlaştır) + kaydır.
//!
//! Yakınlaşma imlecin (ya da iki parmağın ortasının) altındaki yüzeye doğrudur: o nokta ekranda yerinde
//! kalır ve kamera yüzeyin içinden geçmez. Uzaklaşırken hedef adım adım bedenin ortasına döner; bir
//! ayrıntıya girip çıkınca beden ekranın dışında kalmaz.
//!
//! egui işaretçiyi kullanırken (panel üstünde) kamera girişi yok sayılır.
//!
//! Neden kendimiz: bevy 0.20'nin `pan_orbit_camera`'sı ayrı bir giriş eklentisi istiyor ve
//! dokunmatik desteklemiyor; hedef cihazların çoğu telefon.

use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::input::touch::Touches;
use bevy::picking::pointer::{PointerId, PointerInteraction};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::input::EguiWantsInput;
use std::f32::consts::{PI, TAU};

const ORBIT_SPEED: f32 = 0.006; // radyan / piksel
/// Tekerleğin bir dişi mesafeyi e^-0,16 (yaklaşık %15) değiştirir; ileri ve geri birbirini tam götürür.
const WHEEL_LINE: f32 = 0.16;
/// Tarayıcı ve dokunmatik yüzey piksel verir (bir diş genelde 100 piksel).
const WHEEL_PIXEL: f32 = 0.0016;
/// Bir karede en çok bu kadar (doğal logaritma): hızlı kaydırma kamerayı fırlatmasın.
const MAX_ZOOM_STEP: f32 = 0.7;
const MIN_DISTANCE: f32 = 0.015;
const MAX_DISTANCE: f32 = 8.0;
const MAX_PITCH: f32 = 1.5;
/// Odaklanan yapının çevresinde bırakılan boşluk.
const FOCUS_MARGIN: f32 = 1.25;
/// Bütün beden gösterilirken üstte ve altta kalan boşluk.
const BODY_MARGIN: f32 = 1.12;
/// Yakın kesme düzlemi mesafenin bu kadarı: küçük yapıya yaklaşınca yapı kesilip kaybolmaz.
const NEAR_RATIO: f32 = 0.05;
const NEAR_RANGE: (f32, f32) = (0.0005, 0.1);
/// Yumuşatmanın zaman sabiti (saniye).
const SMOOTH_TIME: f32 = 0.06;

/// Kameranın nereden baktığı. Açılar radyan, mesafe metre.
#[derive(Clone, Copy, Debug, PartialEq)]
struct View {
    target: Vec3,
    yaw: f32,
    pitch: f32,
    distance: f32,
}

impl View {
    fn rotation(&self) -> Quat {
        Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0)
    }

    fn transform(&self) -> Transform {
        let rot = self.rotation();
        Transform::from_translation(self.target + rot * Vec3::Z * self.distance).with_rotation(rot)
    }

    /// `goal`e `t` (0..1) kadar yaklaş. Mesafe oransal, açı kısa yoldan gider.
    fn approach(&self, goal: &View, t: f32) -> View {
        View {
            target: self.target.lerp(goal.target, t),
            yaw: self.yaw + wrap(goal.yaw - self.yaw) * t,
            pitch: self.pitch + (goal.pitch - self.pitch) * t,
            distance: self.distance * (goal.distance / self.distance).powf(t),
        }
    }

    /// Gözle ayırt edilemeyecek kadar yakın mı?
    fn close_to(&self, goal: &View) -> bool {
        self.target.distance(goal.target) < goal.distance * 5e-4
            && wrap(goal.yaw - self.yaw).abs() < 5e-4
            && (goal.pitch - self.pitch).abs() < 5e-4
            && (self.distance / goal.distance - 1.0).abs() < 5e-4
    }
}

/// Açıyı -π..π aralığına getirir.
fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

/// Hedef noktanın etrafında dönen kamera. Alanlar varılacak yerdir; ekrandaki görünüm yumuşakça izler.
#[derive(Component)]
pub struct OrbitCamera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    /// Uzaklaşınca dönülen yer: bedenin ortası ve bütün bedeni gösteren mesafe.
    home: (Vec3, f32),
    /// Görüş açısının yarısı (yatay, dikey), radyan; pencere değişince güncellenir.
    half_fov: Vec2,
    /// Ekrandaki görünüm; ilk karede doğrudan hedefe oturur.
    shown: Option<View>,
    /// Kameraya en son yazılan görünüm. Sürükleme `shown` ile hedefi birlikte değiştirir; ikisinin eşit
    /// olması kameranın yerinde olduğu anlamına gelmez.
    drawn: Option<View>,
}

impl OrbitCamera {
    pub fn new(target: Vec3, distance: f32) -> Self {
        OrbitCamera {
            target,
            yaw: 0.0,
            pitch: 0.0,
            distance,
            home: (target, distance),
            half_fov: Vec2::splat(PI / 8.0),
            shown: None,
            drawn: None,
        }
    }

    /// Sınır kutusunu (glTF koordinatları, metre) ekranı rahat dolduracak şekilde ortala.
    /// Kutuyu saran küreye göre: hangi açıdan bakılırsa bakılsın yapı ekrana sığar.
    pub fn focus(&mut self, min: Vec3, max: Vec3) {
        let radius = (max - min).length() / 2.0;
        self.target = (min + max) / 2.0;
        self.distance = (radius * FOCUS_MARGIN / self.half_fov.min_element().sin())
            .clamp(MIN_DISTANCE, MAX_DISTANCE);
    }

    /// Bütün bedeni önden göster; uzaklaşınca da buraya dönülür. Dar (telefon) ekranda genişliğe sığar.
    pub fn show_body(&mut self, min: Vec3, max: Vec3) {
        let half = (max - min) / 2.0;
        let fit = (half.y / self.half_fov.y.tan()).max(half.x / self.half_fov.x.tan());
        self.home = (
            (min + max) / 2.0,
            (fit * BODY_MARGIN + half.z).clamp(MIN_DISTANCE, MAX_DISTANCE),
        );
        self.go_home();
    }

    pub fn go_home(&mut self) {
        (self.target, self.distance) = self.home;
        self.look_from(0.0, 0.0);
    }

    /// Hedef ve mesafe aynı kalır, yalnız bakış yönü değişir.
    pub fn look_from(&mut self, yaw: f32, pitch: f32) {
        self.yaw = yaw;
        self.pitch = pitch;
    }

    fn goal(&self) -> View {
        View {
            target: self.target,
            yaw: self.yaw,
            pitch: self.pitch,
            distance: self.distance,
        }
    }

    fn view(&self) -> View {
        self.shown.unwrap_or_else(|| self.goal())
    }

    /// Kamera henüz hedefinde değil mi?
    pub fn moving(&self) -> bool {
        self.drawn != Some(self.goal())
    }

    fn orbit(&mut self, pixels: Vec2) {
        let yaw = -pixels.x * ORBIT_SPEED;
        let pitch = -pixels.y * ORBIT_SPEED;
        self.yaw = wrap(self.yaw + yaw);
        self.pitch = (self.pitch + pitch).clamp(-MAX_PITCH, MAX_PITCH);
        // Sürükleme gecikmesiz izlenir; yumuşatma yalnız tekerlek ve odaklama için.
        if let Some(v) = &mut self.shown {
            v.yaw = wrap(v.yaw + yaw);
            v.pitch = (v.pitch + pitch).clamp(-MAX_PITCH, MAX_PITCH);
        }
    }

    /// `height`: görüntü alanının piksel yüksekliği. Hedef düzlemindeki nokta imleci birebir izler.
    fn pan(&mut self, pixels: Vec2, height: f32, fov: f32) {
        let view = self.view();
        let per_pixel = 2.0 * view.distance * (fov / 2.0).tan() / height.max(1.0);
        let delta = view.rotation() * Vec3::new(-pixels.x, pixels.y, 0.0) * per_pixel;
        let before = self.target;
        self.target = self.limit(self.target + delta);
        if let Some(v) = &mut self.shown {
            v.target += self.target - before;
        }
    }

    /// Mesafeyi `factor` ile çarp (<1 yaklaş). `anchor`: imlecin altındaki dünya noktası; yaklaşırken
    /// ekranda yerinde kalır.
    fn zoom(&mut self, factor: f32, anchor: Option<Vec3>) {
        let before = self.distance;
        self.distance = (before * factor).clamp(MIN_DISTANCE, MAX_DISTANCE);
        let done = self.distance / before; // sınıra gelindiyse istenenden az
        if done < 1.0 {
            if let Some(p) = anchor {
                self.target = self.limit(p + (self.target - p) * done);
            }
        } else if done > 1.0 {
            let (home, far) = self.home;
            let t = if before >= far {
                1.0
            } else {
                ((self.distance - before) / (far - before)).min(1.0)
            };
            self.target = self.target.lerp(home, t);
        }
    }

    /// Hedef bedenden uzağa kaçmasın (beden ekrandan kaybolup bulunamıyordu).
    fn limit(&self, target: Vec3) -> Vec3 {
        let (home, far) = self.home;
        home + (target - home).clamp_length_max(far * 0.6)
    }
}

/// Son basıştan beri işaretçinin kat ettiği yol (piksel). Seçim, sürüklemeyi tıklama saymasın diye bakar.
#[derive(Resource, Default)]
pub struct DragDistance(pub f32);

pub struct OrbitCameraPlugin;

impl Plugin for OrbitCameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DragDistance>()
            .add_systems(
                Update,
                (track_drag, orbit_input.run_if(pointer_free)).chain(),
            )
            // Quiz kamerayı Update'te değiştirir; görünüm ondan sonra uygulanır.
            .add_systems(PostUpdate, apply_view.before(TransformSystems::Propagate));
    }
}

#[allow(clippy::too_many_arguments)]
fn orbit_input(
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    buttons: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    windows: Query<&Window, With<PrimaryWindow>>,
    pointers: Query<(&PointerId, &PointerInteraction)>,
    mut cams: Query<(&mut OrbitCamera, &Camera, &GlobalTransform, &Projection)>,
    // İki parmak basıldığı andaki yüzey derinliği; hareket boyunca aynı kalır.
    mut pinch_depth: Local<Option<f32>>,
) {
    let Ok((mut cam, camera, transform, projection)) = cams.single_mut() else {
        return;
    };
    let height = camera.logical_viewport_size().map_or(1.0, |s| s.y);
    let fov = match projection {
        Projection::Perspective(p) => p.fov,
        _ => PI / 4.0,
    };
    let forward = *transform.forward();
    let depth_of = |p: Vec3| (p - transform.translation()).dot(forward);
    // İşaretçinin altındaki yüzeyin derinliği (seçim sistemi bu karede ışın yolladıysa).
    let surface = |want: &dyn Fn(&PointerId) -> bool| {
        pointers
            .iter()
            .filter(|(id, _)| want(id))
            .filter_map(|(_, hits)| hits.get_nearest_hit()?.1.position)
            .map(depth_of)
            .min_by(f32::total_cmp)
    };
    // Ekran noktasının `depth` derinliğindeki karşılığı; yüzey yoksa hedef düzleminde.
    let point = |cursor: Vec2, depth: Option<f32>, distance: f32| {
        let ray = camera.viewport_to_world(transform, cursor).ok()?;
        let along = ray.direction.dot(forward);
        (along > 1e-3).then(|| ray.get_point(depth.unwrap_or(distance) / along))
    };

    // `cams`tan alınan bileşen yalnız gerçekten girdi varken değişmiş sayılır.
    // Fare
    if motion.delta != Vec2::ZERO {
        if buttons.pressed(MouseButton::Left) {
            cam.orbit(motion.delta);
        } else if buttons.pressed(MouseButton::Right) || buttons.pressed(MouseButton::Middle) {
            cam.pan(motion.delta, height, fov);
        }
    }
    if scroll.delta.y != 0.0 {
        let wheel = match scroll.unit {
            MouseScrollUnit::Line => scroll.delta.y * WHEEL_LINE,
            MouseScrollUnit::Pixel => scroll.delta.y * WHEEL_PIXEL,
        };
        let anchor = windows
            .single()
            .ok()
            .and_then(Window::cursor_position)
            .and_then(|c| {
                point(
                    c,
                    surface(&|id| *id == PointerId::Mouse),
                    cam.view().distance,
                )
            });
        cam.zoom((-wheel.clamp(-MAX_ZOOM_STEP, MAX_ZOOM_STEP)).exp(), anchor);
    }

    // Dokunmatik
    let fingers: Vec<_> = touches.iter().collect();
    match fingers.as_slice() {
        [t] if t.delta() != Vec2::ZERO => cam.orbit(t.delta()),
        [a, b] => {
            if touches.iter_just_pressed().next().is_some() {
                *pinch_depth = surface(&|id| id.is_touch());
            }
            let before = a.previous_position().distance(b.previous_position());
            let after = a.position().distance(b.position());
            if before > 1.0 && after > 1.0 && before != after {
                let middle = (a.position() + b.position()) / 2.0;
                let anchor = point(middle, *pinch_depth, cam.view().distance);
                let old = cam.distance;
                cam.zoom(before / after, anchor);
                // Yüzey de aynı oranda yaklaştı.
                let done = cam.distance / old;
                *pinch_depth = pinch_depth.map(|d| d * done);
                // Parmak hareketi gecikmesiz izlenir.
                let goal = cam.goal();
                cam.shown = Some(goal);
            }
            let slide = (a.delta() + b.delta()) / 2.0;
            if slide != Vec2::ZERO {
                cam.pan(slide, height, fov);
            }
        }
        _ => {}
    }
}

/// Görünümü hedefe yaklaştırır, kamerayı ve yakın kesme düzlemini ayarlar.
fn apply_view(
    time: Res<Time<Real>>,
    mut cams: Query<(&mut OrbitCamera, &mut Transform, &mut Projection)>,
) {
    for (mut cam, mut transform, mut projection) in &mut cams {
        if let Projection::Perspective(p) = &*projection {
            let half = p.fov / 2.0;
            let half = Vec2::new((half.tan() * p.aspect_ratio).atan(), half);
            if half.x > 0.0 && half.distance(cam.half_fov) > 1e-4 {
                cam.half_fov = half;
            }
        }
        if !cam.moving() {
            continue;
        }
        let goal = cam.goal();
        // Uzun duraklamadan sonraki ilk kare yumuşatmayı bir anda bitirmesin.
        let dt = time.delta_secs().min(1.0 / 20.0);
        let next = match cam.shown {
            None => goal,
            Some(v) => {
                let n = v.approach(&goal, 1.0 - (-dt / SMOOTH_TIME).exp());
                if n.close_to(&goal) {
                    goal
                } else {
                    n
                }
            }
        };
        cam.shown = Some(next);
        cam.drawn = Some(next);
        *transform = next.transform();
        let near = (next.distance * NEAR_RATIO).clamp(NEAR_RANGE.0, NEAR_RANGE.1);
        if let Projection::Perspective(p) = &mut *projection {
            p.near = near;
            p.near_clip_plane.w = -near;
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: Vec3 = Vec3::new(0.0, 0.85, 0.1);

    fn cam() -> OrbitCamera {
        OrbitCamera::new(HOME, 2.4)
    }

    /// Dünya noktasının kameradaki yönü (derinliğe bölünmüş x, y): ekrandaki yeri.
    fn on_screen(cam: &OrbitCamera, p: Vec3) -> Vec2 {
        let v = cam
            .goal()
            .transform()
            .to_matrix()
            .inverse()
            .transform_point3(p);
        v.truncate() / -v.z
    }

    #[test]
    fn focused_structure_is_never_clipped() {
        // 1 mm'den bütün bedene kadar: kutunun hiçbir köşesi yakın kesme düzleminin önünde kalmaz.
        for size in [0.001, 0.005, 0.02, 0.032, 0.1, 0.5, 1.7] {
            let mut c = cam();
            let half = Vec3::splat(size / 2.0);
            c.focus(HOME - half, HOME + half);
            let near = (c.distance * NEAR_RATIO).clamp(NEAR_RANGE.0, NEAR_RANGE.1);
            assert!(c.distance - half.length() > near, "{size} m kesiliyor");
        }
    }

    #[test]
    fn zoom_keeps_point_under_cursor() {
        let mut c = cam();
        c.orbit(Vec2::new(120.0, -40.0));
        let p = Vec3::new(0.2, 1.1, 0.15);
        let before = on_screen(&c, p);
        for _ in 0..10 {
            c.zoom(0.85, Some(p));
            assert!(on_screen(&c, p).distance(before) < 1e-3);
        }
    }

    #[test]
    fn zoom_in_does_not_pass_through_surface() {
        let mut c = cam();
        let p = HOME + Vec3::new(0.05, 0.3, 0.12);
        for _ in 0..200 {
            c.zoom(0.8, Some(p));
        }
        let v = c
            .goal()
            .transform()
            .to_matrix()
            .inverse()
            .transform_point3(p);
        assert!(v.z < 0.0, "yüzey kameranın arkasında kaldı");
        assert_eq!(c.distance, MIN_DISTANCE);
    }

    #[test]
    fn zooming_out_brings_the_body_back() {
        let mut c = cam();
        let hand = Vec3::new(0.45, 0.75, 0.1);
        for _ in 0..25 {
            c.zoom(0.85, Some(hand));
        }
        assert!(c.target.distance(hand) < 0.05);
        // İlk adımlarda bakılan yer ekranda kalır, bütün beden görününce ortaya dönülmüş olur.
        let before = on_screen(&c, hand);
        c.zoom(1.0 / 0.85, None);
        assert!(on_screen(&c, hand).distance(before) < 0.06);
        while c.distance < 2.4 {
            c.zoom(1.0 / 0.85, None);
        }
        assert!(c.target.distance(HOME) < 1e-3);
    }

    #[test]
    fn pan_cannot_lose_the_body() {
        let mut c = cam();
        for _ in 0..500 {
            c.pan(Vec2::new(80.0, 0.0), 800.0, PI / 4.0);
        }
        assert!(c.target.distance(HOME) <= 2.4 * 0.6 + 1e-3);
    }

    /// Sürükleme gerçekten kamerayı oynatmalı (döndürme ve kaydırma bir ara hiç çalışmıyordu).
    #[test]
    fn dragging_moves_the_camera() {
        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .add_systems(Update, apply_view);
        let id = app
            .world_mut()
            .spawn((cam(), Transform::default(), Projection::default()))
            .id();
        app.update();
        let at = |app: &App| *app.world().get::<Transform>(id).unwrap();
        let drags: [fn(&mut OrbitCamera); 2] = [
            |c| c.orbit(Vec2::new(100.0, 0.0)),
            |c| c.pan(Vec2::new(100.0, 0.0), 800.0, PI / 4.0),
        ];
        for drag in drags {
            let before = at(&app);
            drag(&mut app.world_mut().get_mut::<OrbitCamera>(id).unwrap());
            assert!(app.world().get::<OrbitCamera>(id).unwrap().moving());
            app.update();
            assert!(at(&app).translation.distance(before.translation) > 0.05);
            assert!(!app.world().get::<OrbitCamera>(id).unwrap().moving());
        }
    }

    #[test]
    fn smoothing_reaches_goal_by_the_short_way() {
        let goal = View {
            target: HOME,
            yaw: -3.0,
            pitch: 0.2,
            distance: 0.05,
        };
        let mut v = View {
            target: Vec3::ZERO,
            yaw: 3.0,
            pitch: 0.0,
            distance: 2.4,
        };
        let first = v.approach(&goal, 0.2);
        assert!(first.yaw > 3.0, "uzun yoldan dönüyor");
        for _ in 0..60 {
            v = v.approach(&goal, 0.2);
        }
        assert!(v.close_to(&goal));
    }
}
