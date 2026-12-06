//! Saf Rust mesh sadeleştirme: konum birleştirme (weld) + QEM kenar daraltma.
//!
//! Neden önce weld: BodyParts3D OBJ'lerinde aynı konum birden çok köşe olarak yazılmış (dikiş).
//! Birleştirilince örnek dosyaların hepsi kapalı ve manifold çıktı (docs/veri-kaynaklari.md 1.1).
//!
//! Yöntem: Garland & Heckbert 1997, "Surface Simplification Using Quadric Error Metrics".
//! - Her köşeye komşu üçgen düzlemlerinden (alanla ağırlıklı) bir kuadrik atanır.
//! - Kenar (a, b) daraltılınca yeni köşe, birleşik kuadriğin hatasını en aza indiren konuma konur
//!   (3x3 doğrusal sistem). Sistem kötü koşulluysa ya da çözüm kenardan çok uzaksa a, b ve orta
//!   noktadan en iyisi seçilir. Uca taşımaya göre hacim çok daha iyi korunur (ince damar, tendon).
//! - Hata ölçütü: sqrt(hata / toplam alan ağırlığı) = yüzeyden ortalama sapma, **metre**.
//!   Parçadan bağımsız olduğu için bir sistemin tüm parçalarına aynı eşik uygulanabilir.
//! - Reddedilen daraltmalar: iki ucu da kilitli (açık kenar / manifold dışı), bağ koşulunu bozan
//!   (ortak komşu 2 değilse yüzey kendine yapışır), bir üçgeni ters çeviren.
//! - Normaller sonda alanla ağırlıklı yüzey normallerinden yeniden hesaplanır.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

/// Simetrik 4x4 kuadrik [a², ab, ac, ad, b², bc, bd, c², cd, d²] ve toplam ağırlık (alan).
#[derive(Clone, Copy, Default)]
struct Quadric {
    q: [f64; 10],
    w: f64,
}

impl Quadric {
    /// Birim normalli ax + by + cz + d = 0 düzlemi, `w` ağırlığıyla.
    fn plane(n: [f64; 3], d: f64, w: f64) -> Self {
        let [a, b, c] = n;
        let q = [
            a * a,
            a * b,
            a * c,
            a * d,
            b * b,
            b * c,
            b * d,
            c * c,
            c * d,
            d * d,
        ];
        Quadric {
            q: q.map(|x| x * w),
            w,
        }
    }

    fn add(&mut self, o: &Quadric) {
        for i in 0..10 {
            self.q[i] += o.q[i];
        }
        self.w += o.w;
    }

    /// vᵀ Q v, v = (x, y, z, 1).
    fn error(&self, p: [f64; 3]) -> f64 {
        let q = &self.q;
        let [x, y, z] = p;
        let e = q[0] * x * x
            + 2.0 * q[1] * x * y
            + 2.0 * q[2] * x * z
            + 2.0 * q[3] * x
            + q[4] * y * y
            + 2.0 * q[5] * y * z
            + 2.0 * q[6] * y
            + q[7] * z * z
            + 2.0 * q[8] * z
            + q[9];
        e.max(0.0) // yuvarlama hatasıyla çok küçük negatif çıkabilir
    }

    /// Yüzeyden ortalama sapma (metre).
    fn metric(&self, p: [f64; 3]) -> f64 {
        if self.w > 0.0 {
            (self.error(p) / self.w).sqrt()
        } else {
            0.0
        }
    }

    /// Hatayı en aza indiren konum: A p = -b. Kötü koşulluysa None.
    fn optimum(&self) -> Option<[f64; 3]> {
        let q = &self.q;
        let (a00, a01, a02, a11, a12, a22) = (q[0], q[1], q[2], q[4], q[5], q[7]);
        let (b0, b1, b2) = (q[3], q[6], q[8]);
        let c00 = a11 * a22 - a12 * a12;
        let c01 = a02 * a12 - a01 * a22;
        let c02 = a01 * a12 - a02 * a11;
        let c11 = a00 * a22 - a02 * a02;
        let c12 = a01 * a02 - a00 * a12;
        let c22 = a00 * a11 - a01 * a01;
        let det = a00 * c00 + a01 * c01 + a02 * c02;
        let tr = a00 + a11 + a22;
        // Neredeyse paralel düzlemler (düz yüzey, düz silindir) -> çözüm kararsız.
        if tr <= 0.0 || det.abs() < 1e-6 * tr * tr * tr {
            return None;
        }
        Some([
            -(c00 * b0 + c01 * b1 + c02 * b2) / det,
            -(c01 * b0 + c11 * b1 + c12 * b2) / det,
            -(c02 * b0 + c12 * b1 + c22 * b2) / det,
        ])
    }
}

