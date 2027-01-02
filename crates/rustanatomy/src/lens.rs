//! Kameranın merceği: görüntünün ortası pencerenin değil, panelin örtmediği alanın ortasıdır.
//!
//! Kamera yerinden oynamaz, yalnız izdüşüm kayar: "Ön" bakış yine tam önden görünür. Görüş açısı boş alanın
//! yüksekliğine sığar; panel alta açılınca yapı küçülerek üstte kalan yere çıkar. Kırpma, seçim ışını ve imlece
//! yakınlaşma hep bu matristen hesaplandığı için ayrıca düzeltme gerekmez (Bevy'nin `sub_camera_view`'u kırpmaya
//! yansımıyor: kayan kenardaki parçalar kayboluyordu).

use bevy::camera::{CameraProjection, SubCameraView};
use bevy::math::{Mat4, Vec3A};
use bevy::prelude::*;

/// Bütün pencere.
pub const WHOLE: Rect = Rect {
    min: Vec2::ZERO,
    max: Vec2::ONE,
};

#[derive(Debug, Clone)]
pub struct Lens {
    /// Görüş açısı boş alanın yüksekliği içindir; en-boy oranı pencerenin.
    pub perspective: PerspectiveProjection,
    /// Panelin örtmediği alan, pencerenin oranı olarak (sol üst 0,0).
    pub free: Rect,
}

impl Lens {
    pub fn projection() -> Projection {
        Projection::custom(Lens {
            perspective: PerspectiveProjection::default(),
            free: WHOLE,
        })
    }

    pub fn of(p: &Projection) -> Option<&Lens> {
        match p {
            Projection::Custom(c) => c.get(),
            _ => None,
        }
    }

    pub fn of_mut(p: &mut Projection) -> Option<&mut Lens> {
        match p {
            Projection::Custom(c) => c.get_mut(),
            _ => None,
        }
    }

    /// Boş alanın görüş açısının yarısı (yatay, dikey), radyan.
    pub fn half_fov(&self) -> Vec2 {
        let tan = (self.perspective.fov / 2.0).tan();
        let aspect = self.perspective.aspect_ratio * self.free.width() / self.free.height();
        Vec2::new((tan * aspect).atan(), self.perspective.fov / 2.0)
    }

    fn shift(&self, mut m: Mat4) -> Mat4 {
        let middle = self.free.center();
        m.x_axis.x *= self.free.height();
        m.y_axis.y *= self.free.height();
        m.z_axis.x -= 2.0 * middle.x - 1.0;
        m.z_axis.y -= 1.0 - 2.0 * middle.y;
        m
    }
}

impl CameraProjection for Lens {
    fn get_clip_from_view(&self) -> Mat4 {
        self.shift(self.perspective.get_clip_from_view())
    }

    fn get_clip_from_view_for_sub(&self, sub_view: &SubCameraView) -> Mat4 {
        self.shift(self.perspective.get_clip_from_view_for_sub(sub_view))
    }

    fn update(&mut self, width: f32, height: f32) {
        self.perspective.update(width, height);
    }

    fn far(&self) -> f32 {
        self.perspective.far
    }

