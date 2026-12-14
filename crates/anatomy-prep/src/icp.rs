//! Nokta bulutu hizalama: kırpılmış ICP (iterative closest point), saf Rust, bağımlılıksız.
//!
//! Kullanım: VHF bacak setinin pelvisi HRA kadın pelvisinin üstüne oturtulur; bulunan dönüşüm bacak
//! setinin tüm parçalarına uygulanır (iki set aynı kadından, Visible Human Female).
//! - Her turda kaynağın her noktasına hedefte en yakın nokta bulunur (ızgara araması);
//! - en uzak `trim` oranındaki eşleşme atılır (iki setin kapsamı birebir aynı değil);
//! - kalan eşleşmelerden kapalı formda en iyi benzerlik dönüşümü: Horn 1987 (birim kuaterniyon),
//!   isteğe bağlı tekdüze ölçek.

use std::collections::HashMap;

pub type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub(crate) fn dist2(a: V3, b: V3) -> f64 {
    let d = sub(a, b);
    dot(d, d)
}
pub(crate) fn centroid(p: &[V3]) -> V3 {
    let n = p.len() as f64;
    let mut c = [0.0; 3];
    for x in p {
        for i in 0..3 {
            c[i] += x[i] / n;
        }
    }
    c
}

/// x -> scale * R x + t
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Similarity {
    pub scale: f64,
    pub rot: [[f64; 3]; 3],
    pub trans: V3,
}

impl Similarity {
    pub const IDENTITY: Similarity = Similarity {
        scale: 1.0,
        rot: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        trans: [0.0; 3],
    };

    pub fn apply(&self, p: V3) -> V3 {
        let r = &self.rot;
        [0, 1, 2].map(|i| self.scale * dot(r[i], p) + self.trans[i])
    }

    /// Ters dönüşüm: x = (R^T (y - t)) / s.
    pub fn inverse(&self) -> Similarity {
        let r = &self.rot;
        let rt = [0, 1, 2].map(|i| [r[0][i], r[1][i], r[2][i]]);
        let s = 1.0 / self.scale;
        let t = [0, 1, 2].map(|i| -s * dot(rt[i], self.trans));
        Similarity {
            scale: s,
            rot: rt,
            trans: t,
        }
    }

    /// Önce `other`, sonra `self`: x -> self(other(x)).
    pub fn compose(&self, other: &Similarity) -> Similarity {
        let mut rot = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                rot[i][j] = (0..3).map(|k| self.rot[i][k] * other.rot[k][j]).sum();
            }
        }
        Similarity {
            scale: self.scale * other.scale,
            rot,
            trans: self.apply(other.trans),
        }
    }

    /// Dönme açısı (derece), rapor için.
    pub fn angle_deg(&self) -> f64 {
        let tr = self.rot[0][0] + self.rot[1][1] + self.rot[2][2];
        ((tr - 1.0) / 2.0).clamp(-1.0, 1.0).acos().to_degrees()
    }
}

/// `src[i]` -> `dst[i]` eşleşmelerini en iyi taşıyan benzerlik dönüşümü (Horn 1987).
/// `with_scale` false ise ölçek 1.
pub fn horn(src: &[V3], dst: &[V3], with_scale: bool) -> Similarity {
    assert!(src.len() == dst.len() && src.len() >= 3);
    let (cs, cd) = (centroid(src), centroid(dst));
    // Çapraz kovaryans S[a][b] = Σ s_a d_b
    let mut s = [[0.0f64; 3]; 3];
    for (p, q) in src.iter().zip(dst) {
        let (p, q) = (sub(*p, cs), sub(*q, cd));
        for a in 0..3 {
            for b in 0..3 {
                s[a][b] += p[a] * q[b];
            }
        }
    }
    let [[sxx, sxy, sxz], [syx, syy, syz], [szx, szy, szz]] = s;
    let n = [
        [sxx + syy + szz, syz - szy, szx - sxz, sxy - syx],
        [syz - szy, sxx - syy - szz, sxy + syx, szx + sxz],
        [szx - sxz, sxy + syx, -sxx + syy - szz, syz + szy],
        [sxy - syx, szx + sxz, syz + szy, -sxx - syy + szz],
    ];
    let q = largest_eigenvector(n);
    let rot = quat_to_matrix(q);
    let scale = if with_scale {
        let (mut num, mut den) = (0.0, 0.0);
        for (p, d) in src.iter().zip(dst) {
            let p = sub(*p, cs);
            let rp = [0, 1, 2].map(|i| dot(rot[i], p));
            num += dot(sub(*d, cd), rp);
            den += dot(p, p);
        }
        num / den
    } else {
        1.0
    };
    let rc = [0, 1, 2].map(|i| scale * dot(rot[i], cs));
    Similarity {
        scale,
        rot,
        trans: sub(cd, rc),
    }
}

