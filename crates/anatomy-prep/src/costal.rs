//! Kostal kıkırdaklar, kadının kendi BT'sinden (docs/veri-kaynaklari.md 3.7).
//!
//! BT'ye bakılarak (13 Ara 2026): kıkırdak ham ~1130 (HU ~110, ham = HU + 1024 varsayımıyla), kalp/kan ~1050,
//! yağ ~920; gürültü ss ~20-30. 3x3x3 ortalamadan sonra 1095 eşiği kıkırdağı ön göğüs duvarında temiz veriyor;
//! derinde (kalp, karaciğer) seyrek gürültü noktaları var. Yöntem:
//! 1. Kaburga ve sternum (BoneHub) voksele çevrilir, 2 voksel genişletilip dışarıda bırakılır (kemiğin kısmi
//!    hacim halesi eşiği geçiyor).
//! 2. Her kaburganın ön ucundan (başına en uzak köşe) bölge büyütme, yalnız bir koridorda: ön uçtan hedefe
//!    giden doğru parçasının çevresi. Hedef: 1-7 için sternumun en yakın köşesi; 8-10 için bir üstteki
//!    kıkırdağın koridoru (8-10 kıkırdakları sternuma değil üstteki kıkırdağa bağlanır).
//! 3. Tüm kıkırdaklar aynı anda büyür (yarışmalı): koridorların kesiştiği yerde önce ulaşan alır.
//! 4. Yüzey: yumuşatılmış yoğunluğun eşik izoyüzeyi (`ct::surface_nets`).
//!
//! 11. ve 12. kaburgaların uç kıkırdakları küçük; alınmaz.

use crate::ct;
use anyhow::{ensure, Result};
use std::collections::VecDeque;
use std::path::Path;

/// Yumuşatılmış ham değer eşiği.
pub const THRESHOLD: f32 = 1095.0;
// Bölge büyütmede orta hattan en fazla bu kadar 6-komşu adım (~0,72-1 mm; 30 adım ~2-3 cm: kıkırdak kalınlığı).
/// Orta hat kendisi sınırsız (yol bulunamazsa yalnız tohumlar).
pub const MAX_STEPS: u16 = 30;
/// Kesilen kutunun uçlar ve hedefler çevresindeki payı (mm).
const PAD_MM: f64 = 15.0;
/// Kemik maskesinin genişletilmesi (voksel).
const BONE_DILATE: usize = 2;
/// Tohum: kaburga ucuna bu kadar yakın aday vokseller (mm).
const SEED_MM: f64 = 5.0;

pub type V3 = [f64; 3];

/// LPS mm üçgen ağı.
pub struct Mesh {
    pub pos: Vec<V3>,
    pub idx: Vec<u32>,
}

pub struct Rib {
    /// 1..=10
    pub k: u32,
    pub left: bool,
    pub mesh: Mesh,
}

