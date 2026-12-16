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

/// Hücre anahtarı (üç tam sayı) için hızlı karma (FxHash çarpımı). Izgara yalnız `get` ile okunur, hiç dolaşılmaz:
/// karma sonucu değiştirmez, yalnız hızı (15 Ara 2026).
#[derive(Default, Clone, Copy)]
struct CellHasher(u64);

impl std::hash::Hasher for CellHasher {
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes.chunks(8) {
            let mut w = [0; 8];
            w[..b.len()].copy_from_slice(b);
            self.0 = (self.0.rotate_left(5) ^ u64::from_le_bytes(w)).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }
    fn write_usize(&mut self, _: usize) {} // dizi boyu hep 3
    fn finish(&self) -> u64 {
        self.0.rotate_left(26) // tablo alt bitleri de kullanır, çarpımın iyi karışan bitleri üsttekiler
    }
}

type Cells = HashMap<[i64; 3], Vec<u32>, std::hash::BuildHasherDefault<CellHasher>>;

/// Düzgün ızgarada en yakın nokta araması.
pub struct Grid {
    cell: f64,
    cells: Cells,
    /// Dolu hücrelerin sınır kutusu (dahil): dışındaki hücreler aranmaz.
    lo: [i64; 3],
    hi: [i64; 3],
    points: Vec<V3>,
}

impl Grid {
    pub fn new(points: Vec<V3>, cell: f64) -> Grid {
        let mut cells = Cells::default();
        let (mut lo, mut hi) = ([i64::MAX; 3], [i64::MIN; 3]);
        for (i, p) in points.iter().enumerate() {
            let k = Self::key(*p, cell);
            for a in 0..3 {
                lo[a] = lo[a].min(k[a]);
                hi[a] = hi[a].max(k[a]);
            }
            cells.entry(k).or_default().push(i as u32);
        }
        Grid {
            cell,
            cells,
            lo,
            hi,
            points,
        }
    }

    fn key(p: V3, cell: f64) -> [i64; 3] {
        p.map(|x| (x / cell).floor() as i64)
    }

    /// `p`'nin `c` hücresinden `d` hücre ötedeki dilime eksen boyunca uzaklığının karesi. Yuvarlama payı (1e-9)
    /// düşülür: gerçek uzaklıktan asla büyük çıkmaz.
    fn gap2(&self, p: f64, c: i64, d: i64) -> f64 {
        let g = match d {
            0 => return 0.0,
            1.. => (c + d) as f64 * self.cell - p,
            _ => p - (c + d + 1) as f64 * self.cell,
        };
        (g - 1e-9).max(0.0).powi(2)
    }