/// (w, x, y, z) birim kuaterniyon -> dönme matrisi.
fn quat_to_matrix(q: [f64; 4]) -> [[f64; 3]; 3] {
    let [w, x, y, z] = q;
    [
        [
            w * w + x * x - y * y - z * z,
            2.0 * (x * y - w * z),
            2.0 * (x * z + w * y),
        ],
        [
            2.0 * (x * y + w * z),
            w * w - x * x + y * y - z * z,
            2.0 * (y * z - w * x),
        ],
        [
            2.0 * (x * z - w * y),
            2.0 * (y * z + w * x),
            w * w - x * x - y * y + z * z,
        ],
    ]
}

/// Simetrik 4x4 matrisin en büyük özdeğerine ait birim özvektör (dönüşlü Jacobi).
// İki satırı aynı anda döndürür: indeksli döngü formülü olduğu gibi gösterir.
#[allow(clippy::needless_range_loop)]
fn largest_eigenvector(mut a: [[f64; 4]; 4]) -> [f64; 4] {
    let mut v = [[0.0; 4]; 4];
    for (i, row) in v.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    for _ in 0..100 {
        let off: f64 = (0..4)
            .flat_map(|i| (0..4).filter(move |j| *j != i).map(move |j| (i, j)))
            .map(|(i, j)| a[i][j] * a[i][j])
            .sum();
        if off < 1e-30 {
            break;
        }
        for p in 0..4 {
            for q in p + 1..4 {
                if a[p][q].abs() < 1e-300 {
                    continue;
                }
                let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let t = if theta == 0.0 { 1.0 } else { t };
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for k in 0..4 {
                    let (akp, akq) = (a[k][p], a[k][q]);
                    a[k][p] = c * akp - s * akq;
                    a[k][q] = s * akp + c * akq;
                }
                for k in 0..4 {
                    let (apk, aqk) = (a[p][k], a[q][k]);
                    a[p][k] = c * apk - s * aqk;
                    a[q][k] = s * apk + c * aqk;
                }
                for row in v.iter_mut() {
                    let (vkp, vkq) = (row[p], row[q]);
                    row[p] = c * vkp - s * vkq;
                    row[q] = s * vkp + c * vkq;
                }
            }
        }
    }
    let best = (0..4).max_by(|&i, &j| a[i][i].total_cmp(&a[j][j])).unwrap();
    let e = [v[0][best], v[1][best], v[2][best], v[3][best]];
    let n = dot4(e, e).sqrt();
    e.map(|x| x / n)
}

fn dot4(a: [f64; 4], b: [f64; 4]) -> f64 {
    (0..4).map(|i| a[i] * b[i]).sum()
}

/// Düzgün ızgarada en yakın nokta araması.
pub struct Grid {
    cell: f64,
    cells: HashMap<[i64; 3], Vec<u32>>,
    points: Vec<V3>,
}

impl Grid {
    pub fn new(points: Vec<V3>, cell: f64) -> Grid {
        let mut cells: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
        for (i, p) in points.iter().enumerate() {
            cells.entry(Self::key(*p, cell)).or_default().push(i as u32);
        }
        Grid {
            cell,
            cells,
            points,
        }
    }