    fn get_frustum_corners(&self, z_near: f32, z_far: f32) -> [Vec3A; 8] {
        let m = self.get_clip_from_view();
        self.perspective
            .get_frustum_corners(z_near, z_far)
            .map(|c| {
                // Köşenin ekrandaki yeri ±1; aynı derinlikte o yere düşen nokta.
                Vec3A::new(
                    (-c.z * c.x.signum() - m.z_axis.x * c.z) / m.x_axis.x,
                    (-c.z * c.y.signum() - m.z_axis.y * c.z) / m.y_axis.y,
                    c.z,
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::OrbitCamera;
    use bevy::camera::primitives::Sphere;
    use bevy::camera::RenderTargetInfo;

    /// Verilen pencerede, verilen boş alana bakan kamera.
    fn camera(window: Vec2, free: Rect) -> (Camera, Lens) {
        let mut lens = Lens {
            perspective: PerspectiveProjection::default(),
            free,
        };
        lens.update(window.x, window.y);
        let mut camera = Camera::default();
        camera.computed.target_info = Some(RenderTargetInfo {
            physical_size: window.as_uvec2(),
            scale_factor: 1.0,
        });
        camera.computed.clip_from_view = lens.get_clip_from_view();
        (camera, lens)
    }

    /// Masaüstünde panel solda, telefonda altta, hiç yok.
    fn cases() -> [(Vec2, Rect); 4] {
        [
            (Vec2::new(1280.0, 720.0), Rect::new(0.24, 0.0, 1.0, 1.0)),
            (Vec2::new(640.0, 560.0), Rect::new(0.478, 0.0, 1.0, 1.0)),
            (Vec2::new(390.0, 780.0), Rect::new(0.0, 0.0, 1.0, 0.53)),
            (Vec2::new(900.0, 700.0), WHOLE),
        ]
    }

    #[test]
    fn focused_structure_fits_in_the_free_area() {
        for (window, free) in cases() {
            let (camera, lens) = camera(window, free);
            let mut orbit = OrbitCamera::new(Vec3::ZERO, 2.4);
            orbit.set_half_fov(lens.half_fov());
            let (min, max) = (Vec3::new(0.1, 0.9, -0.02), Vec3::new(0.3, 1.2, 0.08));
            orbit.focus(min, max);
            orbit.look_from(0.7, 0.3);
            let at = GlobalTransform::from(orbit.goal_transform());
            let place = camera.world_to_viewport(&at, (min + max) / 2.0).unwrap();
            assert!(place.distance(free.center() * window) < 0.1, "{place}");
            for i in 0..8 {
                let pick = |bit: usize, a: f32, b: f32| if i & bit == 0 { a } else { b };
                let corner = Vec3::new(
                    pick(1, min.x, max.x),
                    pick(2, min.y, max.y),
                    pick(4, min.z, max.z),
                );
                let p = camera.world_to_viewport(&at, corner).unwrap() / window;
                assert!(free.contains(p), "{window}: {p} panelin altında");
            }
        }
    }

    /// Seçim ışını ekranda görülen noktaya gider; görünen hiçbir yer kırpılmaz.
    #[test]
    fn clicks_hit_what_is_seen_and_nothing_visible_is_culled() {
        for (window, free) in cases() {
            let (camera, lens) = camera(window, free);
            let mut orbit = OrbitCamera::new(Vec3::new(0.0, 0.85, 0.1), 2.4);
            orbit.look_from(-0.8, 0.4);
            let at = GlobalTransform::from(orbit.goal_transform());
            let frustum = lens.compute_frustum(&at);
            for x in [0.01, 0.3, 0.5, 0.99] {
                for y in [0.01, 0.4, 0.99] {
                    let pixel = Vec2::new(x, y) * window;
                    let ray = camera.viewport_to_world(&at, pixel).unwrap();
                    let seen = ray.get_point(2.0);
                    let back = camera.world_to_viewport(&at, seen).unwrap();
                    assert!(back.distance(pixel) < 0.1, "{back} != {pixel}");
                    let sphere = Sphere {
                        center: seen.into(),
                        radius: 1e-3,
                    };
                    assert!(frustum.intersects_sphere(&sphere, true), "{pixel} kırpıldı");
                }
            }
        }
    }

    /// Kaydırırken ve tutulan noktanın çevresinde dönerken imlecin altındaki nokta yerinde kalır.
    #[test]
    fn dragging_follows_the_cursor() {
        for (window, free) in cases() {
            let (camera, lens) = camera(window, free);
            let mut orbit = OrbitCamera::new(Vec3::new(0.0, 0.85, 0.1), 2.4);
            orbit.look_from(0.5, 0.2);
            let on_screen = |orbit: &OrbitCamera, p: Vec3| {
                let at = GlobalTransform::from(orbit.goal_transform());
                camera.world_to_viewport(&at, p).unwrap()
            };
            let held = orbit.target;
            let before = on_screen(&orbit, held);
            let drag = Vec2::new(40.0, -25.0);
            let height = window.y * lens.free.height();
            orbit.pan(drag, height, lens.perspective.fov);
            let moved = on_screen(&orbit, held) - before;
            assert!(moved.distance(drag) < 0.1, "{moved}");

            let hand = Vec3::new(0.2, 0.9, 0.15);
            let before = on_screen(&orbit, hand);
            orbit.orbit_around(Vec2::new(60.0, 20.0), hand);
            orbit.travel(0.8, hand);
            assert!(on_screen(&orbit, hand).distance(before) < 0.3);
        }
    }

    #[test]
    fn frustum_corners_are_the_window_corners() {
        for (window, free) in cases() {
            let (_, lens) = camera(window, free);
            let m = lens.get_clip_from_view();
            for c in lens.get_frustum_corners(-0.5, -3.0) {
                let ndc = m.project_point3(Vec3::from(c));
                assert!((ndc.x.abs() - 1.0).abs() < 1e-3 && (ndc.y.abs() - 1.0).abs() < 1e-3);
            }
        }
    }
}
