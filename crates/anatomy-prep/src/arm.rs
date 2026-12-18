//! Kadın kollarını HRA derisine oturtma (kullanıcı kararı 7 Ara 2026: segment başına katı, deriye göre).
//!
//! Deri içi ölçüsü, deri içine çekme, dönme araması ve bağışçı dolgusu. Kolun duruşu: `pose.rs` (15 Ara 2026; önceki
//! segment başına katı yerleştirme kaldırıldı).

use crate::icp::{Similarity, V3};
use crate::obj::ObjPart;
use crate::vhf::sample;

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: V3, k: f64) -> V3 {
    a.map(|x| x * k)
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn norm(a: V3) -> V3 {
    let n = dot(a, a).sqrt();
    mul(a, 1.0 / n)
}
fn mat_vec(r: &[[f64; 3]; 3], v: V3) -> V3 {
    [0, 1, 2].map(|i| dot(r[i], v))
}

/// Ağırlık merkezi ve ana eksenler (özdeğere göre büyükten küçüğe), simetrik 3x3 Jacobi.
// Jacobi iki satırı birlikte döndürür: indeksli döngü formülü olduğu gibi gösterir.
#[allow(clippy::needless_range_loop)]
pub(crate) fn pca(pts: &[V3]) -> (V3, [V3; 3]) {
    let n = pts.len() as f64;
    let c = pts.iter().fold([0.0; 3], |s, p| add(s, mul(*p, 1.0 / n)));
    let mut a = [[0.0f64; 3]; 3];
    for p in pts {
        let d = sub(*p, c);
        for i in 0..3 {
            for j in 0..3 {
                a[i][j] += d[i] * d[j] / n;
            }
        }
    }
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..50 {
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q].abs() < 1e-18 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let t = if theta == 0.0 { 1.0 } else { t };
            let (cs, sn) = (1.0 / (t * t + 1.0).sqrt(), t / (t * t + 1.0).sqrt());
            for k in 0..3 {
                let (akp, akq) = (a[k][p], a[k][q]);
                a[k][p] = cs * akp - sn * akq;
                a[k][q] = sn * akp + cs * akq;
            }
            for k in 0..3 {
                let (apk, aqk) = (a[p][k], a[q][k]);
                a[p][k] = cs * apk - sn * aqk;
                a[q][k] = sn * apk + cs * aqk;
            }
            for row in v.iter_mut() {
                let (vp, vq) = (row[p], row[q]);
                row[p] = cs * vp - sn * vq;
                row[q] = sn * vp + cs * vq;
            }
        }
    }
    let mut idx = [0usize, 1, 2];
    idx.sort_by(|&i, &j| a[j][j].total_cmp(&a[i][i]));
    (c, idx.map(|k| norm([v[0][k], v[1][k], v[2][k]])))
}

/// `a`yı `b`ye götüren en küçük dönme (Rodrigues).
pub(crate) fn rot_between(a: V3, b: V3) -> [[f64; 3]; 3] {
    let (a, b) = (norm(a), norm(b));
    let v = cross(a, b);
    let c = dot(a, b);
    let s = dot(v, v).sqrt();
    if s < 1e-12 {
        // paralel (ters paralel kollarda beklenmiyor)
        return Similarity::IDENTITY.rot;
    }
    rot_axis(mul(v, 1.0 / s), s.atan2(c))
}

/// Birim eksen etrafında açı kadar dönme.
pub(crate) fn rot_axis(k: V3, ang: f64) -> [[f64; 3]; 3] {
    let (s, c) = ang.sin_cos();
    let t = 1.0 - c;
    let [x, y, z] = k;
    [
        [t * x * x + c, t * x * y - s * z, t * x * z + s * y],
        [t * x * y + s * z, t * y * y + c, t * y * z - s * x],
        [t * x * z - s * y, t * y * z + s * x, t * z * z + c],
    ]
}

/// `p` noktası etrafında dönme.
pub(crate) fn about(p: V3, r: [[f64; 3]; 3]) -> Similarity {
    Similarity {
        scale: 1.0,
        rot: r,
        trans: sub(p, mat_vec(&r, p)),
    }
}

