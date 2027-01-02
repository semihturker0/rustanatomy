//! Orbit kamera: fare ve dokunmatik.
//!
//! - Fare: sol sürükle = döndür, sağ/orta sürükle = kaydır, tekerlek = yakınlaştır.
//! - Dokunmatik: tek parmak = döndür, iki parmak = sıkıştır (yakınlaştır) + kaydır.
//!
//! Yakınlaşma imlecin (ya da iki parmağın ortasının) altındaki yüzeye doğrudur: o nokta ekranda yerinde
//! kalır ve kamera yüzeyin içinden geçmez. Uzaklaşırken hedef adım adım bedenin ortasına döner; bir
//! ayrıntıya girip çıkınca beden ekranın dışında kalmaz.
//!
//! Serbest dolaşmada (`free`) sabit bir merkez yoktur: döndürme basılan yüzey noktasının çevresinde olur,
//! tekerlek imlecin gösterdiği yere ilerler (yüzeyden geçip bedenin içine girebilir), uzaklaşırken merkeze
//! çekilmez; W A S D ve Q E ile uçulur.
//!
//! egui işaretçiyi kullanırken (panel üstünde) kamera girişi yok sayılır.
//!
//! Neden kendimiz: bevy 0.20'nin `pan_orbit_camera`'sı ayrı bir giriş eklentisi istiyor ve
//! dokunmatik desteklemiyor; hedef cihazların çoğu telefon.