    fn key(p: V3, cell: f64) -> [i64; 3] {
        p.map(|x| (x / cell).floor() as i64)
    }

    /// En yakın `k` nokta (sıra, uzaklık²), yakından uzağa; `max_dist` içindekiler.
    pub fn k_nearest(&self, p: V3, k: usize, max_dist: f64) -> Vec<(usize, f64)> {
        let c = Self::key(p, self.cell);
        let rings = (max_dist / self.cell).ceil() as i64 + 1;
        let mut found: Vec<(usize, f64)> = Vec::new();
        for r in 0..=rings {
            for dx in -r..=r {
                for dy in -r..=r {
                    for dz in -r..=r {
                        if dx.abs().max(dy.abs()).max(dz.abs()) != r {
                            continue;
                        }
                        let Some(ids) = self.cells.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) else {
                            continue;
                        };
                        for &i in ids {
                            found.push((i as usize, dist2(p, self.points[i as usize])));
                        }
                    }
                }
            }
            if found.len() >= k {
                found.sort_by(|a, b| a.1.total_cmp(&b.1));
                found.truncate(k);
                let reach = r as f64 * self.cell;
                if found[k - 1].1 <= reach * reach {
                    break;
                }
            }
        }
        found.sort_by(|a, b| a.1.total_cmp(&b.1));
        found.retain(|x| x.1 <= max_dist * max_dist);
        found.truncate(k);
        found
    }

    /// `new`'e verilen dizideki `i`. nokta.
    pub fn point(&self, i: usize) -> V3 {
        self.points[i]
    }

    /// En yakın nokta ve uzaklığın karesi; `max_dist` içinde yoksa None.
    pub fn nearest(&self, p: V3, max_dist: f64) -> Option<(V3, f64)> {
        self.nearest_index(p, max_dist)
            .map(|(i, d)| (self.points[i], d))
    }

    /// En yakın noktanın sırası (`new`'e verilen dizide) ve uzaklığın karesi.
    pub fn nearest_index(&self, p: V3, max_dist: f64) -> Option<(usize, f64)> {
        let k = Self::key(p, self.cell);
        let rings = (max_dist / self.cell).ceil() as i64 + 1;
        let mut best: Option<(usize, f64)> = None;
        for r in 0..=rings {
            for dx in -r..=r {
                for dy in -r..=r {
                    for dz in -r..=r {
                        if dx.abs().max(dy.abs()).max(dz.abs()) != r {
                            continue; // yalnız bu halkanın kabuğu
                        }
                        let Some(ids) = self.cells.get(&[k[0] + dx, k[1] + dy, k[2] + dz]) else {
                            continue;
                        };
                        for &i in ids {
                            let q = self.points[i as usize];
                            let d = dist2(p, q);
                            if best.is_none_or(|b| d < b.1) {
                                best = Some((i as usize, d));
                            }
                        }
                    }
                }
            }
            // Sonraki halkadaki her nokta en az r * cell uzakta.
            if let Some(b) = best {
                let reach = r as f64 * self.cell;
                if b.1 <= reach * reach {
                    break;
                }
            }
        }
        best.filter(|b| b.1 <= max_dist * max_dist)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct IcpOptions {
    pub iterations: usize,
    /// Her turda atılan en uzak eşleşme oranı (0..1).
    pub trim: f64,
    pub with_scale: bool,
    /// Bundan uzak eşleşme hiç kurulmaz (metre).
    pub max_dist: f64,
    /// Izgara hücresi (metre).
    pub cell: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct IcpResult {
    pub transform: Similarity,
    /// Tutulan (kırpılmamış) eşleşmelerin kök ortalama kare uzaklığı (metre).
    pub rms: f64,
    /// Kırpmadan önce eşleşmelerin ortanca uzaklığı (metre).
    pub median: f64,
    pub iterations: usize,
    pub pairs: usize,
}

/// `src`'yi `dst`'ye hizalar. Başlangıç: ağırlık merkezleri çakıştırılır (dönme yok).
pub fn icp(src: &[V3], dst: Vec<V3>, o: IcpOptions) -> IcpResult {
    let (cs, cd) = (centroid(src), centroid(&dst));
    let init = Similarity {
        trans: sub(cd, cs),
        ..Similarity::IDENTITY
    };
    icp_from(src, dst, o, init)
}

/// `icp`, ama verilen başlangıç dönüşümünden (ör. komşu omurun sonucu).
pub fn icp_from(src: &[V3], dst: Vec<V3>, o: IcpOptions, init: Similarity) -> IcpResult {
    let mut t = init;
    let grid = Grid::new(dst, o.cell);
    let mut last_rms = f64::INFINITY;
    let mut result = IcpResult {
        transform: t,
        rms: f64::INFINITY,
        median: f64::INFINITY,
        iterations: 0,
        pairs: 0,
    };
    for it in 1..=o.iterations {
        let mut pairs: Vec<(f64, V3, V3)> = src
            .iter()
            .filter_map(|p| {
                grid.nearest(t.apply(*p), o.max_dist)
                    .map(|(q, d)| (d, *p, q))
            })
            .collect();
        if pairs.len() < 3 {
            break;
        }
        pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
        let median = pairs[pairs.len() / 2].0.sqrt();
        let keep = ((pairs.len() as f64) * (1.0 - o.trim)).round().max(3.0) as usize;
        pairs.truncate(keep);
        let (s, d): (Vec<V3>, Vec<V3>) = pairs.iter().map(|x| (x.1, x.2)).unzip();
        t = horn(&s, &d, o.with_scale);
        let rms = (s
            .iter()
            .zip(&d)
            .map(|(p, q)| dist2(t.apply(*p), *q))
            .sum::<f64>()
            / s.len() as f64)
            .sqrt();
        result = IcpResult {
            transform: t,
            rms,
            median,
            iterations: it,
            pairs: keep,
        };
        if (last_rms - rms).abs() < 1e-9 {
            break;
        }
        last_rms = rms;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Belirlenimci sözde rasgele [0, 1).
    fn lcg(seed: &mut u64) -> f64 {
        *seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (*seed >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Kapalı, simetrisiz yamrı bir elipsoidin yüzeyinden noktalar (kemik gibi: ICP kayamasın).
    fn surface(n: usize, seed: &mut u64) -> Vec<V3> {
        (0..n)
            .map(|_| {
                let th = (1.0 - 2.0 * lcg(seed)).acos();
                let ph = lcg(seed) * std::f64::consts::TAU;
                let r = 1.0 + 0.3 * (2.0 * th).sin() * (3.0 * ph).cos() + 0.2 * th.cos();
                [
                    0.15 * r * th.sin() * ph.cos(),
                    0.10 * r * th.sin() * ph.sin(),
                    0.07 * r * th.cos(),
                ]
            })
            .collect()
    }

    fn known() -> Similarity {
        // Z etrafında 8°, X etrafında 5°, ölçek 1.02, öteleme birkaç cm.
        let (a, b) = (8f64.to_radians(), 5f64.to_radians());
        let rz = [
            [a.cos(), -a.sin(), 0.0],
            [a.sin(), a.cos(), 0.0],
            [0.0, 0.0, 1.0],
        ];
        let rx = [
            [1.0, 0.0, 0.0],
            [0.0, b.cos(), -b.sin()],
            [0.0, b.sin(), b.cos()],
        ];
        let mut rot = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                rot[i][j] = (0..3).map(|k| rz[i][k] * rx[k][j]).sum();
            }
        }
        Similarity {
            scale: 1.02,
            rot,
            trans: [0.03, -0.02, 0.05],
        }
    }

    fn assert_close(a: &Similarity, b: &Similarity, tol: f64) {
        assert!((a.scale - b.scale).abs() < tol, "{a:?} {b:?}");
        for i in 0..3 {
            assert!((a.trans[i] - b.trans[i]).abs() < tol, "{a:?} {b:?}");
            for j in 0..3 {
                assert!((a.rot[i][j] - b.rot[i][j]).abs() < tol, "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn horn_recovers_exact_transform() {
        let mut seed = 1;
        let src = surface(200, &mut seed);
        let t = known();
        let dst: Vec<V3> = src.iter().map(|p| t.apply(*p)).collect();
        assert_close(&horn(&src, &dst, true), &t, 1e-9);
        let rigid = Similarity { scale: 1.0, ..t };
        let dst: Vec<V3> = src.iter().map(|p| rigid.apply(*p)).collect();
        assert_close(&horn(&src, &dst, false), &rigid, 1e-9);
    }

    #[test]
    fn inverse_and_compose() {
        let t = known();
        let p = [0.1, -0.2, 0.3];
        let back = t.inverse().apply(t.apply(p));
        let both = t.compose(&t.inverse()).apply(p);
        for i in 0..3 {
            assert!((back[i] - p[i]).abs() < 1e-12);
            assert!((both[i] - p[i]).abs() < 1e-12);
        }
        let twice = t.compose(&t).apply(p);
        let seq = t.apply(t.apply(p));
        for i in 0..3 {
            assert!((twice[i] - seq[i]).abs() < 1e-12);
        }
    }

    #[test]
    fn grid_nearest_matches_brute_force() {
        let mut seed = 7;
        let pts = surface(500, &mut seed);
        let grid = Grid::new(pts.clone(), 0.01);
        for _ in 0..100 {
            let p = [
                lcg(&mut seed) * 0.3,
                lcg(&mut seed) * 0.2,
                lcg(&mut seed) * 0.1,
            ];
            let brute = pts
                .iter()
                .map(|q| dist2(p, *q))
                .fold(f64::INFINITY, f64::min);
            let (_, d) = grid.nearest(p, 1.0).unwrap();
            assert!((d - brute).abs() < 1e-15);
        }
        assert!(grid.nearest([5.0, 5.0, 5.0], 0.1).is_none());
        // k en yakın da kaba kuvvetle aynı
        for _ in 0..30 {
            let p = [
                lcg(&mut seed) * 0.3,
                lcg(&mut seed) * 0.2,
                lcg(&mut seed) * 0.1,
            ];
            let mut all: Vec<f64> = pts.iter().map(|q| dist2(p, *q)).collect();
            all.sort_by(f64::total_cmp);
            let got: Vec<f64> = grid.k_nearest(p, 7, 1.0).into_iter().map(|x| x.1).collect();
            assert_eq!(got.len(), 7);
            for (g, b) in got.iter().zip(&all) {
                assert!((g - b).abs() < 1e-15);
            }
        }
    }

    /// Farklı örneklenmiş iki bulut (aynı yüzey) + kaynakta hedefte olmayan fazladan parça.
    #[test]
    fn icp_aligns_resampled_cloud_with_outliers() {
        let mut seed = 42;
        let t = known();
        let dst: Vec<V3> = surface(8_000, &mut seed)
            .iter()
            .map(|p| t.apply(*p))
            .collect();
        let mut src = surface(1_000, &mut seed);
        // %10 fazlalık: hedefte karşılığı yok (kırpma bunu atmalı)
        src.extend((0..100).map(|_| [0.2 + lcg(&mut seed) * 0.03, lcg(&mut seed) * 0.05, 0.0]));
        let r = icp(
            &src,
            dst,
            IcpOptions {
                iterations: 100,
                trim: 0.15,
                with_scale: true,
                max_dist: 0.1,
                cell: 0.01,
            },
        );
        // Hedefte noktalar ~4 mm aralıklı: kusursuz hizada bile en yakın nokta ~2 mm ötede.
        assert!(r.rms < 0.004, "{r:?}");
        assert_close(&r.transform, &t, 0.01);
    }
}