/// Deri "içerisi" ölçüsü: en yakın deri köşesi ve onun (dışa bakan) normali.
/// `depth(p)` > 0: deri içinde, o kadar metre derinde; < 0: dışarıda.
pub struct SkinField {
    grid: crate::icp::Grid,
    normals: Vec<V3>,
}

impl SkinField {
    pub fn new(skin: &ObjPart) -> SkinField {
        let (pos, idx) = crate::simplify::weld(&skin.positions, &skin.indices);
        let mut normals: Vec<V3> = crate::simplify::normals(&pos, &idx)
            .into_iter()
            .map(|n| n.map(f64::from))
            .collect();
        let pts: Vec<V3> = pos.iter().map(|p| p.map(f64::from)).collect();
        // Normaller dışa mı? Ortalama (p - merkez)·n > 0 olmalı; değilse çevir.
        let c = pts
            .iter()
            .fold([0.0; 3], |s, p| add(s, mul(*p, 1.0 / pts.len() as f64)));
        let out: f64 = pts
            .iter()
            .zip(&normals)
            .map(|(p, n)| dot(sub(*p, c), *n))
            .sum();
        if out < 0.0 {
            for n in &mut normals {
                *n = mul(*n, -1.0);
            }
        }
        SkinField {
            grid: crate::icp::Grid::new(pts, 0.01),
            normals,
        }
    }

    pub fn depth(&self, p: V3) -> f64 {
        match self.grid.nearest_index(p, 0.3) {
            Some((i, _)) => -dot(sub(p, self.grid_point(i)), self.normals[i]),
            None => -0.3,
        }
    }

    fn grid_point(&self, i: usize) -> V3 {
        self.grid.point(i)
    }

    /// Ceza: `margin`'den sığ (ya da dışarıda) her nokta için (margin - derinlik)².
    pub fn cost(&self, pts: &[V3], margin: f64) -> f64 {
        pts.iter()
            .map(|p| (margin - self.depth(*p)).max(0.0).powi(2))
            .sum::<f64>()
            / pts.len().max(1) as f64
    }

    /// Derinlik ve içe doğru birim yön (en yakın deri noktasının normalinin tersi).
    pub fn depth_inward(&self, p: V3) -> (f64, V3) {
        match self.grid.nearest_index(p, 0.3) {
            Some((i, _)) => {
                let n = self.normals[i];
                (-dot(sub(p, self.grid_point(i)), n), mul(n, -1.0))
            }
            None => (-0.3, [0.0; 3]),
        }
    }