    /// `p`'nin hücresi çevresindeki `r`. halkanın (kabuk) dolu hücreleri; dx, dy, dz artan sırada: eş uzaklıkta seçilen
    /// noktayı bu sıra belirler, değiştirme. `visit` güncel sınırı (uzaklık²) döndürür; bütünüyle sınırın ötesinde
    /// kalan hücreye bakılmaz (oradaki hiçbir nokta sonucu değiştiremez).
    #[inline]
    fn ring(&self, p: V3, r: i64, mut bound: f64, mut visit: impl FnMut(&[u32]) -> f64) {
        let c = Self::key(p, self.cell);
        let range = |a: usize| {
            (-r).max(self.lo[a].saturating_sub(c[a]))..=r.min(self.hi[a].saturating_sub(c[a]))
        };
        let dzs = range(2);
        for dx in range(0) {
            let gx = self.gap2(p[0], c[0], dx);
            if gx > bound {
                continue;
            }
            for dy in range(1) {
                let gxy = gx + self.gap2(p[1], c[1], dy);
                if gxy > bound {
                    continue;
                }
                // Yan yüz değilse yalnız alt ve üst kapak.
                let side = dx.abs() == r || dy.abs() == r;
                let mut dz = if side { *dzs.start() } else { -r };
                while dz <= r.min(*dzs.end()) {
                    if dzs.contains(&dz) && gxy + self.gap2(p[2], c[2], dz) <= bound {
                        if let Some(ids) = self.cells.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) {
                            bound = visit(ids);
                        }
                    }
                    dz += if side { 1 } else { 2 * r };
                }
            }
        }
    }

    /// En yakın `k` nokta (sıra, uzaklık²), yakından uzağa; `max_dist` içindekiler.
    pub fn k_nearest(&self, p: V3, k: usize, max_dist: f64) -> Vec<(usize, f64)> {
        let rings = (max_dist / self.cell).ceil() as i64 + 1;
        let mut found: Vec<(usize, f64)> = Vec::new();
        for r in 0..=rings {
            // Önceki halkalardan `k` aday varsa sıralı duruyorlar: en uzağından öte hücre sonucu değiştirmez.
            let bound = if found.len() >= k { found[k - 1].1 } else { f64::INFINITY };
            self.ring(p, r, bound, |ids| {
                found.extend(ids.iter().map(|&i| (i as usize, dist2(p, self.points[i as usize]))));
                bound
            });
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
        let rings = (max_dist / self.cell).ceil() as i64 + 1;
        let mut best: Option<(usize, f64)> = None;
        for r in 0..=rings {
            self.ring(p, r, best.map_or(f64::INFINITY, |b| b.1), |ids| {
                for &i in ids {
                    let d = dist2(p, self.points[i as usize]);
                    if best.is_none_or(|b| d < b.1) {
                        best = Some((i as usize, d));
                    }
                }
                best.map_or(f64::INFINITY, |b| b.1)
            });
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
    // En yakın nokta araması paralel; öbekler sırayla birleşir, toplamlar aynı sırayla alınır (sonuç bit bit aynı).
    // Öbek, iş parçacığından çok: uzak noktanın araması kat kat pahalı.
    let chunks: Vec<&[V3]> = src.chunks(src.len().div_ceil(48).max(1)).collect();
    let mut last_rms = f64::INFINITY;
    let mut result = IcpResult {
        transform: t,
        rms: f64::INFINITY,
        median: f64::INFINITY,
        iterations: 0,
        pairs: 0,
    };
    for it in 1..=o.iterations {
        let mut pairs: Vec<(f64, V3, V3)> = crate::par::map(&chunks, |_| 1, |c| {
            c.iter()
                .filter_map(|p| grid.nearest(t.apply(*p), o.max_dist).map(|(q, d)| (d, *p, q)))
                .collect::<Vec<_>>()
        })
        .concat();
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

    /// Hızlandırmadan (15 Ara 2026) önceki arama: yeni kod bununla son bitine kadar aynı olmalı.
    struct OldGrid {
        cell: f64,
        cells: HashMap<[i64; 3], Vec<u32>>,
        points: Vec<V3>,
    }

    impl OldGrid {
        fn new(points: Vec<V3>, cell: f64) -> OldGrid {
            let mut cells: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
            for (i, p) in points.iter().enumerate() {
                cells.entry(Grid::key(*p, cell)).or_default().push(i as u32);
            }
            OldGrid { cell, cells, points }
        }

        fn ring(&self, r: i64, p: V3) -> Vec<(usize, f64)> {
            let c = Grid::key(p, self.cell);
            let mut out = Vec::new();
            for dx in -r..=r {
                for dy in -r..=r {
                    for dz in -r..=r {
                        if dx.abs().max(dy.abs()).max(dz.abs()) == r {
                            for &i in self.cells.get(&[c[0] + dx, c[1] + dy, c[2] + dz]).into_iter().flatten() {
                                out.push((i as usize, dist2(p, self.points[i as usize])));
                            }
                        }
                    }
                }
            }
            out
        }

        fn k_nearest(&self, p: V3, k: usize, max_dist: f64) -> Vec<(usize, f64)> {
            let mut found = Vec::new();
            for r in 0..=(max_dist / self.cell).ceil() as i64 + 1 {
                found.extend(self.ring(r, p));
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

        fn nearest_index(&self, p: V3, max_dist: f64) -> Option<(usize, f64)> {
            let mut best: Option<(usize, f64)> = None;
            for r in 0..=(max_dist / self.cell).ceil() as i64 + 1 {
                for (i, d) in self.ring(r, p) {
                    if best.is_none_or(|b| d < b.1) {
                        best = Some((i, d));
                    }
                }
                let reach = r as f64 * self.cell;
                if best.is_some_and(|b| b.1 <= reach * reach) {
                    break;
                }
            }
            best.filter(|b| b.1 <= max_dist * max_dist)
        }
    }

    /// Kafes noktaları (bol eş uzaklık, yinelenen nokta) ve kutunun dışındaki sorgular dahil.
    #[test]
    fn grid_matches_old_search() {
        let mut seed = 5;
        let snap = |p: V3| p.map(|x| (x * 250.0).round() / 250.0);
        let pts: Vec<V3> = surface(3000, &mut seed).into_iter().map(snap).collect();
        let (new, old) = (Grid::new(pts.clone(), 0.01), OldGrid::new(pts, 0.01));
        for i in 0..1500 {
            let mut q = [0, 1, 2].map(|_| (lcg(&mut seed) - 0.5) * 0.5);
            if i % 2 == 0 {
                q = snap(q);
            }
            for max in [0.02, 0.12] {
                assert_eq!(new.nearest_index(q, max), old.nearest_index(q, max));
                assert_eq!(new.k_nearest(q, 8, max), old.k_nearest(q, 8, max));
            }
        }
        assert_eq!(Grid::new(Vec::new(), 0.01).nearest_index([0.0; 3], 0.1), None);
    }

    /// Paralel ICP, aynı adımların tek iş parçacığındaki haliyle (eski arama) bit bit aynı.
    #[test]
    fn parallel_icp_is_bit_identical() {
        let mut seed = 9;
        let (src, dst) = (surface(1501, &mut seed), surface(4000, &mut seed));
        let o = IcpOptions { iterations: 40, trim: 0.2, with_scale: true, max_dist: 0.05, cell: 0.01 };
        let init = Similarity { trans: [0.004, -0.003, 0.002], ..Similarity::IDENTITY };
        let new = icp_from(&src, dst.clone(), o, init);
        let grid = OldGrid::new(dst, o.cell);
        let (mut t, mut rms) = (init, f64::INFINITY);
        for _ in 0..new.iterations {
            let mut pairs: Vec<(f64, V3, V3)> = src
                .iter()
                .filter_map(|p| {
                    grid.nearest_index(t.apply(*p), o.max_dist).map(|(i, d)| (d, *p, grid.points[i]))
                })
                .collect();
            pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
            pairs.truncate(((pairs.len() as f64) * (1.0 - o.trim)).round() as usize);
            let (s, d): (Vec<V3>, Vec<V3>) = pairs.iter().map(|x| (x.1, x.2)).unzip();
            t = horn(&s, &d, o.with_scale);
            let sum: f64 = s.iter().zip(&d).map(|(p, q)| dist2(t.apply(*p), *q)).sum();
            rms = (sum / s.len() as f64).sqrt();
        }
        assert!(new.iterations > 1);
        assert_eq!((new.transform, new.rms), (t, rms));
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
