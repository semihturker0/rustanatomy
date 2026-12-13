//! Şablon uydurma: temiz bir kas ağını (erkekten uyarlanmış, BodyParts3D topolojisi) kadının gürültülü kas
//! yüzeyine (NLM kesitlerinden, `nlm_muscles`) esnek uydurur. Yüzey şablonun ağı olarak kalır (pürüzsüz, tek
//! parça); biçim, hacim ve konum hedeften gelir (yol haritası adım 3c, 13 Ara 2026).
//!
//! Yöntem: sadeleştirilmiş esnek ICP (non-rigid ICP; Amberg vd. 2007 fikrinin yer değiştirme alanı biçimi).
//! 1. Benzerlik ICP'si (kırpılmış) ile kaba hizalama.
//! 2. Her turda: şablon köşesi -> en yakın hedef noktası (ileri) ve hedef noktası -> en yakın şablon köşesi (geri)
//!    eşleşmeleri; ikisinin ortalaması köşe başına yer değiştirme. `max_dist`'ten uzak eşleşmeler yok sayılır.
//! 3. Yer değiştirme alanı ağ üzerinde düzgünleştirilir (komşu ortalaması, `smooth` tur): sertlik. Sertlik turdan
//!    tura azalır (önce kaba biçim, sonra ayrıntı).
//! 4. Köşeler adımla taşınır; sonda hafif Taubin yumuşatma (büzülmesiz).
//!
//! Birimler: metre (yerleştirilmiş çerçeve).

use crate::icp::{self, Grid, IcpOptions, V3};

/// Normal uyumu eşiği (kosinüs) ve normal uyan ilk eşleşmenin arandığı komşu sayısı.
const NORMAL_AGREE: f64 = 0.3;
const K: usize = 8;

pub struct FitOptions {
    pub rounds: usize,
    /// İlk ve son turdaki komşu ortalaması tekrar sayısı (sertlik).
    pub smooth_start: usize,
    pub smooth_end: usize,
    /// Eşleşme uzaklık sınırı, ilk ve son tur (metre).
    pub max_dist_start: f64,
    pub max_dist_end: f64,
    pub step: f64,
}

impl Default for FitOptions {
    fn default() -> Self {
        FitOptions {
            rounds: 30,
            smooth_start: 30,
            smooth_end: 4,
            max_dist_start: 0.02,
            max_dist_end: 0.006,
            step: 0.5,
        }
    }
}

pub struct FitReport {
    /// Şablon köşelerinin hedefe ortalama uzaklığı, önce ve sonra (mm).
    pub fwd_before_mm: f64,
    pub fwd_after_mm: f64,
    /// Hedef noktalarının şablona ortalama uzaklığı, sonra (mm): hedefin kapsanması.
    pub back_after_mm: f64,
    /// Hacim oranı (sonra / önce).
    pub volume_ratio: f64,
    /// Kırışıklık: benzerlik hizalamasından sonraki şablona göre yönü ters dönen üçgenler (%).
    pub flipped_pct: f64,
    /// Keskin kenar oranı (%), şablonda (hizalamadan sonra) ve uydurmadan sonra: iki yüzü arasında `SHARP_DEG`'den
    /// büyük açı olan iç kenarlar. Artış kırışıklık ve yırtık uç demek.
    pub sharp_before_pct: f64,
    pub sharp_after_pct: f64,
}

/// Keskin kenar eşiği (derece, komşu üçgen normalleri arası).
pub const SHARP_DEG: f64 = 60.0;

/// Üçgen birim normalleri (bozuk üçgende sıfır).
pub fn tri_normals(pos: &[V3], indices: &[u32]) -> Vec<V3> {
    indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| pos[i as usize]);
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if l > 1e-18 {
                n.map(|x| x / l)
            } else {
                [0.0; 3]
            }
        })
        .collect()
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Keskin iç kenar oranı (%): iki üçgene ait kenarlardan normalleri arasındaki açı `SHARP_DEG`'den büyük olanlar.
pub fn sharp_pct(pos: &[V3], indices: &[u32]) -> f64 {
    let n = tri_normals(pos, indices);
    let mut edges: std::collections::HashMap<(u32, u32), Vec<usize>> = Default::default();
    for (t, tri) in indices.as_chunks::<3>().0.iter().enumerate() {
        for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            edges.entry((a.min(b), a.max(b))).or_default().push(t);
        }
    }
    let cos = SHARP_DEG.to_radians().cos();
    let (mut inner, mut sharp) = (0usize, 0usize);
    for ts in edges.values().filter(|ts| ts.len() == 2) {
        inner += 1;
        sharp += usize::from(dot(n[ts[0]], n[ts[1]]) < cos);
    }
    100.0 * sharp as f64 / inner.max(1) as f64
}