    /// Bir ağı deri içine çeker (14 Ara 2026; kollar katı taşındığı için omuz/el/ön kol kasları deriden
    /// taşıyordu). Dönen: derinin `margin` içinde olmayan köşe sayısı.
    ///
    /// Taşma kasın kalınlığına yayılır (16 Ara 2026): bir köşenin 3 cm çevresindeki en büyük taşma e ise derinlik
    /// [margin - e, margin + 2e] aralığı [margin, margin + 2e]'ye doğrusal sıkışır, daha derini yerinde kalır. Önce
    /// bütün taşan köşeler aynı `margin` kabuğuna yapışıyordu: ince yüzeysel kaslar eziliyor (sağ anconeus 11,8 ->
    /// 4,8 cm³), komşuların yüzeyleri çakışıp yamalı görünüyordu. `iters` tur komşu ortalaması itmeyi yumuşatır, sonra
    /// hâlâ sığ kalan köşe `margin`'e çekilir. `max_out`'tan daha dışarıdaki köşeye dokunulmaz (orada başka bir hata
    /// var).
    pub fn pull_inside(&self, positions: &mut [[f32; 3]], indices: &[u32], margin: f64, max_out: f64, iters: usize) -> usize {
        let mut ids = std::collections::HashMap::new();
        let canon: Vec<usize> = positions
            .iter()
            .map(|p| {
                let n = ids.len();
                *ids.entry(p.map(f32::to_bits)).or_insert(n)
            })
            .collect();
        let n = ids.len();
        let mut rep = vec![usize::MAX; n];
        for (v, c) in canon.iter().enumerate() {
            if rep[*c] == usize::MAX {
                rep[*c] = v;
            }
        }
        let pts: Vec<V3> = rep.iter().map(|v| positions[*v].map(f64::from)).collect();
        let field: Vec<(f64, V3)> = pts.iter().map(|p| self.depth_inward(*p)).collect();
        let over: Vec<(V3, f64)> = (0..n)
            .filter(|c| field[*c].0 < margin && field[*c].0 > -max_out)
            .map(|c| (pts[c], margin - field[c].0))
            .collect();
        let pushed = over.len();
        if pushed == 0 {
            return 0;
        }
        const REACH: f64 = 0.03;
        let moves: Vec<bool> = field.iter().map(|f| f.0 > -max_out).collect();
        let mut disp: Vec<V3> = (0..n)
            .map(|c| {
                let (d, dir) = field[c];
                // Çevredeki en büyük taşma, uzaklıkla sönerek.
                let e = over
                    .iter()
                    .map(|(q, e)| e * (1.0 - crate::icp::dist2(pts[c], *q) / (REACH * REACH)))
                    .fold(0.0, f64::max);
                if !moves[c] || d >= margin + 2.0 * e {
                    return [0.0; 3];
                }
                mul(dir, (margin + 2.0 * e - d) / 3.0)
            })
            .collect();
        let mut nb: Vec<Vec<usize>> = vec![Vec::new(); n];
        for t in indices.as_chunks::<3>().0 {
            let c = t.map(|i| canon[i as usize]);
            for (a, b) in [(c[0], c[1]), (c[1], c[2]), (c[2], c[0])] {
                if a != b && !nb[a].contains(&b) {
                    nb[a].push(b);
                    nb[b].push(a);
                }
            }
        }
        for _ in 0..iters {
            disp = (0..n)
                .map(|c| {
                    if !moves[c] || nb[c].is_empty() {
                        return disp[c];
                    }
                    let sum = nb[c].iter().fold([0.0; 3], |s, o| add(s, disp[*o]));
                    add(mul(disp[c], 0.5), mul(sum, 0.5 / nb[c].len() as f64))
                })
                .collect();
        }
        for c in (0..n).filter(|c| moves[*c]) {
            let (d, dir) = self.depth_inward(add(pts[c], disp[c]));
            if d < margin {
                disp[c] = add(disp[c], mul(dir, margin - d));
            }
        }
        for (v, p) in positions.iter_mut().enumerate() {
            let d = disp[canon[v]];
            *p = [0, 1, 2].map(|i| (p[i] as f64 + d[i]) as f32);
        }
        pushed
    }

    /// Dışarıda kalan nokta oranı.
    pub fn outside(&self, pts: &[V3]) -> f64 {
        pts.iter().filter(|p| self.depth(**p) < 0.0).count() as f64 / pts.len().max(1) as f64
    }
}

/// `pivot` etrafında, `axes` eksenleri etrafındaki küçük dönmelerle (açı ızgarası, sonra incelt)
/// `pts`'in deri cezasını en aza indiren dönmeyi bulur. Dönen: (dönme, maliyet önce, sonra, eksen açıları
/// derece). Dönme: önce `axes[0]` etrafında, sonra `axes[1]`… (dünya eksenleri).
pub fn optimize_rotation(
    skin: &SkinField,
    pts: &[V3],
    pivot: V3,
    axes: &[V3],
    range_deg: f64,
    margin: f64,
) -> ([[f64; 3]; 3], f64, f64, Vec<f64>) {
    optimize_rotation_with(skin, pts, pivot, axes, range_deg, margin, &|_| 0.0)
}