/// Aynı konumdaki köşeleri birleştirir. Dönen indeksler yeni köşe dizisine göredir.
/// Birleşme sonucu iki köşesi aynı olan (bozuk) üçgenler atılır.
pub fn weld(positions: &[[f32; 3]], indices: &[u32]) -> (Vec<[f32; 3]>, Vec<u32>) {
    let mut map: HashMap<[u32; 3], u32> = HashMap::with_capacity(positions.len());
    let mut out = Vec::with_capacity(positions.len());
    let remap: Vec<u32> = positions
        .iter()
        .map(|p| {
            // -0.0 ve 0.0 aynı nokta: bit karşılaştırmasından önce eşitle.
            let key = p.map(|c| if c == 0.0 { 0 } else { c.to_bits() });
            *map.entry(key).or_insert_with(|| {
                out.push(*p);
                (out.len() - 1) as u32
            })
        })
        .collect();
    let idx = indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| {
            [
                remap[t[0] as usize],
                remap[t[1] as usize],
                remap[t[2] as usize],
            ]
        })
        .filter(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2])
        .flatten()
        .collect();
    (out, idx)
}

/// Alanla ağırlıklı köşe normalleri.
pub fn normals(positions: &[[f32; 3]], indices: &[u32]) -> Vec<[f32; 3]> {
    let pos: Vec<[f64; 3]> = positions.iter().map(|p| p.map(f64::from)).collect();
    let mut acc = vec![[0.0f64; 3]; positions.len()];
    for t in indices.as_chunks::<3>().0.iter() {
        let n = face_normal(&pos, [t[0], t[1], t[2]]); // uzunluk = 2 x alan
        for &i in t {
            for k in 0..3 {
                acc[i as usize][k] += n[k];
            }
        }
    }
    acc.iter()
        .map(|n| {
            let len = dot(*n, *n).sqrt();
            if len > 0.0 {
                [
                    (n[0] / len) as f32,
                    (n[1] / len) as f32,
                    (n[2] / len) as f32,
                ]
            } else {
                [0.0, 1.0, 0.0]
            }
        })
        .collect()
}

/// Kapalı mesh'in işaretli hacmi (diverjans teoremi). Kapalı değilse anlamı zayıflar.
pub fn volume(positions: &[[f32; 3]], indices: &[u32]) -> f64 {
    indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| positions[i as usize].map(f64::from));
            dot(a, cross(b, c))
        })
        .sum::<f64>()
        / 6.0
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Normalize edilmemiş yüzey normali (uzunluğu 2 x alan).
fn face_normal(pos: &[[f64; 3]], t: [u32; 3]) -> [f64; 3] {
    let [a, b, c] = t.map(|i| pos[i as usize]);
    cross(sub(b, a), sub(c, a))
}

/// Sadeleştirme sırasında hatanın üçgen sayısına göre seyri.
/// `(eşik, üçgen)`: eşik, o ana kadarki en büyük hata (artan); üçgen, o adımdan sonra kalan.
pub type ErrorCurve = Vec<(f64, usize)>;

/// `threshold` hatasına izin verilirse kaç üçgen kalır? (curve artan eşik sıralı.)
pub fn tris_at(curve: &ErrorCurve, original: usize, threshold: f64) -> usize {
    match curve.partition_point(|&(e, _)| e <= threshold) {
        0 => original,
        k => curve[k - 1].1,
    }
}

/// Kaynaklanmış (weld edilmiş) mesh'i en çok `target` üçgene indirir; geçerli daraltma kalmazsa
/// daha fazla üçgenle durur. Dönen mesh sıkıştırılmıştır (kullanılmayan köşe yok).
pub fn simplify(
    positions: &[[f32; 3]],
    indices: &[u32],
    target: usize,
) -> (Vec<[f32; 3]>, Vec<u32>) {
    let (p, i, _) = run(positions, indices, target);
    (p, i)
}

/// `floor` üçgene kadar sadeleştirip hata eğrisini döndürür (bütçe dağıtımı için).
pub fn error_curve(positions: &[[f32; 3]], indices: &[u32], floor: usize) -> ErrorCurve {
    run(positions, indices, floor).2
}