/// Yönü ters dönen üçgen oranı (%): `before` normallerine göre (ikisinde de bozuk olmayanlar).
pub fn flipped_pct(before: &[V3], after: &[V3]) -> f64 {
    let (mut n, mut f) = (0usize, 0usize);
    for (a, b) in before.iter().zip(after) {
        if dot(*a, *a) > 0.5 && dot(*b, *b) > 0.5 {
            n += 1;
            f += usize::from(dot(*a, *b) < 0.0);
        }
    }
    100.0 * f as f64 / n.max(1) as f64
}

/// Köşe komşulukları (üçgenlerden).
pub fn neighbors(n: usize, indices: &[u32]) -> Vec<Vec<u32>> {
    let mut nb: Vec<Vec<u32>> = vec![Vec::new(); n];
    for t in indices.as_chunks::<3>().0 {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            if !nb[a as usize].contains(&b) {
                nb[a as usize].push(b);
            }
            if !nb[b as usize].contains(&a) {
                nb[b as usize].push(a);
            }
        }
    }
    nb
}

/// Alanı komşu ortalamasıyla `times` kez düzgünleştirir (yalnız tanımlı köşeler katkı verir).
fn smooth_field(field: &mut [V3], weight: &mut [f64], nb: &[Vec<u32>], times: usize) {
    for _ in 0..times {
        let prev = field.to_vec();
        let pw = weight.to_vec();
        for v in 0..field.len() {
            let mut s = [prev[v][0] * pw[v], prev[v][1] * pw[v], prev[v][2] * pw[v]];
            let mut w = pw[v];
            for &u in &nb[v] {
                let u = u as usize;
                for i in 0..3 {
                    s[i] += prev[u][i] * pw[u];
                }
                w += pw[u];
            }
            let k = nb[v].len() as f64 + 1.0;
            if w > 1e-12 {
                field[v] = s.map(|x| x / w);
            }
            weight[v] = w / k;
        }
    }
}

/// Taubin yumuşatma (λ, μ), büzülmesiz.
pub fn taubin(pos: &mut [V3], nb: &[Vec<u32>], iterations: usize) {
    let (lambda, mu) = (0.5, -0.53);
    for _ in 0..iterations {
        for f in [lambda, mu] {
            let prev = pos.to_vec();
            for v in 0..pos.len() {
                if nb[v].is_empty() {
                    continue;
                }
                let mut c = [0.0; 3];
                for &u in &nb[v] {
                    for i in 0..3 {
                        c[i] += prev[u as usize][i];
                    }
                }
                let k = nb[v].len() as f64;
                for i in 0..3 {
                    pos[v][i] = prev[v][i] + f * (c[i] / k - prev[v][i]);
                }
            }
        }
    }
}

fn mean_dist(from: &[V3], to: &Grid, cap: f64) -> f64 {
    let s: f64 = from
        .iter()
        .map(|p| to.nearest(*p, cap).map_or(cap, |x| x.1.sqrt()))
        .sum();
    s / from.len().max(1) as f64
}

fn volume(pos: &[V3], indices: &[u32]) -> f64 {
    let p32: Vec<[f32; 3]> = pos.iter().map(|p| p.map(|x| x as f32)).collect();
    crate::simplify::volume(&p32, indices)
}