/// `optimize_rotation` ile aynı; maliyete `extra(dönme)` eklenir (ör. kürek-kaburga aralığı, `bonehub::RibCage`).
pub fn optimize_rotation_with(
    skin: &SkinField,
    pts: &[V3],
    pivot: V3,
    axes: &[V3],
    range_deg: f64,
    margin: f64,
    extra: &dyn Fn(&[[f64; 3]; 3]) -> f64,
) -> ([[f64; 3]; 3], f64, f64, Vec<f64>) {
    let rotate = |angles: &[f64]| -> [[f64; 3]; 3] {
        let mut r = Similarity::IDENTITY.rot;
        for (a, ang) in axes.iter().zip(angles) {
            let ra = rot_axis(*a, ang.to_radians());
            let mut m = [[0.0; 3]; 3];
            for i in 0..3 {
                for j in 0..3 {
                    m[i][j] = (0..3).map(|k| ra[i][k] * r[k][j]).sum();
                }
            }
            r = m;
        }
        r
    };
    let eval = |angles: &[f64]| -> f64 {
        let r = rotate(angles);
        let moved: Vec<V3> = pts
            .iter()
            .map(|p| add(pivot, mat_vec(&r, sub(*p, pivot))))
            .collect();
        skin.cost(&moved, margin) + extra(&r)
    };
    let n = axes.len();
    let before = eval(&vec![0.0; n]);
    let mut best = vec![0.0; n];
    let mut best_cost = before;
    // Koordinat iniş: adım küçülerek her eksende ileri/geri dene.
    let mut step = range_deg / 4.0;
    while step >= 0.5 {
        let mut improved = true;
        while improved {
            improved = false;
            for k in 0..n {
                for dir in [-1.0, 1.0] {
                    let mut cand = best.clone();
                    cand[k] += dir * step;
                    if cand[k].abs() > range_deg {
                        continue;
                    }
                    let c = eval(&cand);
                    if c < best_cost - 1e-12 {
                        best_cost = c;
                        best = cand;
                        improved = true;
                    }
                }
            }
        }
        step /= 2.0;
    }
    (rotate(&best), before, best_cost, best)
}