fn run(
    positions: &[[f32; 3]],
    indices: &[u32],
    target: usize,
) -> (Vec<[f32; 3]>, Vec<u32>, ErrorCurve) {
    let mut tris: Vec<[u32; 3]> = indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| [t[0], t[1], t[2]])
        .collect();
    if tris.len() <= target {
        return (positions.to_vec(), indices.to_vec(), Vec::new());
    }
    let n = positions.len();
    let mut pos: Vec<[f64; 3]> = positions.iter().map(|p| p.map(f64::from)).collect();
    let mut alive = vec![true; tris.len()];
    let mut alive_count = tris.len();
    let mut vtris: Vec<Vec<u32>> = vec![Vec::new(); n];
    let mut quad = vec![Quadric::default(); n];
    let mut edge_uses: HashMap<(u32, u32), u32> = HashMap::with_capacity(tris.len() * 3 / 2);

    for (ti, t) in tris.iter().enumerate() {
        let nrm = face_normal(&pos, *t);
        let len = dot(nrm, nrm).sqrt();
        for &v in t {
            vtris[v as usize].push(ti as u32);
        }
        if len > 0.0 {
            let u = nrm.map(|x| x / len);
            let q = Quadric::plane(u, -dot(u, pos[t[0] as usize]), len * 0.5); // ağırlık = alan
            for &v in t {
                quad[v as usize].add(&q);
            }
        }
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *edge_uses.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }

    // Açık kenar ya da 2'den çok üçgenin paylaştığı kenar üstündeki köşeler yerinden oynamaz.
    let mut locked = vec![false; n];
    for (&(a, b), &c) in &edge_uses {
        if c != 2 {
            locked[a as usize] = true;
            locked[b as usize] = true;
        }
    }
    drop(edge_uses);

    let mut removed = vec![false; n];
    let mut version = vec![0u32; n];
    // (maliyet bitleri, a, b, a sürümü, b sürümü); maliyet >= 0 olduğu için f64 bitleri sıralamayı korur.
    let mut heap: BinaryHeap<Reverse<HeapEntry>> = BinaryHeap::with_capacity(tris.len() * 2);

    // Kapalı manifoldda her kenar bir üçgende a<b, ötekinde b>a yönünde geçer: bir kez eklenir.
    for t in &tris {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if a < b {
                if let Some((c, _)) = place(&quad, &pos, &locked, a, b) {
                    heap.push(Reverse((c.to_bits(), a, b, 0, 0)));
                }
            }
        }
    }

    let mut curve: ErrorCurve = Vec::new();
    let mut worst = 0.0f64;
    let (mut na, mut nb) = (Vec::new(), Vec::new());
    while alive_count > target {
        let Some(Reverse((_, a, b, ver_a, ver_b))) = heap.pop() else {
            break;
        };
        let (ai, bi) = (a as usize, b as usize);
        if removed[ai] || removed[bi] || version[ai] != ver_a || version[bi] != ver_b {
            continue;
        }

        // Bağ koşulu: a ile b'nin ortak komşusu tam 2 olmalı (kenarı paylaşan iki üçgenin uçları).
        neighbors(&tris, &vtris[ai], a, &mut na);
        neighbors(&tris, &vtris[bi], b, &mut nb);
        if na.binary_search(&b).is_err() {
            continue; // kenar artık yok
        }
        if na.iter().filter(|w| nb.binary_search(w).is_ok()).count() != 2 {
            continue;
        }

        let Some((cost, p)) = place(&quad, &pos, &locked, a, b) else {
            continue;
        };

        // Ters dönme denetimi: a ya da b'ye değen (ikisine birden değmeyen) her üçgen yön korumalı.
        let flips = vtris[ai].iter().chain(&vtris[bi]).any(|&ti| {
            let t = tris[ti as usize];
            if t.contains(&a) && t.contains(&b) {
                return false;
            }
            let before = face_normal(&pos, t);
            let [x, y, z] = t.map(|v| if v == a || v == b { p } else { pos[v as usize] });
            let after = cross(sub(y, x), sub(z, x));
            let (lb, la) = (dot(before, before).sqrt(), dot(after, after).sqrt());
            la <= 1e-12 * lb.max(1e-30) || dot(before, after) <= 0.0
        });
        if flips {
            continue;
        }

        // Daralt: b kalır (yeni konumda), a silinir.
        for ti in std::mem::take(&mut vtris[ai]) {
            let t = &mut tris[ti as usize];
            if t.contains(&b) {
                alive[ti as usize] = false;
                alive_count -= 1;
                for &x in t.iter() {
                    if x != a {
                        vtris[x as usize].retain(|&y| y != ti);
                    }
                }
            } else {
                for x in t.iter_mut() {
                    if *x == a {
                        *x = b;
                    }
                }
                vtris[bi].push(ti);
            }
        }
        removed[ai] = true;
        pos[bi] = p;
        locked[bi] |= locked[ai];
        let qa = quad[ai];
        quad[bi].add(&qa);
        version[bi] += 1;

        worst = worst.max(cost);
        curve.push((worst, alive_count));

        // b'ye değen tüm kenarların maliyeti değişti.
        neighbors(&tris, &vtris[bi], b, &mut nb);
        for &w in &nb {
            let (x, y) = (w.min(b), w.max(b));
            if let Some((c, _)) = place(&quad, &pos, &locked, x, y) {
                heap.push(Reverse((
                    c.to_bits(),
                    x,
                    y,
                    version[x as usize],
                    version[y as usize],
                )));
            }
        }
    }

    // Sıkıştır: yalnız canlı üçgenlerin kullandığı köşeler kalsın.
    let mut remap = vec![u32::MAX; n];
    let mut out_pos = Vec::new();
    let mut out_idx = Vec::with_capacity(alive_count * 3);
    for (ti, t) in tris.iter().enumerate() {
        if !alive[ti] {
            continue;
        }
        for &x in t {
            if remap[x as usize] == u32::MAX {
                remap[x as usize] = out_pos.len() as u32;
                out_pos.push(pos[x as usize].map(|c| c as f32));
            }
            out_idx.push(remap[x as usize]);
        }
    }
    (out_pos, out_idx, curve)
}