/// Şablonu (`pos`, `indices`) hedef noktalarına (`target`) uydurur; `pos` yerinde değişir.
pub fn fit(
    pos: &mut Vec<V3>,
    indices: &[u32],
    target: &[V3],
    target_normals: &[V3],
    o: &FitOptions,
) -> FitReport {
    let n = pos.len();
    let tgrid = Grid::new(target.to_vec(), 0.004);
    let fwd_before = mean_dist(pos, &tgrid, 0.05) * 1000.0;
    let vol_before = volume(pos, indices);
    // 1. Benzerlik hizalaması (yalnız iyileştirirse).
    let r = icp::icp(
        pos,
        target.to_vec(),
        IcpOptions {
            iterations: 50,
            trim: 0.2,
            with_scale: true,
            max_dist: o.max_dist_start,
            cell: 0.004,
        },
    );
    let moved: Vec<V3> = pos.iter().map(|p| r.transform.apply(*p)).collect();
    if mean_dist(&moved, &tgrid, 0.05) < mean_dist(pos, &tgrid, 0.05)
        && (0.7..1.4).contains(&r.transform.scale)
    {
        *pos = moved;
    }
    let ref_normals = tri_normals(pos, indices);
    let sharp_before = sharp_pct(pos, indices);
    // 2-3. Esnek turlar.
    let nb = neighbors(n, indices);
    for k in 0..o.rounds {
        let t = k as f64 / (o.rounds - 1).max(1) as f64;
        let max_d = o.max_dist_start + t * (o.max_dist_end - o.max_dist_start);
        let smooth = (o.smooth_start as f64 + t * (o.smooth_end as f64 - o.smooth_start as f64))
            .round() as usize;
        let mut field = vec![[0.0; 3]; n];
        let mut weight = vec![0.0; n];
        // Eşleşme yalnız normalleri aynı yöne bakanlar arasında: ince yaprak kaslarda iki yüz aynı hedef yüze çekilip
        // kas çökmesin (13 Ara 2026 ilk denemede hacim 0,07-0,4'e düşüyordu).
        let p32: Vec<[f32; 3]> = pos.iter().map(|p| p.map(|x| x as f32)).collect();
        let vn: Vec<V3> = crate::simplify::normals(&p32, indices)
            .iter()
            .map(|n| n.map(f64::from))
            .collect();
        let agree = |a: V3, b: V3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2] > NORMAL_AGREE;
        // İleri.
        for v in 0..n {
            let hit = tgrid
                .k_nearest(pos[v], K, max_d)
                .into_iter()
                .find(|(j, _)| agree(vn[v], target_normals[*j]));
            if let Some((j, _)) = hit {
                let q = target[j];
                for i in 0..3 {
                    field[v][i] += q[i] - pos[v][i];
                }
                weight[v] += 1.0;
            }
        }
        // Geri: hedef noktası en yakın şablon köşesini kendine çeker.
        let sgrid = Grid::new(pos.clone(), 0.004);
        let mut back = vec![[0.0; 3]; n];
        let mut bw = vec![0.0; n];
        for (j, q) in target.iter().enumerate() {
            let hit = sgrid
                .k_nearest(*q, K, max_d)
                .into_iter()
                .find(|(v, _)| agree(vn[*v], target_normals[j]));
            if let Some((v, _)) = hit {
                for i in 0..3 {
                    back[v][i] += q[i] - pos[v][i];
                }
                bw[v] += 1.0;
            }
        }
        for v in 0..n {
            if bw[v] > 0.0 {
                for i in 0..3 {
                    field[v][i] += back[v][i] / bw[v];
                }
                weight[v] += 1.0;
            }
            if weight[v] > 0.0 {
                field[v] = field[v].map(|x| x / weight[v]);
                weight[v] = 1.0;
            }
        }
        smooth_field(&mut field, &mut weight, &nb, smooth);
        for v in 0..n {
            for i in 0..3 {
                pos[v][i] += o.step * field[v][i];
            }
        }
    }
    // 4. Hafif Taubin.
    taubin(pos, &nb, 5);
    let sgrid = Grid::new(pos.clone(), 0.004);
    FitReport {
        fwd_before_mm: fwd_before,
        fwd_after_mm: mean_dist(pos, &tgrid, 0.05) * 1000.0,
        back_after_mm: mean_dist(target, &sgrid, 0.05) * 1000.0,
        volume_ratio: volume(pos, indices) / vol_before.max(1e-12),
        flipped_pct: flipped_pct(&ref_normals, &tri_normals(pos, indices)),
        sharp_before_pct: sharp_before,
        sharp_after_pct: sharp_pct(pos, indices),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kare ızgara küre: ikosahedron yerine UV küre (kapalı değil ama test için yeterli komşuluk).
    fn sphere(r: f64, c: V3, rings: usize, segs: usize) -> (Vec<V3>, Vec<u32>) {
        let mut pos = vec![[c[0], c[1], c[2] + r]];
        for i in 1..rings {
            let th = std::f64::consts::PI * i as f64 / rings as f64;
            for j in 0..segs {
                let ph = 2.0 * std::f64::consts::PI * j as f64 / segs as f64;
                pos.push([
                    c[0] + r * th.sin() * ph.cos(),
                    c[1] + r * th.sin() * ph.sin(),
                    c[2] + r * th.cos(),
                ]);
            }
        }
        pos.push([c[0], c[1], c[2] - r]);
        let mut idx = Vec::new();
        let ring = |i: usize, j: usize| (1 + (i - 1) * segs + j % segs) as u32;
        for j in 0..segs {
            idx.extend([0, ring(1, j), ring(1, j + 1)]);
        }
        for i in 1..rings - 1 {
            for j in 0..segs {
                let (a, b, c2, d) = (
                    ring(i, j),
                    ring(i, j + 1),
                    ring(i + 1, j),
                    ring(i + 1, j + 1),
                );
                idx.extend([a, c2, b, b, c2, d]);
            }
        }
        let last = (pos.len() - 1) as u32;
        for j in 0..segs {
            idx.extend([ring(rings - 1, j + 1), ring(rings - 1, j), last]);
        }
        (pos, idx)
    }

    #[test]
    fn sphere_fits_to_ellipsoid_target() {
        // Şablon: 2 cm küre; hedef: x'te 1,3 kat uzun, biraz kaymış elipsoid yüzeyi (gürültülü).
        let (mut pos, idx) = sphere(0.02, [0.0; 3], 16, 24);
        let (tpos, _) = sphere(0.02, [0.0; 3], 40, 60);
        let target: Vec<V3> = tpos
            .iter()
            .enumerate()
            .map(|(k, p)| {
                let noise = ((k * 7919) % 13) as f64 / 13.0 * 0.0006 - 0.0003;
                [p[0] * 1.3 + 0.003 + noise, p[1] + noise, p[2]]
            })
            .collect();
        // Elipsoid normali (kayma ve gürültü ihmal): (x/1,3², y, z) yönü.
        let normals: Vec<V3> = tpos
            .iter()
            .map(|p| {
                let n = [p[0] / 1.3, p[1], p[2]];
                let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-12);
                n.map(|x| x / l)
            })
            .collect();
        let rep = fit(&mut pos, &idx, &target, &normals, &FitOptions::default());
        assert!(rep.fwd_after_mm < 1.0, "ileri {:.2} mm", rep.fwd_after_mm);
        // Geri ölçü köşeye uzaklık (yüzeye değil): şablon köşeleri ~6 mm aralıklı, ~2 mm doğal.
        assert!(rep.back_after_mm < 2.5, "geri {:.2} mm", rep.back_after_mm);
        assert!(rep.fwd_after_mm < rep.fwd_before_mm);
    }

    #[test]
    fn fold_measures() {
        let (pos, idx) = sphere(0.02, [0.0; 3], 16, 24);
        // Pürüzsüz küre: keskin kenar yok, ters dönen yok.
        assert_eq!(sharp_pct(&pos, &idx), 0.0);
        let n = tri_normals(&pos, &idx);
        assert_eq!(flipped_pct(&n, &n), 0.0);
        // Bir köşeyi merkezin öbür yanına çekince çevresi katlanır.
        let mut bent = pos.clone();
        bent[100] = bent[100].map(|x| -0.5 * x);
        assert!(sharp_pct(&bent, &idx) > 0.5);
        let f = flipped_pct(&n, &tri_normals(&bent, &idx));
        assert!(f > 0.0 && f < 5.0, "{f}");
    }

    #[test]
    fn taubin_keeps_size() {
        let (mut pos, idx) = sphere(0.02, [0.0; 3], 16, 24);
        let nb = neighbors(pos.len(), &idx);
        taubin(&mut pos, &nb, 10);
        let r = pos
            .iter()
            .map(|p| (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt())
            .sum::<f64>()
            / pos.len() as f64;
        assert!((r - 0.02).abs() < 0.0015, "yarıçap {r}");
    }
}