pub struct Cartilage {
    pub k: u32,
    pub left: bool,
    /// Kaburganın ön ucu ve koridorun hedefi (LPS mm).
    pub tip: V3,
    pub target: V3,
    pub mesh: Mesh,
    pub volume_mm3: f64,
    /// Orta hat hedefe vardı mı (varmadıysa kıkırdak eksik olabilir).
    pub reached: bool,
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn dist2(a: V3, b: V3) -> f64 {
    let d = sub(a, b);
    dot(d, d)
}

/// p'nin [a, b] parçasındaki izdüşüm oranı (0..1'e kırpılmış) ve parçaya uzaklığı.
pub fn segment(p: V3, a: V3, b: V3) -> (f64, f64) {
    let ab = sub(b, a);
    let l2 = dot(ab, ab);
    let t = if l2 > 0.0 {
        (dot(sub(p, a), ab) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let q = [a[0] + t * ab[0], a[1] + t * ab[1], a[2] + t * ab[2]];
    (t, dist2(p, q).sqrt())
}

/// Kaburganın ön ucu: arka ucuna (en arkadaki köşe, LPS'te en büyük y) en uzak köşe.
pub fn rib_tip(m: &Mesh) -> V3 {
    let back = *m.pos.iter().max_by(|a, b| a[1].total_cmp(&b[1])).unwrap();
    *m.pos
        .iter()
        .max_by(|a, b| dist2(**a, back).total_cmp(&dist2(**b, back)))
        .unwrap()
}

/// Kesilen hacim: voksel indeksi (i, j, k) -> LPS mm = (i * sx, j * sy, k * sz).
struct Grid {
    o: [usize; 3],
    n: [usize; 3],
    sp: [f64; 3],
}

impl Grid {
    fn idx(&self, i: usize, j: usize, k: usize) -> usize {
        i + self.n[0] * (j + self.n[1] * k)
    }
    fn mm(&self, i: usize, j: usize, k: usize) -> V3 {
        [
            (self.o[0] + i) as f64 * self.sp[0],
            (self.o[1] + j) as f64 * self.sp[1],
            (self.o[2] + k) as f64 * self.sp[2],
        ]
    }
    fn len(&self) -> usize {
        self.n.iter().product()
    }
}

/// Kapalı ağı voksellere çevirir: her (i, j) sütununda düşey ışının üçgenlerle kesişimleri sıralanır,
/// çiftlerin arası içeri. Sütun merkezi kenarlara denk gelmesin diye çok az kaydırılır.
fn voxelize(mesh: &Mesh, g: &Grid, out: &mut [bool]) {
    let mut hits: Vec<Vec<f64>> = vec![Vec::new(); g.n[0] * g.n[1]];
    let (jx, jy) = (1.3e-4, 2.7e-4);
    for t in mesh.idx.as_chunks::<3>().0 {
        let [a, b, c] = [0, 1, 2].map(|q| mesh.pos[t[q] as usize]);
        let lo = |q: usize| a[q].min(b[q]).min(c[q]);
        let hi = |q: usize| a[q].max(b[q]).max(c[q]);
        let col = |q: usize, v: f64| v / g.sp[q] - g.o[q] as f64;
        let i0 = col(0, lo(0)).ceil().max(0.0) as usize;
        let i1 = (col(0, hi(0)).floor() as i64).min(g.n[0] as i64 - 1);
        let j0 = col(1, lo(1)).ceil().max(0.0) as usize;
        let j1 = (col(1, hi(1)).floor() as i64).min(g.n[1] as i64 - 1);
        if i1 < 0 || j1 < 0 {
            continue;
        }
        let det = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
        if det.abs() < 1e-12 {
            continue;
        }
        for i in i0..=i1 as usize {
            for j in j0..=j1 as usize {
                let x = (g.o[0] + i) as f64 * g.sp[0] + jx;
                let y = (g.o[1] + j) as f64 * g.sp[1] + jy;
                let u = ((x - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (y - a[1])) / det;
                let v = ((b[0] - a[0]) * (y - a[1]) - (x - a[0]) * (b[1] - a[1])) / det;
                if u < 0.0 || v < 0.0 || u + v > 1.0 {
                    continue;
                }
                let z = a[2] + u * (b[2] - a[2]) + v * (c[2] - a[2]);
                hits[i + g.n[0] * j].push(z);
            }
        }
    }
    for i in 0..g.n[0] {
        for j in 0..g.n[1] {
            let h = &mut hits[i + g.n[0] * j];
            h.sort_by(f64::total_cmp);
            for p in h.as_chunks::<2>().0 {
                for k in 0..g.n[2] {
                    let z = (g.o[2] + k) as f64 * g.sp[2];
                    if z >= p[0] && z <= p[1] {
                        out[g.idx(i, j, k)] = true;
                    }
                }
            }
        }
    }
}

/// 6-komşular.
fn neighbors6(
    g: &Grid,
    i: usize,
    j: usize,
    k: usize,
) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
    [
        (-1i64, 0i64, 0i64),
        (1, 0, 0),
        (0, -1, 0),
        (0, 1, 0),
        (0, 0, -1),
        (0, 0, 1),
    ]
    .into_iter()
    .filter_map(move |(a, b, c)| {
        let (x, y, z) = (i as i64 + a, j as i64 + b, k as i64 + c);
        (x >= 0 && y >= 0 && z >= 0 && x < g.n[0] as i64 && y < g.n[1] as i64 && z < g.n[2] as i64)
            .then_some((x as usize, y as usize, z as usize))
    })
}

pub fn segment_all(
    ct_path: &Path,
    ribs: &[Rib],
    sternum: &Mesh,
    others: &[Mesh],
) -> Result<Vec<Cartilage>> {
    // Uçlar ve hedefler (yukarıdan aşağı: 8-10 bir üsttekinin koridoruna bağlanır).
    let mut order: Vec<&Rib> = ribs.iter().collect();
    order.sort_by_key(|r| (r.left, r.k));
    let mut path: Vec<(u32, bool, V3, V3)> = Vec::new();
    for r in &order {
        let tip = rib_tip(&r.mesh);
        let target = if r.k <= 7 {
            *sternum
                .pos
                .iter()
                .min_by(|a, b| dist2(**a, tip).total_cmp(&dist2(**b, tip)))
                .unwrap()
        } else {
            let &(_, _, a, b) = path
                .iter()
                .find(|p| p.0 == r.k - 1 && p.1 == r.left)
                .ok_or_else(|| anyhow::anyhow!("{}. kıkırdak için {}. yok", r.k, r.k - 1))?;
            let (t, _) = segment(tip, a, b);
            let ab = sub(b, a);
            [a[0] + t * ab[0], a[1] + t * ab[1], a[2] + t * ab[2]]
        };
        path.push((r.k, r.left, tip, target));
    }

    // Kesilecek kutu: koridorlar + pay.
    let pad = PAD_MM;
    let mut lo = [f64::MAX; 3];
    let mut hi = [f64::MIN; 3];
    for &(_, _, a, b) in &path {
        for q in 0..3 {
            lo[q] = lo[q].min(a[q].min(b[q]) - pad);
            hi[q] = hi[q].max(a[q].max(b[q]) + pad);
        }
    }
    let k0 = lo[2].floor().max(1.0) as usize;
    let k1 = hi[2].ceil() as usize + 1;
    let slab = ct::read_slab(ct_path, k0 - 1, k1 + 1)?;
    let sp = slab.spacing;
    ensure!(sp[2] == 1.0, "z aralığı 1 mm değil");
    let o = [
        (lo[0] / sp[0]).floor().max(1.0) as usize,
        (lo[1] / sp[1]).floor().max(1.0) as usize,
        k0,
    ];
    let n = [
        ((hi[0] / sp[0]).ceil() as usize).min(slab.nx - 2) - o[0],
        ((hi[1] / sp[1]).ceil() as usize).min(slab.ny - 2) - o[1],
        k1 - k0,
    ];
    let g = Grid { o, n, sp };

    // 3x3x3 ortalama.
    let mut smooth = vec![0f32; g.len()];
    for k in 0..n[2] {
        for j in 0..n[1] {
            for i in 0..n[0] {
                let mut s = 0u32;
                for c in 0..3 {
                    for b in 0..3 {
                        for a in 0..3 {
                            s += slab.at(o[0] + i + a - 1, o[1] + j + b - 1, o[2] + k + c - 1)
                                as u32;
                        }
                    }
                }
                smooth[g.idx(i, j, k)] = s as f32 / 27.0;
            }
        }
    }

    // Kemik maskesi (kaburgalar, sternum, diğerleri: köprücük), genişletilmiş. Sternumun ayrıca bir kat
    // daha genişletilmiş maskesi: 1-7 kıkırdaklarının hedefi.
    let dilate = |m: &mut Vec<bool>, times: usize| {
        for _ in 0..times {
            let prev = m.clone();
            for k in 0..n[2] {
                for j in 0..n[1] {
                    for i in 0..n[0] {
                        if prev[g.idx(i, j, k)] {
                            for (x, y, z) in neighbors6(&g, i, j, k) {
                                m[g.idx(x, y, z)] = true;
                            }
                        }
                    }
                }
            }
        }
    };
    let mut bone = vec![false; g.len()];
    for m in ribs.iter().map(|r| &r.mesh).chain(others) {
        voxelize(m, &g, &mut bone);
    }
    let mut stern = vec![false; g.len()];
    voxelize(sternum, &g, &mut stern);
    for (b, s) in bone.iter_mut().zip(&stern) {
        *b |= *s;
    }
    dilate(&mut bone, BONE_DILATE);
    dilate(&mut stern, BONE_DILATE + 1);
    let candidate = |x: usize| smooth[x] >= THRESHOLD && !bone[x];
    let coord = |x: usize| (x % n[0], (x / n[0]) % n[1], x / (n[0] * n[1]));

    // 1. Orta hatlar: kaburga ucundan hedefe aday vokseller içinde en kısa yol (BFS). 1-7 hedefi sternum,
    //    8-10 hedefi aynı taraftaki bir üstteki kıkırdağın orta hattı. Yol yoksa yalnız tohumlar kalır.
    let mut centerline: Vec<Vec<usize>> = vec![Vec::new(); path.len()];
    let mut parent = vec![u32::MAX; g.len()];
    let mut ends: Vec<Option<usize>> = vec![None; path.len()];
    for li in 0..path.len() {
        let (kk, left, tip, _) = path[li];
        let above = (kk >= 8)
            .then(|| path.iter().position(|p| p.0 == kk - 1 && p.1 == left))
            .flatten();
        let mut is_target = vec![false; 0];
        if let Some(a) = above {
            is_target = vec![false; g.len()];
            for &x in &centerline[a] {
                is_target[x] = true;
            }
        }
        let target = |x: usize| match above {
            Some(_) => is_target[x],
            None => stern[x],
        };
        parent.iter_mut().for_each(|p| *p = u32::MAX);
        let mut queue = VecDeque::new();
        let mut seeds = Vec::new();
        for k in 0..n[2] {
            for j in 0..n[1] {
                for i in 0..n[0] {
                    let x = g.idx(i, j, k);
                    if candidate(x) && dist2(g.mm(i, j, k), tip) <= SEED_MM * SEED_MM {
                        parent[x] = x as u32;
                        queue.push_back(x);
                        seeds.push(x);
                    }
                }
            }
        }
        let mut end = None;
        while let Some(x) = queue.pop_front() {
            if target(x) {
                end = Some(x);
                break;
            }
            let (i, j, k) = coord(x);
            for (a, b, c) in neighbors6(&g, i, j, k) {
                let y = g.idx(a, b, c);
                // Hedef vokseli kemik maskesinin içinde olabilir (sternum çevresi): ona girilebilir.
                if parent[y] == u32::MAX && (candidate(y) || (target(y) && smooth[y] >= THRESHOLD))
                {
                    parent[y] = x as u32;
                    queue.push_back(y);
                }
            }
        }
        let mut line = seeds;
        if let Some(mut x) = end {
            ends[li] = Some(x);
            while parent[x] as usize != x {
                line.push(x);
                x = parent[x] as usize;
            }
        }
        centerline[li] = line;
    }

    // 2. Yarışmalı büyütme, orta hatlardan; orta hattan en çok MAX_STEPS adım.
    let mut label = vec![0u8; g.len()];
    let mut steps = vec![0u16; g.len()];
    let mut queue = VecDeque::new();
    for (li, line) in centerline.iter().enumerate() {
        for &x in line {
            if label[x] == 0 && candidate(x) {
                label[x] = li as u8 + 1;
                queue.push_back(coord(x));
            }
        }
    }
    while let Some((i, j, k)) = queue.pop_front() {
        let here = g.idx(i, j, k);
        let (l, s) = (label[here], steps[here]);
        if s >= MAX_STEPS {
            continue;
        }
        for (x, y, z) in neighbors6(&g, i, j, k) {
            let id = g.idx(x, y, z);
            if label[id] != 0 || !candidate(id) {
                continue;
            }
            label[id] = l;
            steps[id] = s + 1;
            queue.push_back((x, y, z));
        }
    }

    // Hata ayıklama: COSTAL_DEBUG=<dosya> ise etiket hacmi (başlık: 3 x u32 boyut, 3 x u32 köken) yazılır.
    if let Ok(p) = std::env::var("COSTAL_DEBUG") {
        let mut b: Vec<u8> = n
            .iter()
            .chain(o.iter())
            .flat_map(|v| (*v as u32).to_le_bytes())
            .collect();
        b.extend((0..g.len()).map(|x| {
            if label[x] > 0 {
                label[x]
            } else if bone[x] {
                255
            } else if candidate(x) {
                254
            } else {
                0
            }
        }));
        std::fs::write(p, b)?;
    }
    // Kıkırdak başına yüzey.
    let voxel_mm3 = sp.iter().product::<f64>();
    let mut out = Vec::new();
    for (li, &(kk, left, tip, guess)) in path.iter().enumerate() {
        let l = li as u8 + 1;
        // Hedef: orta hattın vardığı nokta (yoksa ilk tahmin).
        let target = ends[li].map_or(guess, |x| {
            let (i, j, k) = coord(x);
            g.mm(i, j, k)
        });
        let mut count = 0usize;
        let mut field = vec![1f32; g.len()];
        for k in 0..n[2] {
            for j in 0..n[1] {
                for i in 0..n[0] {
                    let x = g.idx(i, j, k);
                    if label[x] != l {
                        continue;
                    }
                    count += 1;
                    field[x] = THRESHOLD - smooth[x];
                    for (a, b, c) in neighbors6(&g, i, j, k) {
                        let y = g.idx(a, b, c);
                        if label[y] == 0 && !bone[y] {
                            field[y] = THRESHOLD - smooth[y];
                        }
                    }
                }
            }
        }
        // Kenar vokselleri dışarıda kalsın (kapalı yüzey).
        for k in 0..n[2] {
            for j in 0..n[1] {
                for i in 0..n[0] {
                    if i == 0 || j == 0 || k == 0 || i == n[0] - 1 || j == n[1] - 1 || k == n[2] - 1
                    {
                        field[g.idx(i, j, k)] = 1.0;
                    }
                }
            }
        }
        let (pos, idx) = ct::surface_nets(&field, n);
        let pos = pos
            .into_iter()
            .map(|p| {
                [
                    (o[0] as f64 + p[0]) * sp[0],
                    (o[1] as f64 + p[1]) * sp[1],
                    (o[2] as f64 + p[2]) * sp[2],
                ]
            })
            .collect();
        out.push(Cartilage {
            k: kk,
            left,
            tip,
            target,
            mesh: Mesh { pos, idx },
            volume_mm3: count as f64 * voxel_mm3,
            reached: ends[li].is_some(),
        });
    }
    Ok(out)
}

/// FMA kimliği. 1-7: BodyParts3D listeleri; 8-10: FMA 5.1.0 (EBI OLS'den okundu, 13 Ara 2026).
pub fn fma(k: u32, left: bool) -> Option<&'static str> {
    const RIGHT: [&str; 10] = [
        "FMA7875", "FMA7886", "FMA7913", "FMA7976", "FMA8070", "FMA8194", "FMA8248", "FMA8302",
        "FMA8383", "FMA8464",
    ];
    const LEFT: [&str; 10] = [
        "FMA8005", "FMA8031", "FMA8058", "FMA8167", "FMA8112", "FMA8221", "FMA8275", "FMA8329",
        "FMA8410", "FMA8491",
    ];
    let t = if left { &LEFT } else { &RIGHT };
    t.get((k as usize).checked_sub(1)?).copied()
}

pub fn name(k: u32, left: bool) -> String {
    let ord = [
        "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth",
        "tenth",
    ][k as usize - 1];
    format!(
        "{} {ord} costal cartilage",
        if left { "left" } else { "right" }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_projection() {
        let (t, d) = segment([5.0, 3.0, 0.0], [0.0; 3], [10.0, 0.0, 0.0]);
        assert_eq!((t, d), (0.5, 3.0));
        let (t, d) = segment([-4.0, 3.0, 0.0], [0.0; 3], [10.0, 0.0, 0.0]);
        assert_eq!((t, d), (0.0, 5.0));
    }

    #[test]
    fn voxelize_cube() {
        // 0..10 mm küp, 1 mm voksel: merkezleri 1..9 olan vokseller içeride (0 ve 10 sınırda).
        let p = |x: f64, y: f64, z: f64| [x * 10.0, y * 10.0, z * 10.0];
        let pos = vec![
            p(0., 0., 0.),
            p(1., 0., 0.),
            p(1., 1., 0.),
            p(0., 1., 0.),
            p(0., 0., 1.),
            p(1., 0., 1.),
            p(1., 1., 1.),
            p(0., 1., 1.),
        ];
        let idx = vec![
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7,
            6, 3, 0, 4, 3, 4, 7,
        ];
        let g = Grid {
            o: [0, 0, 0],
            n: [12, 12, 12],
            sp: [1.0; 3],
        };
        let mut v = vec![false; g.len()];
        voxelize(&Mesh { pos, idx }, &g, &mut v);
        let inside = v.iter().filter(|x| **x).count();
        // x, y: 1..=9 ya da 0..=10 (kenar kaydırmaya bağlı); z: 0..=10 (kapalı aralık).
        assert!((9 * 9 * 11..=11 * 11 * 11).contains(&inside), "{inside}");
        assert!(v[g.idx(5, 5, 5)] && !v[g.idx(11, 5, 5)]);
    }

    fn read_stl_lps(p: &Path) -> Mesh {
        let b = std::fs::read(p).unwrap();
        let n = u32::from_le_bytes(b[80..84].try_into().unwrap()) as usize;
        let f = |o: usize| f32::from_le_bytes(b[o..o + 4].try_into().unwrap()) as f64;
        let mut pos = Vec::new();
        for i in 0..n {
            for k in 0..3 {
                let o = 84 + 50 * i + 12 + 12 * k;
                pos.push([f(o), f(o + 4), f(o + 8)]);
            }
        }
        let idx = (0..pos.len() as u32).collect();
        Mesh { pos, idx }
    }

    /// Gerçek veriyle: `cargo test --release -p anatomy-prep -- --ignored costal --nocapture`.
    #[test]
    #[ignore]
    fn costal_from_real_ct() {
        let raw = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/raw");
        let th = raw.join("bonehub-female/THORAX");
        let mut ribs = Vec::new();
        for k in 1..=10 {
            for left in [false, true] {
                let side = if left { "LEFT" } else { "RIGHT" };
                ribs.push(Rib {
                    k,
                    left,
                    mesh: read_stl_lps(&th.join(format!("RIB_{k}_{side}.stl"))),
                });
            }
        }
        let st = read_stl_lps(&th.join("STERNUM.stl"));
        let others: Vec<Mesh> = ["LEFT", "RIGHT"]
            .iter()
            .map(|s| {
                read_stl_lps(&raw.join(format!(
                    "bonehub-female/UPPER_EXTREMITY_{s}/CLAVICLE_{s}.stl"
                )))
            })
            .collect();
        let t = std::time::Instant::now();
        let out = segment_all(&raw.join(crate::FEMALE_CT), &ribs, &st, &others).unwrap();
        for c in &out {
            println!(
                "{:>2} {}: {:>6.0} mm3, vardı {} , {} üçgen, uç {:.0?} hedef {:.0?}",
                c.k,
                if c.left { "L" } else { "R" },
                c.volume_mm3,
                c.reached,
                c.mesh.idx.len() / 3,
                c.tip,
                c.target
            );
        }
        println!("{:.1} sn", t.elapsed().as_secs_f32());
    }

    #[test]
    fn fma_ids() {
        assert_eq!(fma(1, false), Some("FMA7875"));
        assert_eq!(fma(10, true), Some("FMA8491"));
        assert_eq!(fma(11, true), None);
        assert_eq!(name(8, true), "left eighth costal cartilage");
    }
}
