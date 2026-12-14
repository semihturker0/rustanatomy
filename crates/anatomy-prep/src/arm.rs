//! Kadın kollarını HRA derisine oturtma (kullanıcı kararı 7 Ara 2026: segment başına katı, deriye göre).
//!
//! HRA'da kol kemiği yok; BoneHub kemikleri BT'deki kadavra duruşunda (kollar karın üstünde kıvrık),
//! HRA derisinde kollar yana açık. Kemik şekli korunur, yalnız eklem açıları değişir (ileri kinematik):
//! 1. deri ekseni: omuzdan elin en dış noktasına doğru, dilim merkezlerinden (`centerline`);
//! 2. humerus omuz eklemi etrafında üst kol eksenine, ön kol dirsek etrafında ön kol eksenine,
//!    el bilek etrafında el eksenine döner; avuç yönü elin deri yüzeyinin düzleminden.
//!
//! Sonuç "yaklaşık"tır: deri ekseni kemik eksenine birebir denk değildir (kas/yağ dağılımı).

use crate::icp::{Similarity, V3};
use crate::obj::ObjPart;
use crate::vhf::sample;
use anyhow::{ensure, Result};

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
fn mid(a: V3, b: V3) -> V3 {
    mul(add(a, b), 0.5)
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

/// `p`'den çıkan, `len` uzunluklu deri ekseni: `r` yarıçaplı silindirdeki deri noktalarının 1 cm'lik
/// dilim merkezlerine doğru yönlerin uzaklıkla ağırlıklı ortalaması. Birkaç kez yinelenir.
/// Dönen: (yön, son turda kullanılan nokta sayısı).
fn centerline(skin: &[V3], p: V3, guess: V3, len: f64, r: f64) -> (V3, usize) {
    let mut g = norm(guess);
    let mut used = 0;
    for _ in 0..6 {
        let slabs = (len / 0.01).ceil() as usize;
        let mut acc = vec![([0.0; 3], 0usize); slabs];
        for q in skin {
            let d = sub(*q, p);
            let t = dot(d, g);
            if t < 0.02 || t >= len {
                continue;
            }
            let perp = sub(d, mul(g, t));
            if dot(perp, perp) > r * r {
                continue;
            }
            let k = ((t / 0.01) as usize).min(slabs - 1);
            acc[k].0 = add(acc[k].0, *q);
            acc[k].1 += 1;
        }
        let mut dir = [0.0; 3];
        used = 0;
        for (sum, n) in &acc {
            if *n < 5 {
                continue;
            }
            used += n;
            let c = mul(*sum, 1.0 / *n as f64);
            let d = sub(c, p);
            let w = dot(d, d).sqrt();
            dir = add(dir, mul(norm(d), w));
        }
        if used == 0 {
            break;
        }
        g = norm(dir);
    }
    (g, used)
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
    /// taşıyordu). Derinin `margin` içinde olmayan köşe içe doğru o kadar itilir; itme ağ üzerinde komşulara
    /// azalarak yayılır (`iters` tur, tur başına 0,85 sönüm), dikişler kaynaklı. `max_out`'tan daha dışarıdaki köşeye
    /// dokunulmaz (orada başka bir hata var). Dönen: itilen köşe sayısı.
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
        let mut need: Vec<Option<V3>> = vec![None; n];
        for c in 0..n {
            let p = positions[rep[c]].map(f64::from);
            let (d, dir) = self.depth_inward(p);
            if d < margin && d > -max_out {
                need[c] = Some(mul(dir, margin - d));
            }
        }
        let pushed = need.iter().filter(|x| x.is_some()).count();
        if pushed == 0 {
            return 0;
        }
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
        let mut disp: Vec<V3> = need.iter().map(|x| x.unwrap_or([0.0; 3])).collect();
        for _ in 0..iters {
            let next: Vec<V3> = (0..n)
                .map(|c| {
                    if let Some(r) = need[c] {
                        return r;
                    }
                    if nb[c].is_empty() {
                        return disp[c];
                    }
                    let mut acc = disp[c];
                    for &o in &nb[c] {
                        acc = add(acc, disp[o]);
                    }
                    mul(acc, 0.85 / (nb[c].len() + 1) as f64)
                })
                .collect();
            disp = next;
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
        skin.cost(&moved, margin)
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

/// `v`ye dik iki birim eksen.
pub fn perpendiculars(v: V3) -> [V3; 2] {
    let v = norm(v);
    let helper = if v[1].abs() < 0.9 {
        [0.0, 1.0, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let a = norm(cross(v, helper));
    [a, cross(v, a)]
}

pub struct ArmFit {
    pub upper: Similarity,
    pub forearm: Similarity,
    pub hand: Similarity,
    pub report: String,
}

/// `base`: kemiklerin önce uygulanan dönüşümü (göğüs kafesi). `left`: kişinin solu (+X).
pub fn fit(
    upper: &[&ObjPart],
    fore: &[&ObjPart],
    hand: &[&ObjPart],
    skin: &ObjPart,
    base: Similarity,
    left: bool,
) -> Result<ArmFit> {
    let tf = |ps: &[&ObjPart]| -> Vec<V3> {
        sample(ps, 40_000)
            .into_iter()
            .map(|q| base.apply(q))
            .collect()
    };
    let (u, f, h) = (tf(upper), tf(fore), tf(hand));
    let (cu, au) = pca(&u);
    let (cf, af) = pca(&f);
    let (ch, ah) = pca(&h);
    // Eksenler distale doğru.
    let orient = |a: V3, toward: V3| {
        if dot(a, toward) < 0.0 {
            mul(a, -1.0)
        } else {
            a
        }
    };
    let au = orient(au[0], sub(cf, cu));
    let af = orient(af[0], sub(ch, cf));
    let ah0 = orient(ah[0], sub(ch, cf));
    let span = |pts: &[V3], c: V3, a: V3| {
        pts.iter()
            .map(|q| dot(sub(*q, c), a))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), t| {
                (lo.min(t), hi.max(t))
            })
    };
    let (u0, u1) = span(&u, cu, au);
    let (f0, f1) = span(&f, cf, af);
    let (h0, h1) = span(&h, ch, ah0);
    // Omuz eklemi: humerus başının merkezi (tepeden ~2 cm içeride).
    let s = add(cu, mul(au, u0 + 0.022));
    // Dirsek: menteşe eklemi. Merkez humerusun eklem yüzünde (distal ucun 12 mm içi; ön kol kemiklerinin üst
    // ucu BT görüş alanında kesik, orta nokta eklemin ~3 cm altına düşüyordu: 14 Ara 2026). Eksen: BT'deki kıvrık
    // duruşta humerus ve ön kol eksenlerinin ikisine de dik yön (menteşe ekseni ikisine de diktir).
    let e = add(cu, mul(au, u1 - 0.012));
    let hinge = norm(cross(au, af));
    let _ = f0;
    let w = mid(add(cf, mul(af, f1)), add(ch, mul(ah0, h0)));

    let skin_pts: Vec<V3> = sample(&[skin], 400_000)
        .into_iter()
        .filter(|q| if left { q[0] > 0.0 } else { q[0] < 0.0 })
        .collect();
    ensure!(!skin_pts.is_empty(), "derinin bu tarafı boş");
    // Elin ucu: bu taraftaki en dış deri noktası (HRA'da kollar yana açık, parmaklar en dışta).
    let tip = *skin_pts
        .iter()
        .max_by(|a, b| a[0].abs().total_cmp(&b[0].abs()))
        .unwrap();

    // Deri içinde kalma inceltmesi: deri ekseni yalnız başlangıç; her segment eklemi etrafında deri içinde
    // kalacak şekilde döner (obez kolda kemik derinin ortasında değil; dirsek arkası ve avuç taşıyordu).
    let field = SkinField::new(skin);
    let pts_of = |ps: &[&ObjPart], t: &Similarity| -> Vec<V3> {
        sample(ps, 3_000).into_iter().map(|q| t.apply(q)).collect()
    };
    let matmul = |a: [[f64; 3]; 3], b: [[f64; 3]; 3]| -> [[f64; 3]; 3] {
        let mut m = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum();
            }
        }
        m
    };

    // 1. Üst kol: deri eksenine, sonra omuz etrafında incelt (iki dik eksen). Humerusun kendi ekseni etrafındaki
    //    dönmesi 2. adımda dirseğe göre seçilir.
    let lu = dot(sub(e, s), sub(e, s)).sqrt();
    let (gu, nu) = centerline(&skin_pts, s, sub(tip, s), lu, 0.065);
    let r1a = rot_between(au, gu);
    let t_up0 = about(s, r1a).compose(&base);
    let out_up0 = field.outside(&pts_of(upper, &t_up0));
    let (ru, ..) = optimize_rotation(&field, &pts_of(upper, &t_up0), s, &perpendiculars(gu), 35.0, 0.008);
    let r1b = matmul(ru, r1a);
    let gu_b = mat_vec(&ru, gu);
    let e1 = about(s, r1b).apply(e);

    // 2. Ön kol. Omuz bilyeli eklem: humerus kendi ekseni (gu_b) etrafında da döner; açı, dirsek menteşesinin deri
    //    ön kol eksenine dik düşeceği en küçük dönme (ön kol yalnız menteşeyle oraya bükülebilsin; e1 bu eksende,
    //    yerinde kalır): a + b cos ψ + c sin ψ = 0. Sonra ön kol yalnız menteşe etrafında bükülür (en kısa yoldan
    //    dönme ön kolu kendi ekseni etrafında da çeviriyordu: dirsekte imkânsız 60-70° burulma, 14 Ara 2026).
    let lf = dot(sub(w, e), sub(w, e)).sqrt();
    let (gf, nf) = centerline(&skin_pts, e1, sub(tip, e1), lf, 0.05);
    let hinge_b = mat_vec(&r1b, hinge);
    let hpar = mul(gu_b, dot(hinge_b, gu_b));
    let hperp = sub(hinge_b, hpar);
    let hc = cross(gu_b, hperp);
    let (a, b, c) = (dot(hpar, gf), dot(hperp, gf), dot(hc, gf));
    let phi = c.atan2(b);
    let d = (-a / b.hypot(c).max(1e-12)).clamp(-1.0, 1.0).acos();
    let wrap = |x: f64| (x + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
    let shoulder_twist = [wrap(phi + d), wrap(phi - d)]
        .into_iter()
        .min_by(|x, y| x.abs().total_cmp(&y.abs()))
        .unwrap();
    let r1 = matmul(rot_axis(gu_b, shoulder_twist), r1b);
    let t_upper = about(s, r1).compose(&base);
    let af1 = mat_vec(&r1, af);
    let hinge1 = mat_vec(&r1, hinge);
    let flat = |v: V3| norm(sub(v, mul(hinge1, dot(v, hinge1))));
    let (pa, pg) = (flat(af1), flat(gf));
    let flex = dot(cross(pa, pg), hinge1).atan2(dot(pa, pg));
    let r2 = rot_axis(hinge1, flex);
    let off_hinge = dot(mat_vec(&r2, af1), gf).clamp(-1.0, 1.0).acos().to_degrees();
    let chain_f0 = about(e1, r2).compose(&about(s, r1));
    let t_fore0 = chain_f0.compose(&base);
    let out_fore0 = field.outside(&pts_of(fore, &t_fore0));
    // İnceltme de anatomik: dirsek bükülmesi, sonra humerusun kendi ekseni etrafında dönme (eksen e1'den geçer;
    // aynı dönme humerusa da uygulanır). Yalnız menteşeyle sağ ön kol derinin %43 dışında kalıyordu.
    let hum_axis = mat_vec(&r1, au);
    let (rf, _, _, ang) =
        optimize_rotation(&field, &pts_of(fore, &t_fore0), e1, &[hinge1, hum_axis], 80.0, 0.006);
    let t_upper = about(s, rot_axis(hum_axis, ang[1].to_radians())).compose(&t_upper);
    let chain_f = about(e1, rf).compose(&chain_f0);
    let t_fore = chain_f.compose(&base);

    // 3. El
    let w2 = chain_f.apply(w);
    let ah2 = norm(mat_vec(&chain_f.rot, ah0));
    let lh = h1 - h0;
    let (gh, nh) = centerline(&skin_pts, w2, sub(tip, w2), lh, 0.06);
    let r3 = rot_between(ah2, gh);
    // Avuç yönü: el kemiklerinin ve elin derisinin en küçük ana ekseni (düzlem normali).
    let chain_h = about(w2, r3).compose(&chain_f);
    let hb: Vec<V3> = sample(hand, 20_000)
        .into_iter()
        .map(|q| chain_h.apply(base.apply(q)))
        .collect();
    let nb = pca(&hb).1[2];
    let hs: Vec<V3> = skin_pts
        .iter()
        .copied()
        .filter(|q| {
            let d = sub(*q, w2);
            let t = dot(d, gh);
            let perp = sub(d, mul(gh, t));
            (0.0..=lh).contains(&t) && dot(perp, perp) < 0.07 * 0.07
        })
        .collect();
    let mut twist = 0.0;
    if hs.len() > 50 {
        let ns = pca(&hs).1[2];
        let proj = |n: V3| norm(sub(n, mul(gh, dot(n, gh))));
        let (pb, mut ps) = (proj(nb), proj(ns));
        if dot(pb, ps) < 0.0 {
            ps = mul(ps, -1.0); // normalin işareti belirsiz: en küçük dönmeyi seç
        }
        twist = dot(cross(pb, ps), gh).atan2(dot(pb, ps));
    }
    let r4 = rot_axis(gh, twist);
    let t_hand0 = about(w2, r4).compose(&chain_h).compose(&base);
    let out_hand0 = field.outside(&pts_of(hand, &t_hand0));
    let [p1, p2] = perpendiculars(gh);
    let (rh, ..) = optimize_rotation(&field, &pts_of(hand, &t_hand0), w2, &[p1, p2, gh], 45.0, 0.004);
    let t_hand = about(w2, rh).compose(&t_hand0);
    let out_before = [out_up0, out_fore0, out_hand0];
    let out_after = [
        field.outside(&pts_of(upper, &t_upper)),
        field.outside(&pts_of(fore, &t_fore)),
        field.outside(&pts_of(hand, &t_hand)),
    ];

    let deg = |r: &[[f64; 3]; 3]| {
        (((r[0][0] + r[1][1] + r[2][2]) - 1.0) / 2.0)
            .clamp(-1.0, 1.0)
            .acos()
            .to_degrees()
    };
    let report = format!(
        "deri ekseni: omuz {:.0}° (kendi ekseninde {:.0}°), dirsek {:.0}° (menteşe; deri ekseniyle kalan açı {off_hinge:.0}°), bilek {:.0}°, avuç {:.0}° (deri noktası {nu}/{nf}/{nh}); \
         inceltme: {:.0}°/{:.0}° (menteşe {:.0}°, omuz dönmesi {:.0}°)/{:.0}°; deri dışı %: üst kol {:.0}->{:.0}, ön kol {:.0}->{:.0}, el {:.0}->{:.0}",
        deg(&r1a),
        shoulder_twist.to_degrees(),
        deg(&r2),
        deg(&r3),
        twist.to_degrees(),
        deg(&ru),
        deg(&rf),
        ang[0],
        ang[1],
        deg(&rh),
        out_before[0] * 100.0,
        out_after[0] * 100.0,
        out_before[1] * 100.0,
        out_after[1] * 100.0,
        out_before[2] * 100.0,
        out_after[2] * 100.0,
    );
    Ok(ArmFit {
        upper: t_upper,
        forearm: t_fore,
        hand: t_hand,
        report,
    })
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

    /// Eğik silindir yüzeyinden eksen bulunur.
    #[test]
    fn centerline_of_cylinder() {
        let axis = norm([1.0, -2.0, 0.3]);
        let u = norm(cross(axis, [0.0, 0.0, 1.0]));
        let v = cross(axis, u);
        let mut pts = Vec::new();
        for i in 0..200 {
            for k in 0..24 {
                let a = k as f64 / 24.0 * std::f64::consts::TAU;
                let t = i as f64 * 0.002;
                pts.push(add(
                    mul(axis, t),
                    add(mul(u, 0.04 * a.cos()), mul(v, 0.04 * a.sin())),
                ));
            }
        }
        let (g, n) = centerline(&pts, [0.0; 3], add(axis, [0.3, 0.0, 0.0]), 0.35, 0.06);
        assert!(n > 0 && dot(g, axis) > 0.999, "{g:?}");
    }
}