use crate::lens::{Lens, WHOLE};
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::input::touch::Touches;
use bevy::picking::backend::HitData;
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
/// Serbest dolaşma: yüzeye dayanınca tekerleğin her adımı kamerayı en az bu kadar ilerletir (metre).
const FREE_STEP: f32 = 0.01;
/// İmleç boşluktayken tekerlek, bakılan yere bundan fazla yaklaştırmaz (metre): beden kaybolmasın.
const VOID_NEAR: f32 = 0.35;
/// Uçuş hızı: saniyede, bakılan yere uzaklığın bu katı; uzaklık bu aralıkta sayılır (metre).
const FLY_SPEED: f32 = 0.8;
const FLY_RANGE: (f32, f32) = (0.12, 1.5);
const FLY_FAST: f32 = 3.0;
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

    fn eye(&self) -> Vec3 {
        self.target + self.rotation() * Vec3::Z * self.distance
    }

    /// Noktanın bakış yönündeki uzaklığı.
    fn depth(&self, p: Vec3) -> f32 {
        (p - self.eye()).dot(self.rotation() * Vec3::NEG_Z)
    }

    /// Görüntü değişmeden hedefi `depth` derinliğine al: hız ve kaydırma bakılan yüzeye göre olur.
    fn reseat(&mut self, depth: f32) {
        let depth = depth.clamp(MIN_DISTANCE, MAX_DISTANCE);
        self.target += self.rotation() * Vec3::NEG_Z * (depth - self.distance);
        self.distance = depth;
    }

    /// `pivot` çevresinde dön: pivot ekranda yerinde kalır.
    fn turn_around(&mut self, pivot: Vec3, yaw: f32, pitch: f32) {
        let before = self.rotation();
        self.yaw = wrap(self.yaw + yaw);
        self.pitch = (self.pitch + pitch).clamp(-MAX_PITCH, MAX_PITCH);
        self.target = pivot + self.rotation() * (before.inverse() * (self.target - pivot));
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
    /// Serbest dolaşma (dosya başına bakın).
    pub free: bool,
    /// Uzaklaşınca dönülen yer: bedenin ortası ve bütün bedeni gösteren mesafe.
    home: (Vec3, f32),
    /// Panelin örtmediği alan (pencerenin oranı): yapılar bunun ortasında gösterilir. Paneli çizen yazar.
    pub free_area: Rect,
    /// Boş alanın görüş açısının yarısı (yatay, dikey), radyan; pencere ya da alan değişince güncellenir.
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
            free: true,
            home: (target, distance),
            free_area: WHOLE,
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

    #[cfg(test)]
    pub fn goal_transform(&self) -> Transform {
        self.goal().transform()
    }

    #[cfg(test)]
    pub fn set_half_fov(&mut self, half: Vec2) {
        self.half_fov = half;
    }

    fn view(&self) -> View {
        self.shown.unwrap_or_else(|| self.goal())
    }

    fn set_goal(&mut self, v: View) {
        (self.target, self.yaw, self.pitch, self.distance) = (v.target, v.yaw, v.pitch, v.distance);
    }

    /// Hem varılacak yeri hem ekrandaki görünümü değiştir: hareket gecikmesiz izlenir.
    fn both(&mut self, f: impl Fn(&mut View)) {
        let mut goal = self.goal();
        f(&mut goal);
        self.set_goal(goal);
        if let Some(v) = &mut self.shown {
            f(v);
        }
    }

    /// Serbest dolaşmada sürükleme: `pivot` çevresinde dön.
    pub(crate) fn orbit_around(&mut self, pixels: Vec2, pivot: Vec3) {
        let (yaw, pitch) = (-pixels.x * ORBIT_SPEED, -pixels.y * ORBIT_SPEED);
        self.both(|v| v.turn_around(pivot, yaw, pitch));
    }

    /// Serbest dolaşmada tekerlek. `aim`: imlecin gösterdiği nokta (yüzey ya da boşluk). Adım ona uzaklıkla
    /// orantılıdır; yüzeye dayanınca küçük sabit adımla içinden geçilir. Uzaklaşma aynı doğru üzerinde geri gider.
    pub(crate) fn travel(&mut self, factor: f32, aim: Vec3) {
        // Kamera yolda olabilir: uzaklık varılacak yerden ölçülür.
        let mut goal = self.goal();
        let depth = goal.depth(aim);
        let way = (aim - goal.eye()).normalize_or(goal.rotation() * Vec3::NEG_Z);
        let near = depth <= MIN_DISTANCE / factor.min(1.0);
        goal.reseat(if near { MIN_DISTANCE } else { depth });
        if let Some(v) = &mut self.shown {
            v.reseat(v.depth(aim));
        }
        if near && factor < 1.0 {
            goal.target += way * FREE_STEP;
        } else {
            let done = (goal.distance * factor).min(MAX_DISTANCE) / goal.distance;
            // Dayanmışken geri çıkış da en az sabit adım kadar olsun.
            let back = ((goal.distance * (done - 1.0)).max(FREE_STEP)
                - goal.distance * (done - 1.0))
                * f32::from(u8::from(done > 1.0));
            goal.target = aim + (goal.target - aim) * done - way * back;
            goal.distance *= done;
        }
        goal.target = self.limit(goal.target);
        self.set_goal(goal);
    }

    /// Klavyeyle uçuş. `way`: kameraya göre yön (x sağ, y yukarı, -z ileri).
    fn fly(&mut self, way: Vec3, fast: bool, dt: f32) {
        let speed = FLY_SPEED
            * self.view().distance.clamp(FLY_RANGE.0, FLY_RANGE.1)
            * if fast { FLY_FAST } else { 1.0 };
        let step = self.view().rotation() * way.normalize_or_zero() * speed * dt;
        let step = self.limit(self.target + step) - self.target;
        self.both(|v| v.target += step);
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

    /// `height`: boş alanın piksel yüksekliği; `fov` onun içindir. Hedef düzlemindeki nokta imleci birebir izler.
    pub(crate) fn pan(&mut self, pixels: Vec2, height: f32, fov: f32) {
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
        let reach = if self.free { 1.5 } else { 0.6 };
        home + (target - home).clamp_length_max(far * reach)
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
                (
                    track_drag,
                    orbit_input.run_if(pointer_free),
                    fly_input.run_if(keyboard_free),
                )
                    .chain(),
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
    meshes: Query<(), With<Mesh3d>>,
    mut cams: Query<(&mut OrbitCamera, &Camera, &GlobalTransform, &Projection)>,
    // İki parmak basıldığı andaki yüzey derinliği; hareket boyunca aynı kalır.
    mut pinch_depth: Local<Option<f32>>,
    // Serbest dolaşmada basılan yüzey noktası; bırakılana kadar onun çevresinde dönülür.
    mut pivot: Local<Option<Vec3>>,
) {
    let Ok((mut cam, camera, transform, projection)) = cams.single_mut() else {
        return;
    };
    let (share, fov) =
        Lens::of(projection).map_or((1.0, PI / 4.0), |l| (l.free.height(), l.perspective.fov));
    let height = camera.logical_viewport_size().map_or(1.0, |s| s.y) * share;
    let forward = *transform.forward();
    let depth_of = |p: Vec3| (p - transform.translation()).dot(forward);
    // İşaretçinin altındaki yüzeyin derinliği (seçim sistemi bu karede ışın yolladıysa).
    let surface = |want: &dyn Fn(&PointerId) -> bool| {
        pointers
            .iter()
            .filter(|(id, _)| want(id))
            .filter_map(|(_, hits)| nearest_surface(hits, |e| meshes.contains(e)))
            .map(depth_of)
            .min_by(f32::total_cmp)
    };
    // Ekran noktasının `depth` derinliğindeki karşılığı; yüzey yoksa hedef düzleminde.
    let point = |cursor: Vec2, depth: Option<f32>, distance: f32| {
        let ray = camera.viewport_to_world(transform, cursor).ok()?;
        let along = ray.direction.dot(forward);
        (along > 1e-3).then(|| ray.get_point(depth.unwrap_or(distance) / along))
    };

    let cursor = windows.single().ok().and_then(Window::cursor_position);
    if buttons.just_pressed(MouseButton::Left) {
        let depth = surface(&|id| *id == PointerId::Mouse);
        *pivot = depth.and_then(|d| point(cursor?, Some(d), d));
    }
    if touches.iter_just_pressed().next().is_some() {
        let depth = surface(&|id| id.is_touch());
        let finger = touches.iter().next().map(|t| t.position());
        *pivot = depth.and_then(|d| point(finger?, Some(d), d));
    }

    // `cams`tan alınan bileşen yalnız gerçekten girdi varken değişmiş sayılır.
    // Fare
    if motion.delta != Vec2::ZERO {
        if buttons.pressed(MouseButton::Left) {
            turn(&mut cam, motion.delta, *pivot);
        } else if buttons.pressed(MouseButton::Right) || buttons.pressed(MouseButton::Middle) {
            cam.pan(motion.delta, height, fov);
        }
    }
    if scroll.delta.y != 0.0 {
        let wheel = match scroll.unit {
            MouseScrollUnit::Line => scroll.delta.y * WHEEL_LINE,
            MouseScrollUnit::Pixel => scroll.delta.y * WHEEL_PIXEL,
        };
        let factor = (-wheel.clamp(-MAX_ZOOM_STEP, MAX_ZOOM_STEP)).exp();
        let depth = surface(&|id| *id == PointerId::Mouse);
        let anchor = cursor.and_then(|c| point(c, depth, cam.view().distance));
        match anchor {
            Some(aim) if cam.free => {
                let factor = if depth.is_some() {
                    factor
                } else {
                    void_factor(factor, cam.distance)
                };
                cam.travel(factor, aim);
            }
            _ => cam.zoom(factor, anchor),
        }
    }

    // Dokunmatik
    let fingers: Vec<_> = touches.iter().collect();
    match fingers.as_slice() {
        [t] if t.delta() != Vec2::ZERO => turn(&mut cam, t.delta(), *pivot),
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
                match anchor {
                    Some(aim) if cam.free => cam.travel(before / after, aim),
                    _ => cam.zoom(before / after, anchor),
                }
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

/// İşaretçinin altındaki en yakın model noktası. Bevy pencerenin kendisini de isabet sayar ve yerini piksel olarak
/// verir; boşlukta o nokta dünyada sanılınca kamera metrelerce uzağa kaçıyordu.
fn nearest_surface(hits: &[(Entity, HitData)], is_mesh: impl Fn(Entity) -> bool) -> Option<Vec3> {
    hits.iter().find(|(e, _)| is_mesh(*e))?.1.position
}

/// Boşluğa doğru yakınlaşmada `VOID_NEAR`da durduran çarpan; uzaklaşma serbesttir.
fn void_factor(factor: f32, distance: f32) -> f32 {
    if factor < 1.0 {
        (VOID_NEAR / distance).clamp(factor, 1.0)
    } else {
        factor
    }
}

/// Boşluktan tutulduysa (`pivot` yok) bakılan yerin çevresinde dönülür.
fn turn(cam: &mut OrbitCamera, pixels: Vec2, pivot: Option<Vec3>) {
    if cam.free {
        let pivot = pivot.unwrap_or(cam.view().target);
        cam.orbit_around(pixels, pivot);
    } else {
        cam.orbit(pixels);
    }
}

fn fly_input(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time<Real>>,
    mut cams: Query<&mut OrbitCamera>,
) {
    let axis =
        |plus, minus| f32::from(i8::from(keys.pressed(plus)) - i8::from(keys.pressed(minus)));
    let way = Vec3::new(
        axis(KeyCode::KeyD, KeyCode::KeyA),
        axis(KeyCode::KeyE, KeyCode::KeyQ),
        axis(KeyCode::KeyS, KeyCode::KeyW),
    );
    // Kısayollar (Ctrl+A gibi) uçurmasın.
    if way == Vec3::ZERO || keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]) {
        return;
    }
    let fast = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    for mut cam in &mut cams {
        if cam.free {
            // Uykudan sonraki ilk kare sıçratmasın.
            cam.fly(way, fast, time.delta_secs().min(1.0 / 20.0));
        }
    }
}

/// Görünümü hedefe yaklaştırır, kamerayı ve yakın kesme düzlemini ayarlar.
fn apply_view(
    time: Res<Time<Real>>,
    mut cams: Query<(&mut OrbitCamera, &mut Transform, &mut Projection)>,
) {
    for (mut cam, mut transform, mut projection) in &mut cams {
        // Yalnız gerçekten değişince yazılır: her yazma izdüşümü değişmiş sayar.
        if Lens::of(&projection).is_some_and(|l| l.free != cam.free_area) {
            if let Some(l) = Lens::of_mut(&mut projection) {
                l.free = cam.free_area;
            }
        }
        if let Some(lens) = Lens::of(&projection) {
            let half = lens.half_fov();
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
        if let Some(l) = Lens::of_mut(&mut projection) {
            l.perspective.near = near;
            l.perspective.near_clip_plane.w = -near;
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

/// Klavye egui'de (arama kutusu) değil mi?
fn keyboard_free(egui: Option<Res<EguiWantsInput>>) -> bool {
    egui.is_none_or(|e| !e.wants_any_keyboard_input())
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: Vec3 = Vec3::new(0.0, 0.85, 0.1);

    fn cam() -> OrbitCamera {
        OrbitCamera {
            free: false,
            ..OrbitCamera::new(HOME, 2.4)
        }
    }

    fn free_cam() -> OrbitCamera {
        OrbitCamera::new(HOME, 2.4)
    }

    #[test]
    fn free_turning_keeps_the_held_point_in_place() {
        let mut c = free_cam();
        let hand = Vec3::new(0.45, 0.75, 0.1);
        let before = on_screen(&c, hand);
        for _ in 0..20 {
            c.orbit_around(Vec2::new(17.0, 6.0), hand);
            assert!(on_screen(&c, hand).distance(before) < 1e-3);
        }
        assert!(c.yaw.abs() > 1.0);
    }

    #[test]
    fn free_wheel_goes_to_the_cursor_and_back_the_same_way() {
        let mut c = free_cam();
        let hand = Vec3::new(0.45, 0.75, 0.1);
        let (start, before) = (c.goal().eye(), on_screen(&c, hand));
        for _ in 0..12 {
            c.travel(0.85, hand);
            assert!(on_screen(&c, hand).distance(before) < 1e-3);
        }
        assert!(c.goal().eye().distance(hand) < 0.5);
        // Uzaklaşırken bedenin ortasına çekilmez, geldiği yere döner.
        for _ in 0..12 {
            c.travel(1.0 / 0.85, hand);
        }
        assert!(c.goal().eye().distance(start) < 0.02);
    }

    #[test]
    fn free_wheel_passes_through_a_surface() {
        let mut c = free_cam();
        let skin = HOME + Vec3::new(0.0, 0.0, 0.12);
        // Yüzey önündeyken hep o gösterilir; geçilince arkadaki kemik.
        let bone = HOME;
        for _ in 0..80 {
            let aim = if c.goal().depth(skin) > 0.0 {
                skin
            } else {
                bone
            };
            c.travel(0.85, aim);
        }
        assert!(c.goal().depth(skin) < 0.0, "yüzeyde takıldı");
    }

    #[test]
    fn wheel_over_empty_space_does_not_lose_the_body() {
        let mut c = free_cam();
        let gap = Vec3::new(0.3, 0.6, 0.1); // parmak arası gibi: yüzey yok, beden düzleminde
        for _ in 0..50 {
            let f = void_factor(0.85, c.distance);
            c.travel(f, gap);
        }
        assert!((c.distance - VOID_NEAR).abs() < 0.01, "{}", c.distance);
        assert_eq!(void_factor(0.85, 0.05), 1.0); // zaten yakınsa yerinde kalır
        assert!(void_factor(1.2, 0.05) > 1.0); // geri çıkış serbest
    }

    /// Boşlukta yalnız pencere isabeti vardır (piksel konumlu): yüzey sayılmaz.
    #[test]
    fn window_hit_is_not_a_surface() {
        let hit = |e: u32, at| {
            let e = Entity::from_raw_u32(e).unwrap();
            (e, HitData::new(e, 0.0, Some(at), None))
        };
        let (window, bone) = (hit(1, Vec3::new(400.0, 300.0, 0.0)), hit(2, HOME));
        let is_mesh = |e| e == bone.0;
        assert_eq!(
            nearest_surface(std::slice::from_ref(&window), is_mesh),
            None
        );
        let both = [window.clone(), bone.clone()];
        assert_eq!(nearest_surface(&both, is_mesh), Some(HOME));
    }

    #[test]
    fn reseat_does_not_move_the_picture() {
        let mut v = free_cam().goal();
        let eye = v.eye();
        v.reseat(0.3);
        assert!(v.eye().distance(eye) < 1e-5 && (v.distance - 0.3).abs() < 1e-6);
    }

    #[test]
    fn flying_follows_the_view_and_stays_near_the_body() {
        let mut c = free_cam();
        c.look_from(PI / 2.0, 0.0); // +X'ten bakış: ileri -X
        let eye = c.goal().eye();
        c.fly(Vec3::NEG_Z, false, 0.05);
        let moved = c.goal().eye() - eye;
        assert!(moved.x < -0.01 && moved.y.abs() < 1e-5 && moved.z.abs() < 1e-5);
        for _ in 0..5000 {
            c.fly(Vec3::X, true, 0.05);
        }
        assert!(c.target.distance(HOME) <= 2.4 * 1.5 + 1e-3);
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
            .spawn((cam(), Transform::default(), Lens::projection()))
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