/// (a, b) kenarı için yeni köşe konumu ve maliyeti (f64 bitleri değil, metre cinsinden hata).
/// Kilitli uç yerinden oynamaz; iki ucu kilitliyse daraltma yok.
fn place(
    quad: &[Quadric],
    pos: &[[f64; 3]],
    locked: &[bool],
    a: u32,
    b: u32,
) -> Option<(f64, [f64; 3])> {
    let (ai, bi) = (a as usize, b as usize);
    let mut q = quad[ai];
    q.add(&quad[bi]);
    let (pa, pb) = (pos[ai], pos[bi]);
    let mut candidates: Vec<[f64; 3]> = match (locked[ai], locked[bi]) {
        (true, true) => return None,
        (true, false) => vec![pa],
        (false, true) => vec![pb],
        (false, false) => {
            let mid = [
                (pa[0] + pb[0]) / 2.0,
                (pa[1] + pb[1]) / 2.0,
                (pa[2] + pb[2]) / 2.0,
            ];
            let mut c = vec![pa, pb, mid];
            if let Some(o) = q.optimum() {
                // Kenardan çok uzaktaki çözüm, sayısal olarak kararsız olabilir.
                let d = sub(o, mid);
                let e = sub(pb, pa);
                if dot(d, d) <= dot(e, e) {
                    c.push(o);
                }
            }
            c
        }
    };
    candidates
        .drain(..)
        .map(|p| (q.metric(p), p))
        .min_by(|x, y| x.0.total_cmp(&y.0))
}

/// (maliyet bitleri, a, b, a sürümü, b sürümü).
type HeapEntry = (u64, u32, u32, u32, u32);