/// Kaynak BT'nin görüş alanı dışında kalan kemik parçasını bir bağışçı kemikten doldurur
/// (12 Ara 2026; önceki "kesik uçtan öte" kuralının yerine).
///
/// BoneHub'da humerus, radius ve ulna eksenel düzlemde dairesel görüş alanıyla kesik (`bonehub::FOV_*`):
/// eksik olan kemiğin ucu değil, dairenin dışına taşan dilimidir. Bağışçı (tam kemik) kadının elimizdeki
/// kısmına ICP ile oturtulur; bağışçıdan görüş alanı dışına taşan üçgenler alınır. Bindirme payı:
/// köşelerinden biri sınırın 3 mm içinden ötedeyse üçgen alınır. Kadının düz kesik yüzü (kapak) silinmez,
/// bağışçı kemiğin içinde kalır: silinince seyrek bağışçı üçgenleri (sadeleştirilmiş erkek model) arada
/// delik bırakıyordu (12 Ara 2026, ekran görüntüsü).
///
/// `missing_distal`: başlangıç hizası için sağlam uç; humerusta baş (proksimal) sağlam, ön kolda bilek.
/// `outside(p, margin)`: yerleştirilmiş çerçevedeki nokta görüş alanının dışında mı.
/// Dönen: doldurma parçası ve rapor satırı.
pub fn fill_outside(
    donor: &ObjPart,
    female: &ObjPart,
    missing_distal: bool,
    with_scale: bool,
    outside: &dyn Fn(V3, f64) -> bool,
) -> (ObjPart, String) {
    use crate::icp::{icp_from, IcpOptions};
    let m = sample(&[donor], 30_000);
    let fpts = sample(&[female], 200_000);
    // Eksenler aşağı (proksimal -> distal: kollar sarkık ya da yana açık, distal daha aşağıda).
    let down = |a: V3| if a[1] > 0.0 { mul(a, -1.0) } else { a };
    let (cm, am) = pca(&m);
    let (cf, af) = pca(&fpts);
    let (am, af) = (down(am[0]), down(af[0]));
    let span = |pts: &[V3], c: V3, a: V3| {
        pts.iter()
            .map(|q| dot(sub(*q, c), a))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), t| {
                (lo.min(t), hi.max(t))
            })
    };
    let (m0, m1) = span(&m, cm, am);
    let (f0, f1) = span(&fpts, cf, af);
    // Başlangıç: eksenleri çakıştır, sağlam uçları hizala.
    let r = rot_between(am, af);
    let (m_end, f_end) = if missing_distal {
        (add(cm, mul(am, m0)), add(cf, mul(af, f0)))
    } else {
        (add(cm, mul(am, m1)), add(cf, mul(af, f1)))
    };
    let mut init = about(m_end, r);
    init.trans = add(init.trans, sub(f_end, m_end));
    // Hedef yalnız görüş alanı içindeki kadın noktaları (kapak yüzü bağışçının yüzeyi değil).
    let inside: Vec<V3> = fpts.into_iter().filter(|p| !outside(*p, 0.0015)).collect();
    let fit = icp_from(
        &m,
        inside,
        IcpOptions {
            iterations: 200,
            // Bağışçının görüş alanı dışındaki kısmının karşılığı yok: kırp.
            trim: 0.35,
            with_scale,
            max_dist: 0.04,
            cell: 0.004,
        },
        init,
    );
    let t = fit.transform;
    let pos: Vec<V3> = donor
        .positions
        .iter()
        .map(|p| t.apply(p.map(f64::from)))
        .collect();
    let keep_v: Vec<bool> = pos.iter().map(|p| outside(*p, 0.003)).collect();
    let mut out = ObjPart::default();
    let mut remap = vec![u32::MAX; pos.len()];
    for tri in donor.indices.as_chunks::<3>().0 {
        if !tri.iter().any(|&i| keep_v[i as usize]) {
            continue;
        }
        for &i in tri {
            if remap[i as usize] == u32::MAX {
                remap[i as usize] = out.positions.len() as u32;
                out.positions.push(pos[i as usize].map(|x| x as f32));
            }
            out.indices.push(remap[i as usize]);
        }
    }
    let report = format!(
        "kadın {:.0} mm / bağışçı {:.0} mm boy, rms {:.2} mm, ölçek {:.3}, {} üçgen ({:.0}% bağışçı)",
        (f1 - f0) * 1000.0,
        (m1 - m0) * 1000.0,
        fit.rms * 1000.0,
        t.scale,
        out.triangles(),
        100.0 * out.triangles() as f64 / donor.triangles().max(1) as f64
    );
    (out, report)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deri içine çekme: 10 cm yarıçaplı küre "deri", merkezi kürenin kenarında küçük bir küre "kas" (yarısı
    /// dışarıda). Çekmeden sonra bütün köşeler deri içinde; kasın dışarıda olmayan karşı ucu az kıpırdar.
    #[test]
    fn pull_inside_skin() {
        let sphere = |c: V3, r: f64, n: usize| -> ObjPart {
            let mut part = ObjPart::default();
            for i in 0..=n {
                for j in 0..n {
                    let th = std::f64::consts::PI * i as f64 / n as f64;
                    let ph = std::f64::consts::TAU * j as f64 / n as f64;
                    let p = [c[0] + r * th.sin() * ph.cos(), c[1] + r * th.cos(), c[2] + r * th.sin() * ph.sin()];
                    part.positions.push(p.map(|x| x as f32));
                }
            }
            for i in 0..n {
                for j in 0..n {
                    let a = (i * n + j) as u32;
                    let b = (i * n + (j + 1) % n) as u32;
                    let (c2, d) = (a + n as u32, b + n as u32);
                    part.indices.extend([a, c2, b, b, c2, d]);
                }
            }
            part
        };
        let skin = sphere([0.0; 3], 0.1, 120);
        let field = SkinField::new(&skin);
        let mut m = sphere([0.1, 0.0, 0.0], 0.02, 20);
        let before = m.positions.iter().filter(|p| field.depth(p.map(f64::from)) < 0.0).count();
        assert!(before > 50, "{before}");
        let far = m.positions.iter().map(|p| p[0]).fold(f32::MAX, f32::min);
        let k = field.pull_inside(&mut m.positions, &m.indices, 0.001, 0.05, 15);
        assert!(k > 0 && k <= before, "{k} {before}");
        let out = m.positions.iter().filter(|p| field.depth(p.map(f64::from)) < -0.0005).count();
        assert_eq!(out, 0);
        let far_after = m.positions.iter().map(|p| p[0]).fold(f32::MAX, f32::min);
        assert!((far - far_after).abs() < 0.015, "{far} {far_after}");
    }

    #[test]
    fn rotation_between_vectors() {
        let r = rot_between([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let v = mat_vec(&r, [1.0, 0.0, 0.0]);
        assert!((v[1] - 1.0).abs() < 1e-12 && v[0].abs() < 1e-12);
    }

    #[test]
    fn pca_finds_long_axis() {
        let pts: Vec<V3> = (0..100)
            .map(|i| [i as f64 * 0.01, (i % 3) as f64 * 0.001, 0.0])
            .collect();
        let (_, ax) = pca(&pts);
        assert!(ax[0][0].abs() > 0.99);
    }

}