/// `v`'nin komşu köşeleri (sıralı, tekil) -> `out`.
fn neighbors(tris: &[[u32; 3]], vt: &[u32], v: u32, out: &mut Vec<u32>) {
    out.clear();
    for &ti in vt {
        out.extend(tris[ti as usize].iter().copied().filter(|&x| x != v));
    }
    out.sort_unstable();
    out.dedup();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Birim küre: oktahedronun `level` kez bölünmüşü (kapalı, manifold, 8 * 4^level üçgen).
    fn sphere(level: u32) -> (Vec<[f32; 3]>, Vec<u32>) {
        let mut pos: Vec<[f32; 3]> = vec![
            [1., 0., 0.],
            [-1., 0., 0.],
            [0., 1., 0.],
            [0., -1., 0.],
            [0., 0., 1.],
            [0., 0., -1.],
        ];
        let mut tris: Vec<[u32; 3]> = vec![
            [0, 2, 4],
            [2, 1, 4],
            [1, 3, 4],
            [3, 0, 4],
            [2, 0, 5],
            [1, 2, 5],
            [3, 1, 5],
            [0, 3, 5],
        ];
        for _ in 0..level {
            let mut mid: HashMap<(u32, u32), u32> = HashMap::new();
            let mut m = |a: u32, b: u32, pos: &mut Vec<[f32; 3]>| -> u32 {
                *mid.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    let (p, q) = (pos[a as usize], pos[b as usize]);
                    let s = [p[0] + q[0], p[1] + q[1], p[2] + q[2]];
                    let l = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt();
                    pos.push([s[0] / l, s[1] / l, s[2] / l]);
                    (pos.len() - 1) as u32
                })
            };
            let mut next = Vec::new();
            for [a, b, c] in tris {
                let (ab, bc, ca) = (m(a, b, &mut pos), m(b, c, &mut pos), m(c, a, &mut pos));
                next.extend([[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]);
            }
            tris = next;
        }
        (pos, tris.into_iter().flatten().collect())
    }

    fn edge_counts(idx: &[u32]) -> HashMap<(u32, u32), u32> {
        let mut m = HashMap::new();
        for t in idx.as_chunks::<3>().0.iter() {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                *m.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
        }
        m
    }

    #[test]
    fn weld_merges_duplicate_positions() {
        // İki üçgen ortak kenarı ayrı köşelerle yazıyor (dikiş).
        let pos = [
            [0., 0., 0.],
            [1., 0., 0.],
            [0., 1., 0.],
            [1., 0., 0.],
            [1., 1., 0.],
            [0., 1., 0.],
        ];
        let (p, i) = weld(&pos, &[0, 1, 2, 3, 4, 5]);
        assert_eq!(p.len(), 4);
        assert_eq!(i, vec![0, 1, 2, 1, 3, 2]);
    }

    #[test]
    fn simplified_sphere_stays_closed_and_round() {
        let (pos, idx) = sphere(4); // 2048 üçgen
        let v0 = volume(&pos, &idx);
        let (p, i) = simplify(&pos, &idx, 200);
        let tris = i.len() / 3;
        assert!((150..=200).contains(&tris), "{tris} üçgen");
        // Kapalı ve manifold kaldı: her kenar tam iki üçgende.
        assert!(edge_counts(&i).values().all(|&c| c == 2));
        // Bozuk üçgen yok, kullanılmayan köşe yok.
        assert!(i
            .as_chunks::<3>()
            .0
            .iter()
            .all(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2]));
        assert!((0..p.len() as u32).all(|v| i.contains(&v)));
        // Köşeler kürenin yakınında, hacim korunmuş (uca taşımada belirgin küçülürdü).
        assert!(p
            .iter()
            .all(|v| ((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() - 1.0).abs() < 0.05));
        let dv = (volume(&p, &i) - v0) / v0;
        assert!(dv.abs() < 0.03, "hacim değişimi {dv}");
        // Normaller dışa bakar.
        let n = normals(&p, &i);
        assert!(p
            .iter()
            .zip(&n)
            .all(|(v, n)| v[0] * n[0] + v[1] * n[1] + v[2] * n[2] > 0.5));
    }

    #[test]
    fn open_edges_are_kept() {
        // Kürenin üst yarısı (açık kenar = ekvator). Ekvator köşeleri kilitli kalmalı.
        let (pos, idx) = sphere(3);
        let half: Vec<u32> = idx
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|t| t.iter().all(|&v| pos[v as usize][1] >= -1e-6))
            .flatten()
            .copied()
            .collect();
        let rim = |p: &[[f32; 3]]| p.iter().filter(|v| v[1].abs() < 1e-6).count();
        let before = rim(&pos[..]);
        let (p, _) = simplify(&pos, &half, 40);
        assert_eq!(rim(&p), before);
    }

    #[test]
    fn under_target_is_unchanged() {
        let (pos, idx) = sphere(1);
        let (p, i) = simplify(&pos, &idx, 1000);
        assert_eq!((p.len(), i.len()), (pos.len(), idx.len()));
    }

    #[test]
    fn error_curve_is_monotonic_and_matches_simplify() {
        let (pos, idx) = sphere(4);
        let curve = error_curve(&pos, &idx, 64);
        assert!(curve
            .windows(2)
            .all(|w| w[0].0 <= w[1].0 && w[0].1 > w[1].1));
        // Eğriden okunan üçgen sayısı, aynı hedefle gerçek sadeleştirmeyle aynı.
        let t = curve[curve.len() / 2].0;
        let want = tris_at(&curve, idx.len() / 3, t);
        let (_, i) = simplify(&pos, &idx, want);
        assert_eq!(i.len() / 3, want);
        assert_eq!(tris_at(&curve, idx.len() / 3, -1.0), idx.len() / 3);
    }
}
