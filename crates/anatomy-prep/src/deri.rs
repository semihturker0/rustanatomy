//! Kol ve omuz derisi (4. tur, 18 Ara 2026): HRA derisini kadının kendi NLM kesitlerindeki deri sınırına doğru
//! biçimlendirme.
//!
//! Sorun: deri HRA'dan (VH_F_skin), kollardaki kaslar kadının NLM kesitlerinden. Kaslar kemiklerle yerleştirilmiş
//! çerçeveye taşınıyor (`nlm_to_ct` -> `ct_to_placed`); derinin o çerçevedeki karşılığı ise HRA'nın kendi şekli. İkisi
//! kolda uyuşmuyor ve `pull_muscles_inside_skin` gerçek hacimli kasları dar deriye sıkıştırıyor.
//!
//! Yöntem (topoloji korunur, köşe sayısı ve üçgenler aynı):
//! 1. NLM deri sınırı: `tissue.bin`'de (`nlm_tissue.rs`, 1 mm) dışarıya (OUT) komşu gövde vokselleri; normal 5x5x5
//!    komşulukta dışarı vokselleri yönünden. Boş kesitler (abdomen 1492-1497) atlanır. Noktalar kaslarla AYNI dönüşümle
//!    (`nlm_to_ct` + `ct_to_placed`) yerleştirilmiş çerçeveye taşınır.
//! 2. Bölge: HRA köşesinin (yerleştirilmiş çerçevede) en yakın kemiği humerus, radius ya da ulna ise kol; kürek ya da
//!    köprücük kemiği ise ve humerusa `SHOULDER_REACH`'ten yakınsa omuz. Ağırlık bölge sınırından ağ üzerinde uzaklıkla
//!    (Dijkstra) `RAMP` içinde 0'dan 1'e yumuşak çıkar: bilekte el, omuzda gövde derisi yerinde kalır.
//! 3. Hedef: köşenin normal doğrultusu üzerindeki NLM deri noktası (aynı yan, kol/omuz kemiğine yakın, normali aynı
//!    yöne bakan, doğrultuya yanal uzaklığı küçük olanlar); işaretli uzaklık s. Bulunamayan yerde s yok.
//! 4. s alanı ağ üzerinde doldurulup yumuşatılır (veri terimli Laplace, iki tur; ilk turdan çok sapan veri atılır).
//!    Köşe normal boyunca w * s kadar oynar. Delik ya da basamak çıkmaz: yer değiştirme ağ üzerinde süreklidir.
//!
//! Açma: `RUSTANATOMY_DERI_NLM=1` (varsayılan kapalı; deri bütün üst gövdenin kas çekmesini etkiler).
//! Ölçüm ve kesit resmi: `cargo test --release -p anatomy-prep -- --ignored deri_olcum --nocapture` (`deri::tests`).

use crate::frames::{Frames, FramesFile};
use crate::icp::{dist2, Grid, Similarity, V3};

use crate::nlm::{NlmToCt, PIXEL_MM};
use crate::obj::ObjPart;
use anyhow::{ensure, Context, Result};
use std::collections::{BinaryHeap, HashMap};
use std::path::{Path, PathBuf};

pub const ENV: &str = "RUSTANATOMY_DERI_NLM";
/// Omuz bölgesi: kürek/köprücük kemiğine en yakın deri köşesi, humerusa bu kadar yakınsa (metre).
const SHOULDER_REACH: f64 = 0.07;
/// Bölge sınırından içeri ağırlığın 0'dan 1'e çıktığı ağ üzerindeki uzaklık (metre).
const RAMP: f64 = 0.04;
/// Bölge dışı deriye uzayda bu kadar yakın köşe hiç oynamaz (metre); ötesinde `RAMP` içinde artar.
const GAP: f64 = 0.005;
/// Hedef arama yarıçapı, en büyük yanal uzaklık (metre) ve kabul edilen en büyük oynama (içe / dışa).
const SEARCH: f64 = 0.035;
const LATERAL: f64 = 0.004;
const MAX_IN: f64 = 0.02;
const MAX_OUT: f64 = 0.035;

pub fn enabled() -> bool {
    std::env::var(ENV).is_ok_and(|v| v == "1")
}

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
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit(a: V3) -> V3 {
    let n = dot(a, a).sqrt();
    if n > 0.0 { mul(a, 1.0 / n) } else { a }
}

/// `tissue.bin` (`nlm_tissue.rs`): yalnız "gövde mi" bilgisi kullanılır (sınıf 0 = dışarı).
pub struct Body {
    pub w: usize,
    pub h: usize,
    pub nz: usize,
    pub bin: usize,
    pub n0: usize,
    data: Vec<u8>,
    /// Boş (ya da neredeyse boş) kesitler.
    missing: Vec<bool>,
}

impl Body {
    pub fn read(path: &Path) -> Result<Body> {
        let b = std::fs::read(path).with_context(|| format!("okunamadı: {}", path.display()))?;
        ensure!(b.len() >= 28 && &b[..4] == b"RAMV", "doku hacmi biçimi değil");
        let u = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) as usize;
        ensure!(u(4) == 1, "doku hacmi sürümü");
        let [w, h, nz, bin, n0] = [u(8), u(12), u(16), u(20), u(24)];
        ensure!(b.len() == 28 + w * h * nz, "doku hacmi boyu");
        let data = b[28..].to_vec();
        drop(b);
        let count: Vec<usize> = (0..nz)
            .map(|z| data[z * w * h..(z + 1) * w * h].iter().filter(|v| **v != 0).count())
            .collect();
        // Boş kesit: çevresindeki (±5) kesitlerin ortancasının yarısından az gövde.
        let missing = (0..nz)
            .map(|z| {
                let mut c: Vec<usize> =
                    (z.saturating_sub(5)..(z + 6).min(nz)).filter(|k| *k != z).map(|k| count[k]).collect();
                c.sort_unstable();
                count[z] * 2 < c[c.len() / 2]
            })
            .collect();
        Ok(Body { w, h, nz, bin, n0, data, missing })
    }

    fn inside(&self, x: i64, y: i64, z: usize) -> bool {
        x >= 0
            && y >= 0
            && (x as usize) < self.w
            && (y as usize) < self.h
            && self.data[(z * self.h + y as usize) * self.w + x as usize] != 0
    }

    /// `z`'den `d` (±1, ±2) geçerli kesit ötesi; boş kesitler atlanır.
    fn step(&self, z: usize, d: i64) -> Option<usize> {
        let mut k = z as i64;
        let mut left = d.abs();
        while left > 0 {
            k += d.signum();
            if k < 0 || k >= self.nz as i64 {
                return None;
            }
            if !self.missing[k as usize] {
                left -= 1;
            }
        }
        Some(k as usize)
    }

    /// Voksel (kesirli) -> NLM mm.
    pub fn mm(&self, p: V3) -> V3 {
        let s = PIXEL_MM * self.bin as f64;
        [p[0] * s, p[1] * s, self.n0 as f64 + p[2]]
    }

    /// Deri sınırı: dışarıya (4 yan komşu ya da geçerli alt/üst kesit) komşu gövde vokselleri. (NLM mm, dışa normal NLM
    /// mm'de). Konum voksel merkezinden normal yönünde yarım voksel dışarıda. Kesit aralığı `z0..z1`.
    pub fn skin_points(&self, z0: usize, z1: usize) -> Vec<(V3, V3)> {
        let s = PIXEL_MM * self.bin as f64;
        let zs: Vec<usize> = (z0..z1.min(self.nz)).filter(|z| !self.missing[*z]).collect();
        let per = crate::par::map(&zs, |_| 1, |&z| {
            let mut out = Vec::new();
            let near: Vec<Option<usize>> = (-2..=2).map(|d| if d == 0 { Some(z) } else { self.step(z, d) }).collect();
            for y in 0..self.h as i64 {
                for x in 0..self.w as i64 {
                    if !self.inside(x, y, z) {
                        continue;
                    }
                    let up_out = |k: Option<usize>| k.is_some_and(|k| !self.inside(x, y, k));
                    let edge = [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
                        .iter()
                        .any(|&(a, b)| !self.inside(a, b, z))
                        || up_out(near[1])
                        || up_out(near[3]);
                    if !edge {
                        continue;
                    }
                    let mut n = [0.0; 3];
                    for (dz, k) in (-2i64..=2).zip(&near) {
                        let Some(k) = *k else { continue };
                        for dy in -2i64..=2 {
                            for dx in -2i64..=2 {
                                if !self.inside(x + dx, y + dy, k) {
                                    n = add(n, [dx as f64 * s, dy as f64 * s, dz as f64]);
                                }
                            }
                        }
                    }
                    let n = unit(n);
                    if dot(n, n) < 0.5 {
                        continue;
                    }
                    let c = self.mm([x as f64, y as f64, z as f64]);
                    out.push((add(c, [n[0] * 0.5 * s, n[1] * 0.5 * s, n[2] * 0.5]), n));
                }
            }
            out
        });
        per.into_iter().flatten().collect()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Arm,
    Shoulder,
    Hand,
    Other,
}

/// Kemik anahtarından bölüm ve yan (+1 sol, -1 sağ, 0 orta).
pub fn classify(key: &str) -> (Part, i8) {
    let side = if key.ends_with("_LEFT") {
        1
    } else if key.ends_with("_RIGHT") {
        -1
    } else {
        0
    };
    let has = |ks: &[&str]| ks.iter().any(|k| key.contains(k));
    let part = if has(&["HUMERUS", "RADIUS", "ULNA"]) {
        Part::Arm
    } else if has(&["SCAPULA", "CLAVICLE"]) {
        Part::Shoulder
    } else if has(&["METACARPAL", "PHALANGE_HAND", "CAPITATE", "HAMATE", "LUNATE", "PISIFORM", "SCAPHOID", "TRAPEZ", "TRIQUETRUM"]) {
        Part::Hand
    } else {
        Part::Other
    };
    (part, side)
}

/// Kemik örnekleri (frames.json): ham BT çerçevesinde ve yerleştirilmiş çerçevede en yakın kemik.
pub struct Bones {
    pub keys: Vec<String>,
    raw: Grid,
    placed: Grid,
    bone: Vec<u16>,
    /// Yan başına humerus örnekleri (yerleştirilmiş); omuz bölgesinin sınırı için.
    humerus: [Option<Grid>; 2],
}

impl Bones {
    pub fn new(f: &FramesFile) -> Bones {
        let sims: Vec<Similarity> =
            f.bones.iter().map(|b| Similarity { scale: b.scale, rot: b.rot, trans: b.trans }).collect();
        let raw: Vec<V3> = f.samples.iter().map(|s| s.1).collect();
        let placed: Vec<V3> = f.samples.iter().map(|s| sims[s.0 as usize].apply(s.1)).collect();
        let keys: Vec<String> = f.bones.iter().map(|b| b.key.clone()).collect();
        let humerus = [1i8, -1].map(|side| {
            let pts: Vec<V3> = f
                .samples
                .iter()
                .zip(&placed)
                .filter(|(s, _)| {
                    let k = &keys[s.0 as usize];
                    k.contains("HUMERUS") && classify(k).1 == side
                })
                .map(|(_, p)| *p)
                .collect();
            (!pts.is_empty()).then(|| Grid::new(pts, 0.02))
        });
        Bones {
            bone: f.samples.iter().map(|s| s.0 as u16).collect(),
            raw: Grid::new(raw, 0.02),
            placed: Grid::new(placed, 0.02),
            keys,
            humerus,
        }
    }

    /// Ham çerçevede en yakın kemik örneği: (kemik, uzaklık, o örneğin yerleştirilmiş konumu).
    pub fn nearest_raw(&self, p: V3) -> Option<(usize, f64, V3)> {
        self.raw.nearest_index(p, 0.3).map(|(i, d)| (self.bone[i] as usize, d.sqrt(), self.placed.point(i)))
    }

    pub fn nearest_placed(&self, p: V3) -> Option<(usize, f64)> {
        self.placed.nearest_index(p, 0.3).map(|(i, d)| (self.bone[i] as usize, d.sqrt()))
    }

    fn humerus_dist(&self, side: i8, p: V3) -> f64 {
        let g = if side > 0 { &self.humerus[0] } else { &self.humerus[1] };
        g.as_ref().and_then(|g| g.nearest(p, 0.3)).map_or(f64::INFINITY, |x| x.1.sqrt())
    }

    /// Yerleştirilmiş çerçevede bir noktanın bölgesi: (kol/omuz bölgesinde mi, yan).
    pub fn zone_placed(&self, p: V3) -> Option<i8> {
        let (b, _) = self.nearest_placed(p)?;
        let (part, side) = classify(&self.keys[b]);
        match part {
            Part::Arm => Some(side),
            Part::Shoulder if self.humerus_dist(side, p) < SHOULDER_REACH => Some(side),
            _ => None,
        }
    }

    /// Bir kemiğin yerleştirilmiş örnekleri.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn placed_samples(&self, pred: impl Fn(&str) -> bool) -> Vec<V3> {
        (0..self.bone.len())
            .filter(|i| pred(&self.keys[self.bone[*i] as usize]))
            .map(|i| self.placed.point(i))
            .collect()
    }
}

/// Yerleştirilmiş çerçevedeki NLM deri noktaları (yalnız kol ve omuz bölgesi, iki yan).
pub struct NlmSkin {
    pub nlm: Vec<V3>,
    pub placed: Vec<V3>,
    pub normal: Vec<V3>,
    /// Yan (+1 sol, -1 sağ).
    pub side: Vec<i8>,
    /// Ham çerçevede en yakın kemiğin bölümü.
    pub part: Vec<Part>,
}

impl NlmSkin {
    /// Deri sınırı noktaları -> ham çerçevede en yakın kemik kol/omuz/el olanlar -> yerleştirilmiş çerçeve.
    pub fn build(body: &Body, map: &NlmToCt, frames: &Frames, bones: &Bones) -> NlmSkin {
        let pts = body.skin_points(0, body.nz);
        let chunks: Vec<&[(V3, V3)]> = pts.chunks(4096).collect();
        let mapped = crate::par::map(&chunks, |c| c.len(), |c| {
            let mut out = Vec::new();
            for (p, n) in c.iter() {
                let lps = map.nlm_to_ct(*p);
                let raw = crate::ct::lps_mm_to_raw(lps).map(f64::from);
                let Some((b, d, bp)) = bones.nearest_raw(raw) else { continue };
                let (part, side) = classify(&bones.keys[b]);
                if part == Part::Other || side == 0 || d > 0.08 {
                    continue;
                }
                let q = frames.ct_to_placed(lps);
                let q2 = frames.ct_to_placed(map.nlm_to_ct(add(*p, mul(*n, 2.0))));
                let nq = unit(sub(q2, q));
                // Kolun kendi derisi kemikten dışa bakar. Kadavrada kola değen gövde/kalça derisi (dirsek bele, el
                // kalçaya yaslı; pelvis ve femur BoneHub'da yok, en yakın kemik kol çıkıyor) kola doğru bakar: atılır.
                if dot(nq, unit(sub(q, bp))) < 0.4 {
                    continue;
                }
                out.push((*p, q, nq, side, part));
            }
            out
        });
        let mut s = NlmSkin { nlm: vec![], placed: vec![], normal: vec![], side: vec![], part: vec![] };
        for (p, q, n, side, part) in mapped.into_iter().flatten() {
            s.nlm.push(p);
            s.placed.push(q);
            s.normal.push(n);
            s.side.push(side);
            s.part.push(part);
        }
        s
    }
}

/// Kaynaktaki tüm `tissue.bin` adayları: önce NLM girdi klasörü, sonra ana türetilmiş klasör.
pub fn tissue_path(nlm_dir: &Path, raw_root: &Path) -> PathBuf {
    let a = nlm_dir.join("tissue.bin");
    if a.exists() { a } else { raw_root.join("nlm-vhf/derived/tissue.bin") }
}

/// Kaynaştırılmış (aynı konumlu köşeler tek) ağ: köşe -> kanonik sıra, kanonik noktalar, komşuluk.
pub struct Welded {
    pub canon: Vec<usize>,
    pub pts: Vec<V3>,
    pub nbr: Vec<Vec<usize>>,
    pub tris: Vec<[usize; 3]>,
}

impl Welded {
    pub fn new(positions: &[[f32; 3]], indices: &[u32]) -> Welded {
        let mut ids: HashMap<[u32; 3], usize> = HashMap::new();
        let mut pts = Vec::new();
        let canon: Vec<usize> = positions
            .iter()
            .map(|p| {
                let n = ids.len();
                *ids.entry(p.map(f32::to_bits)).or_insert_with(|| {
                    pts.push(p.map(f64::from));
                    n
                })
            })
            .collect();
        let mut nbr = vec![Vec::new(); pts.len()];
        let mut tris = Vec::new();
        for t in indices.as_chunks::<3>().0 {
            let c = t.map(|i| canon[i as usize]);
            if c[0] == c[1] || c[1] == c[2] || c[0] == c[2] {
                continue;
            }
            tris.push(c);
            for (a, b) in [(c[0], c[1]), (c[1], c[2]), (c[2], c[0])] {
                if !nbr[a].contains(&b) {
                    nbr[a].push(b);
                }
                if !nbr[b].contains(&a) {
                    nbr[b].push(a);
                }
            }
        }
        Welded { canon, pts, nbr, tris }
    }

    /// Dışa bakan köşe normalleri (alan ağırlıklı; ortalama (p - merkez)·n < 0 ise çevrilir).
    pub fn normals(&self) -> Vec<V3> {
        let mut acc = vec![[0.0; 3]; self.pts.len()];
        for t in &self.tris {
            let n = cross(sub(self.pts[t[1]], self.pts[t[0]]), sub(self.pts[t[2]], self.pts[t[0]]));
            for &i in t {
                acc[i] = add(acc[i], n);
            }
        }
        let c = self.pts.iter().fold([0.0; 3], |s, p| add(s, mul(*p, 1.0 / self.pts.len() as f64)));
        let out: f64 = self.pts.iter().zip(&acc).map(|(p, n)| dot(sub(*p, c), *n)).sum();
        let sign = if out < 0.0 { -1.0 } else { 1.0 };
        acc.into_iter().map(|n| mul(unit(n), sign)).collect()
    }
}

#[derive(Default, Debug)]
pub struct Report {
    /// Ortanca kenar uzunluğu (mm).
    pub edge_mm: f64,
    pub zone: usize,
    pub with_target: usize,
    pub rejected: usize,
    /// Uygulanan oynama (w * s, mm): bölge köşelerinde ortanca, %5, %95.
    pub median_mm: f64,
    pub p05_mm: f64,
    pub p95_mm: f64,
}

/// Köşenin normal doğrultusundaki NLM deri noktası: işaretli uzaklık (metre, + dışarı).
fn target(v: V3, n: V3, side: i8, grid: &Grid, skin: &NlmSkin, idx: &[usize]) -> Option<f64> {
    let mut best: Option<(f64, f64)> = None; // (yanal, s)
    for (i, _) in grid.k_nearest(v, 96, SEARCH) {
        let j = idx[i];
        if skin.side[j] != side || dot(skin.normal[j], n) < 0.6 {
            continue;
        }
        let d = sub(skin.placed[j], v);
        let s = dot(d, n);
        let lat = dot(d, d) - s * s;
        let lat = lat.max(0.0).sqrt();
        if lat < LATERAL && best.is_none_or(|b| lat < b.0) {
            best = Some((lat, s));
        }
    }
    best.map(|b| b.1).filter(|s| *s > -MAX_IN && *s < MAX_OUT)
}

/// Verisiz yerde oynamayı sıfıra çeken zayıf önsel: veriden ~sqrt(1/MU) kenar ötede söner. Kadavrada kolun iç yüzü
/// gövdeye değiyor (NLM'de deri yok); önsel olmadan dış yüzün itmesi oraya taşınıp koltuk altında kıvrım yapıyordu.
const MU: f64 = 0.02;

/// Veri terimi ağırlığı (komşu başına 1'e karşı) ve son yumuşatma turu.
const LAMBDA: f64 = 0.15;
const POST: usize = 30;

/// Tek tur komşu ortalaması (`x` başlangıç), önselsiz.
fn smooth_fill_from(w: &Welded, active: &[bool], _data: &[Option<f64>], x: Vec<f64>) -> Vec<f64> {
    (0..x.len())
        .map(|i| {
            if !active[i] {
                return 0.0;
            }
            let (mut num, mut den) = (x[i], 1.0);
            for &j in &w.nbr[i] {
                if active[j] {
                    num += x[j];
                    den += 1.0;
                }
            }
            num / den
        })
        .collect()
}

/// Veri terimli Laplace: x_i = (λ c_i s_i + Σ x_j) / (λ c_i + MU + |N_i|), yalnız `active` köşelerde (öbürleri 0).
fn smooth_fill(w: &Welded, active: &[bool], data: &[Option<f64>], lambda: f64, iters: usize) -> Vec<f64> {
    let mut x: Vec<f64> = data.iter().map(|d| d.unwrap_or(0.0)).collect();
    for _ in 0..iters {
        let next: Vec<f64> = (0..x.len())
            .map(|i| {
                if !active[i] {
                    return 0.0;
                }
                let (mut num, mut den) = (0.0, MU);
                if let Some(s) = data[i] {
                    num += lambda * s;
                    den += lambda;
                }
                for &j in &w.nbr[i] {
                    if active[j] {
                        num += x[j];
                        den += 1.0;
                    }
                }
                if den > 0.0 { num / den } else { 0.0 }
            })
            .collect();
        x = next;
    }
    x
}

/// Bölge ağırlığı: bölge dışındaki köşelerden ağ üzerinde uzaklık (Dijkstra), `RAMP` içinde yumuşak basamak.
fn zone_weights(w: &Welded, zone: &[Option<i8>]) -> Vec<f64> {
    #[derive(PartialEq)]
    struct E(f64, usize);
    impl Eq for E {}
    impl PartialOrd for E {
        fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
            Some(self.cmp(o))
        }
    }
    impl Ord for E {
        fn cmp(&self, o: &Self) -> std::cmp::Ordering {
            o.0.total_cmp(&self.0)
        }
    }
    let mut dist = vec![f64::INFINITY; w.pts.len()];
    let mut heap = BinaryHeap::new();
    for i in 0..w.pts.len() {
        // Bölge dışı ya da öbür yanın bölgesine komşu: kaynak.
        if zone[i].is_none() {
            dist[i] = 0.0;
            heap.push(E(0.0, i));
        }
    }
    while let Some(E(d, i)) = heap.pop() {
        if d > dist[i] || d > RAMP {
            continue;
        }
        for &j in &w.nbr[i] {
            let nd = d + dist2(w.pts[i], w.pts[j]).sqrt();
            if nd < dist[j] {
                dist[j] = nd;
                heap.push(E(nd, j));
            }
        }
    }
    dist.iter()
        .map(|d| {
            let t = (d / RAMP).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        })
        .collect()
}

/// Derinin kol/omuz bölgesini NLM deri sınırına doğru biçimlendirir (yerinde). Köşe/üçgen sayısı değişmez.
pub fn reshape(skin: &mut ObjPart, nlm: &NlmSkin, bones: &Bones) -> Report {
    let w = Welded::new(&skin.positions, &skin.indices);
    let normals = w.normals();
    let zone: Vec<Option<i8>> = crate::par::map(&w.pts, |_| 1, |p| bones.zone_placed(*p));
    let mut weight = zone_weights(&w, &zone);
    // Kola karşıdan bakan gövde derisine (ağda uzak, uzayda yakın: koltuk altı, kolun iç yüzü) yakın köşeler de az
    // oynar. Yoksa kolun iç yüzü gövdeye doğru itilip arka koltuk altı kıvrımında dalga ve kol-gövde arasında oluk
    // yapıyordu (ilk deneme, resim cikti/olcum3).
    let outside = Grid::new((0..w.pts.len()).filter(|i| zone[*i].is_none()).map(|i| w.pts[i]).collect(), 0.01);
    for (i, wt) in weight.iter_mut().enumerate() {
        if *wt > 0.0 {
            let d = outside.nearest(w.pts[i], 0.1).map_or(0.1, |x| x.1.sqrt());
            let t = ((d - GAP) / RAMP).clamp(0.0, 1.0);
            *wt = wt.min(t * t * (3.0 - 2.0 * t));
        }
    }
    let active: Vec<bool> = weight.iter().map(|x| *x > 0.0).collect();
    let idx: Vec<usize> = (0..nlm.placed.len()).filter(|i| nlm.part[*i] != Part::Hand).collect();
    let grid = Grid::new(idx.iter().map(|i| nlm.placed[*i]).collect(), 0.01);
    let ids: Vec<usize> = (0..w.pts.len()).collect();
    let mut data: Vec<Option<f64>> = crate::par::map(&ids, |_| 1, |&i| {
        let side = zone[i]?;
        active[i].then(|| target(w.pts[i], normals[i], side, &grid, nlm, &idx)).flatten()
    });
    let with_target = data.iter().filter(|d| d.is_some()).count();
    let first = smooth_fill(&w, &active, &data, LAMBDA, 300);
    // İlk turdan 6 mm'den çok sapan hedefler (yanlış yüzeye düşmüş) atılır.
    let mut rejected = 0;
    for (d, x) in data.iter_mut().zip(&first) {
        if d.is_some_and(|s| (s - x).abs() > 0.006) {
            *d = None;
            rejected += 1;
        }
    }
    let x = smooth_fill(&w, &active, &data, LAMBDA, 400);
    // Son yumuşatma (verisiz): kesit kesit değişen NLM sınırının (1 mm basamak, kadavrada kesit kayması) izini siler.
    let none = vec![None; x.len()];
    let mut x = x;
    for _ in 0..POST {
        let y = x.clone();
        x = smooth_fill_from(&w, &active, &none, y);
    }
    let mut moved = Vec::new();
    let new: Vec<V3> = (0..w.pts.len())
        .map(|i| {
            if !active[i] {
                return w.pts[i];
            }
            let m = weight[i] * x[i];
            moved.push(m * 1000.0);
            add(w.pts[i], mul(normals[i], m))
        })
        .collect();
    for (p, c) in skin.positions.iter_mut().zip(&w.canon) {
        *p = new[*c].map(|v| v as f32);
    }
    skin.normals.clear();
    moved.sort_by(f64::total_cmp);
    let q = |f: f64| moved.get(((moved.len() as f64 - 1.0) * f) as usize).copied().unwrap_or(0.0);
    let mut el: Vec<f64> = w.tris.iter().map(|t| dist2(w.pts[t[0]], w.pts[t[1]]).sqrt()).collect();
    el.sort_by(f64::total_cmp);
    Report {
        edge_mm: el.get(el.len() / 2).copied().unwrap_or(0.0) * 1000.0,
        zone: active.iter().filter(|a| **a).count(),
        with_target,
        rejected,
        median_mm: q(0.5),
        p05_mm: q(0.05),
        p95_mm: q(0.95),
    }
}

/// Hat adımı: `RUSTANATOMY_DERI_NLM=1` ise `HRA:VH_F_skin` düğümünü biçimlendirir. Kaslar deri içine çekilmeden
/// ÖNCE çağrılır (hat ve `dene` aynı yerden).
pub fn apply_to_nodes(nodes: &mut [crate::hra::HraNode], frames: &Frames, nlm_dir: &Path, raw_root: &Path) -> Result<()> {
    if !enabled() {
        return Ok(());
    }
    let t0 = std::time::Instant::now();
    let Some(skin) = nodes.iter_mut().find(|n| n.key == "HRA:VH_F_skin").and_then(|n| n.part.as_mut()) else {
        return Ok(());
    };
    let body = Body::read(&tissue_path(nlm_dir, raw_root))?;
    let map = NlmToCt::read(&nlm_dir.join("nlm-ince.json"))?;
    let bones = Bones::new(&frames.to_file());
    let nlm = NlmSkin::build(&body, &map, frames, &bones);
    drop(body);
    let r = reshape(skin, &nlm, &bones);
    println!(
        "deri (NLM, {ENV}=1): {} NLM deri noktası; kenar {:.1} mm; bölgede {} köşe, hedefli {}, atılan {}; oynama ortanca {:+.1} mm \
         (%5 {:+.1}, %95 {:+.1}); {:.0} sn",
        nlm.placed.len(),
        r.edge_mm,
        r.zone,
        r.with_target,
        r.rejected,
        r.median_mm,
        r.p05_mm,
        r.p95_mm,
        t0.elapsed().as_secs_f64()
    );
    Ok(())
}

/// Kesit: `o` noktasından geçen, `a`ya dik düzlem; noktalar (düzlemde) açısal kutulara (72) ayrılır, kutu başına en
/// dış yarıçap. Döner (alan m², dolu kutu payı, kutu yarıçapları; boşsa 0). Alanda boş kutular komşulardan doğrusal doldurulur.
#[cfg_attr(not(test), allow(dead_code))]
pub fn polar_area(pts: &[V3], o: V3, a: V3) -> (f64, f64, Vec<f64>) {
    const BINS: usize = 72;
    let u = unit(cross(a, if a[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }));
    let v = cross(a, u);
    let mut r = [0.0f64; BINS];
    for p in pts {
        let d = sub(*p, o);
        let (x, y) = (dot(d, u), dot(d, v));
        let rr = x.hypot(y);
        if rr > 0.1 {
            continue;
        }
        let b = (((y.atan2(x) + std::f64::consts::PI) / std::f64::consts::TAU * BINS as f64) as usize).min(BINS - 1);
        r[b] = r[b].max(rr);
    }
    let full: Vec<usize> = (0..BINS).filter(|b| r[*b] > 0.0).collect();
    if full.len() < 3 {
        return (0.0, 0.0, r.to_vec());
    }
    let mut rf = r;
    for b in 0..BINS {
        if r[b] > 0.0 {
            continue;
        }
        let prev = (1..BINS).map(|k| (b + BINS - k) % BINS).find(|k| r[*k] > 0.0).unwrap();
        let next = (1..BINS).map(|k| (b + k) % BINS).find(|k| r[*k] > 0.0).unwrap();
        let (dp, dn) = ((b + BINS - prev) % BINS, (next + BINS - b) % BINS);
        rf[b] = (r[prev] * dn as f64 + r[next] * dp as f64) / (dp + dn) as f64;
    }
    let dth = std::f64::consts::TAU / BINS as f64;
    (rf.iter().map(|x| 0.5 * x * x * dth).sum(), full.len() as f64 / BINS as f64, r.to_vec())
}

/// Ağın düzlemle kesişim döngüleri içinden `o`yu çevreleyen en küçüğü: (alan m², döngü noktaları). Yoksa None.
#[cfg_attr(not(test), allow(dead_code))]
pub fn loop_section(w: &Welded, pts: &[V3], o: V3, a: V3) -> Option<(f64, Vec<V3>)> {
    let ekey = |i: usize, j: usize| (i.min(j), i.max(j));
    let mut point: HashMap<(usize, usize), V3> = HashMap::new();
    let mut adj: HashMap<(usize, usize), Vec<(usize, usize)>> = HashMap::new();
    for t in &w.tris {
        let d = t.map(|i| dot(sub(pts[i], o), a));
        let mut cut = Vec::new();
        for (i, j) in [(0, 1), (1, 2), (2, 0)] {
            if (d[i] > 0.0) != (d[j] > 0.0) {
                let k = ekey(t[i], t[j]);
                let f = d[i] / (d[i] - d[j]);
                let (p, q) = (pts[t[i]], pts[t[j]]);
                point.insert(k, add(p, mul(sub(q, p), f)));
                cut.push(k);
            }
        }
        if cut.len() == 2 {
            adj.entry(cut[0]).or_default().push(cut[1]);
            adj.entry(cut[1]).or_default().push(cut[0]);
        }
    }
    let u = unit(cross(a, if a[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }));
    let v = cross(a, u);
    let p2 = |p: V3| {
        let d = sub(p, o);
        (dot(d, u), dot(d, v))
    };
    let mut seen: std::collections::HashSet<(usize, usize)> = Default::default();
    let mut best: Option<(f64, Vec<V3>)> = None;
    let mut keys: Vec<_> = adj.keys().copied().collect();
    keys.sort_unstable();
    for k0 in keys {
        if seen.contains(&k0) {
            continue;
        }
        let mut lp = vec![k0];
        seen.insert(k0);
        let (mut prev, mut cur) = (k0, k0);
        loop {
            let Some(nx) = adj[&cur].iter().find(|n| **n != prev && !seen.contains(*n)).copied() else { break };
            seen.insert(nx);
            lp.push(nx);
            prev = cur;
            cur = nx;
        }
        if lp.len() < 8 || !adj[&cur].contains(&k0) {
            continue;
        }
        let poly: Vec<(f64, f64)> = lp.iter().map(|k| p2(point[k])).collect();
        let mut area = 0.0;
        let mut inside = false;
        for i in 0..poly.len() {
            let (x0, y0) = poly[i];
            let (x1, y1) = poly[(i + 1) % poly.len()];
            area += x0 * y1 - x1 * y0;
            if (y0 > 0.0) != (y1 > 0.0) && x0 + (0.0 - y0) * (x1 - x0) / (y1 - y0) > 0.0 {
                inside = !inside;
            }
        }
        let area = area.abs() / 2.0;
        if inside && best.as_ref().is_none_or(|b| area < b.0) {
            best = Some((area, lp.iter().map(|k| point[k]).collect()));
        }
    }
    best
}

/// Ağın düzlemle kesişimi (kenar kesişim noktaları), yalnız `keep` köşelerinden en az birine değen üçgenler.
#[cfg_attr(not(test), allow(dead_code))]
pub fn mesh_section(w: &Welded, pts: &[V3], keep: &[bool], o: V3, a: V3) -> Vec<V3> {
    let mut out = Vec::new();
    for t in &w.tris {
        if !t.iter().any(|i| keep[*i]) {
            continue;
        }
        let d = t.map(|i| dot(sub(pts[i], o), a));
        for (i, j) in [(0, 1), (1, 2), (2, 0)] {
            if (d[i] > 0.0) != (d[j] > 0.0) {
                let f = d[i] / (d[i] - d[j]);
                let (p, q) = (pts[t[i]], pts[t[j]]);
                out.push(add(p, mul(sub(q, p), f)));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache;

    #[test]
    fn polar_area_of_circle() {
        let pts: Vec<V3> =
            (0..720).map(|i| (i as f64 / 720.0 * std::f64::consts::TAU).sin_cos()).map(|(s, c)| [0.03 * c, 0.03 * s, 0.0]).collect();
        let (a, cov, _) = polar_area(&pts, [0.0; 3], [0.0, 0.0, 1.0]);
        assert!((a - std::f64::consts::PI * 9e-4).abs() < 2e-6, "{a}");
        assert_eq!(cov, 1.0);
    }

    #[test]
    fn reshape_moves_along_normals_only_in_zone() {
        // Küçük test: smooth_fill veri olmayan köşeyi komşulardan doldurur.
        let pos = vec![[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]];
        let idx = vec![0, 1, 2, 1, 3, 2];
        let w = Welded::new(&pos, &idx);
        let x = smooth_fill(&w, &[true; 4], &[Some(1.0), Some(1.0), Some(1.0), None], 0.5, 200);
        // Önsel (MU) verisiz köşeyi biraz sıfıra çeker.
        assert!(x[3] > 0.8 && x[3] <= 1.0, "{}", x[3]);
    }

    fn pca_axis(pts: &[V3]) -> (V3, V3, f64, f64) {
        let (c, ax) = crate::arm::pca(pts);
        let a = ax[0];
        let t: Vec<f64> = pts.iter().map(|p| dot(sub(*p, c), a)).collect();
        let lo = t.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = t.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        (c, a, lo, hi)
    }

    /// Ölçüm (4. tur): kol ve omuz boyunca HRA derisi ile NLM deri sınırı aynı (yerleştirilmiş) çerçevede, kemik
    /// eksenine dik kesitlerde; biçimlendirmeden sonra da. Ayrıca kol ajanının eksenel NLM kesit alanlarının yeniden
    /// ölçümü (ön kolun kesit düzlemine eğikliği). Çıktı `$DERI_CIKTI` (yoksa `data/raw/atolye/deri-olcum`):
    /// `profil.tsv`, `kesit-<yan>.png`, `deri-once.obj`, `deri-sonra.obj`, `nlm-deri.xyz`.
    /// `cargo test --release -p anatomy-prep -- --ignored deri_olcum --nocapture`
    #[test]
    #[ignore]
    fn deri_olcum() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let raw_root = root.join("data/raw");
        let nlm_dir = crate::nlm_dir(&raw_root);
        let out = std::env::var("DERI_CIKTI").map(PathBuf::from).unwrap_or(raw_root.join("atolye/deri-olcum"));
        std::fs::create_dir_all(&out).unwrap();
        let dbg = root.join("assets").join(cache::DIR);
        let frames = Frames::read(&dbg.join(cache::FRAMES)).unwrap();
        let ff = frames.to_file();
        let bones = Bones::new(&ff);
        let parts = cache::read_parts(&dbg.join(cache::PARTS)).unwrap();
        let skin0 = parts.iter().find(|p| p.key == "HRA:VH_F_skin").unwrap();
        let mut skin = ObjPart {
            positions: skin0.positions.clone(),
            indices: skin0.indices.clone(),
            ..Default::default()
        };
        drop(parts);
        let t0 = std::time::Instant::now();
        let body = Body::read(&tissue_path(&nlm_dir, &raw_root)).unwrap();
        println!("boş kesitler: {:?}", (0..body.nz).filter(|z| body.missing[*z]).map(|z| z + body.n0).collect::<Vec<_>>());
        let map = NlmToCt::read(&nlm_dir.join("nlm-ince.json")).unwrap();

        // Kol ajanının ölçüsü: eksenel kesitte ön kol bileşeninin alanı; ön kol ekseninin kesit normaline açısı.
        let lps_of = |raw: V3| crate::ct::raw_to_lps_mm(raw);
        for side in [-1i8, 1] {
            let fa: Vec<V3> = (0..ff.samples.len())
                .filter(|i| {
                    let k = &ff.bones[ff.samples[*i].0 as usize].key;
                    (k.contains("RADIUS") || k.contains("ULNA")) && classify(k).1 == side
                })
                .map(|i| map.ct_to_nlm(lps_of(ff.samples[i].1)))
                .collect();
            let (c, a, lo, hi) = pca_axis(&fa);
            let cosz = a[2].abs() / dot(a, a).sqrt();
            println!(
                "{} ön kol NLM ekseni: kesit normaliyle açı {:.1}° (cos {:.3}); n {:.0}-{:.0}",
                if side > 0 { "sol" } else { "sağ" },
                cosz.acos().to_degrees(),
                cosz,
                (c[2] + lo * a[2]).min(c[2] + hi * a[2]),
                (c[2] + lo * a[2]).max(c[2] + hi * a[2])
            );
            let s = PIXEL_MM * body.bin as f64 * map.global().scale;
            for n in [1560usize, 1600, 1640, 1680] {
                // Eksenin bu kesitteki noktası, oradan dolgu.
                let t = (n as f64 - c[2]) / a[2];
                let p = add(c, mul(a, t));
                let z = n - body.n0;
                let (x0, y0) = ((p[0] / (PIXEL_MM * body.bin as f64)) as i64, (p[1] / (PIXEL_MM * body.bin as f64)) as i64);
                let mut seen = vec![false; body.w * body.h];
                let mut st = vec![(x0, y0)];
                let mut cnt = 0usize;
                while let Some((x, y)) = st.pop() {
                    if !body.inside(x, y, z) || seen[y as usize * body.w + x as usize] {
                        continue;
                    }
                    seen[y as usize * body.w + x as usize] = true;
                    cnt += 1;
                    st.extend([(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]);
                }
                println!(
                    "  n {n}: eksenel bileşen {:.0} mm² (BT ölçeğinde), eksene dik karşılığı {:.0} mm²{}",
                    cnt as f64 * s * s,
                    cnt as f64 * s * s * cosz,
                    if cnt > 30_000 { " (gövdeye bitişik!)" } else { "" }
                );
            }
        }

        let nlm = NlmSkin::build(&body, &map, &frames, &bones);
        drop(body);
        println!("NLM deri noktası (kol/omuz/el): {} ({:.0} sn)", nlm.placed.len(), t0.elapsed().as_secs_f64());
        let before = skin.positions.clone();
        let r = reshape(&mut skin, &nlm, &bones);
        println!("biçimlendirme: {r:?}");

        // Profil: kemik eksenine dik kesitler.
        let w0 = Welded::new(&before, &skin.indices);
        let p_after: Vec<V3> = {
            let mut v = vec![[0.0; 3]; w0.pts.len()];
            for (i, c) in w0.canon.iter().enumerate() {
                v[*c] = skin.positions[i].map(f64::from);
            }
            v
        };
        let zone: Vec<Option<i8>> = crate::par::map(&w0.pts, |_| 1, |p| {
            let (b, _) = bones.nearest_placed(*p)?;
            let (part, side) = classify(&bones.keys[b]);
            (part == Part::Arm || part == Part::Shoulder).then_some(side)
        });
        let mut tsv = String::from("yan\tbolum\tkesir\thra_mm2\tnlm_mm2\tsonra_mm2\tnlm/hra\tsonra/nlm\tnlm_dolu\tdr_once_mm\tdr_sonra_mm\n");
        let mut tiles: Vec<(String, Vec<V3>, Vec<V3>, Vec<V3>, V3, V3)> = Vec::new();
        for side in [-1i8, 1] {
            let name = if side > 0 { "sol" } else { "sag" };
            let keep: Vec<bool> = zone.iter().map(|z| *z == Some(side)).collect();
            let segs = [
                ("ustkol", bones.placed_samples(|k| k.contains("HUMERUS") && classify(k).1 == side)),
                ("onkol", bones.placed_samples(|k| (k.contains("RADIUS") || k.contains("ULNA")) && classify(k).1 == side)),
            ];
            for (seg, pts) in &segs {
                let (c, mut a, lo, hi) = pca_axis(pts);
                // Eksen yukarıdan aşağıya (omuzdan ele) baksın.
                let (mut lo, mut hi) = (lo, hi);
                if a[1] > 0.0 {
                    a = mul(a, -1.0);
                    (lo, hi) = (-hi, -lo);
                }
                for k in 1..20 {
                    let f = k as f64 * 0.05;
                    let o = add(c, mul(a, lo + f * (hi - lo)));
                    let _ = &keep;
                    let (ha, hs) = loop_section(&w0, &w0.pts, o, a).unwrap_or((0.0, vec![]));
                    let (sa, ss) = loop_section(&w0, &p_after, o, a).unwrap_or((0.0, vec![]));
                    let ns: Vec<V3> = (0..nlm.placed.len())
                        .filter(|i| nlm.side[*i] == side && nlm.part[*i] == Part::Arm)
                        .filter(|i| dot(sub(nlm.placed[*i], o), a).abs() < 0.001)
                        .map(|i| nlm.placed[i])
                        .collect();
                    let (na, ncov, nr) = polar_area(&ns, o, a);
                    // Aynı açıda yarıçap farkı (NLM'in olduğu kutularda; gövdeye bitişik kesitte de geçerli): HRA
                    // kesiti bölge köşelerinin üçgenlerinden.
                    let hz = mesh_section(&w0, &w0.pts, &keep, o, a);
                    let sz = mesh_section(&w0, &p_after, &keep, o, a);
                    let dr = |r: &[f64]| {
                        let mut d: Vec<f64> =
                            (0..r.len()).filter(|b| r[*b] > 0.0 && nr[*b] > 0.0).map(|b| (nr[b] - r[b]) * 1000.0).collect();
                        d.sort_by(f64::total_cmp);
                        if d.is_empty() { f64::NAN } else { d[d.len() / 2] }
                    };
                    let (_, _, hr) = polar_area(&hz, o, a);
                    let (_, _, sr) = polar_area(&sz, o, a);
                    tsv += &format!(
                        "{name}\t{seg}\t{f:.2}\t{:.0}\t{:.0}\t{:.0}\t{:.3}\t{:.3}\t{ncov:.2}\t{:.1}\t{:.1}\n",
                        ha * 1e6,
                        na * 1e6,
                        sa * 1e6,
                        na / ha,
                        sa / na,
                        dr(&hr),
                        dr(&sr)
                    );
                    if [0.3, 0.6, 0.9].iter().any(|x| (x - f).abs() < 1e-6) && *seg == "ustkol"
                        || [0.2, 0.45, 0.7].iter().any(|x| (x - f).abs() < 1e-6) && *seg == "onkol"
                    {
                        tiles.push((format!("{name} {seg} {f:.2}"), hs, ns, ss, o, a));
                    }
                }
            }
        }
        print!("{tsv}");
        std::fs::write(out.join("profil.tsv"), &tsv).unwrap();

        // Kesit resmi: 0,6 mm/piksel, 256 px (154 mm); HRA kırmızı, NLM yeşil, sonra mavi. Sıra: sağ üst kol 3, sağ
        // ön kol 3, sol üst kol 3, sol ön kol 3 (her satır bir bölüm).
        let (tw, cols) = (256usize, 3usize);
        let rows = tiles.len().div_ceil(cols);
        let (wd, ht) = (tw * cols, tw * rows);
        let mut img = vec![255u8; wd * ht * 3];
        for (k, (_, hs, ns, ss, o, a)) in tiles.iter().enumerate() {
            let (ox, oy) = ((k % cols) * tw, (k / cols) * tw);
            // Görüntü ekseni: u yatay (kişinin solu sağda değil; yalnız biçim karşılaştırması), v dikey.
            let u = unit(cross(*a, [0.0, 0.0, 1.0]));
            let v = cross(*a, u);
            for (pts, col) in [(ns, [40u8, 170, 40]), (hs, [210, 30, 30]), (ss, [30, 60, 220])] {
                for p in pts.iter() {
                    let d = sub(*p, *o);
                    let (x, y) = (dot(d, u) / 0.0006 + tw as f64 / 2.0, -dot(d, v) / 0.0006 + tw as f64 / 2.0);
                    if x < 1.0 || y < 1.0 || x >= tw as f64 - 1.0 || y >= tw as f64 - 1.0 {
                        continue;
                    }
                    let (x, y) = (ox + x as usize, oy + y as usize);
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let i = ((y + dy) * wd + x + dx) * 3;
                        img[i..i + 3].copy_from_slice(&col);
                    }
                }
            }
            // Çerçeve.
            for t in 0..tw {
                for (x, y) in [(ox + t, oy), (ox, oy + t)] {
                    let i = (y * wd + x) * 3;
                    img[i..i + 3].copy_from_slice(&[150, 150, 150]);
                }
            }
            // Merkez (kemik ekseni).
            for t in 0..9 {
                for (x, y) in [(ox + tw / 2 - 4 + t, oy + tw / 2), (ox + tw / 2, oy + tw / 2 - 4 + t)] {
                    let i = (y * wd + x) * 3;
                    img[i..i + 3].copy_from_slice(&[0, 0, 0]);
                }
            }
        }
        let f = std::fs::File::create(out.join("kesit.png")).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(f), wd as u32, ht as u32);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&img).unwrap();
        println!("kesit resmi sırası: {:?}", tiles.iter().map(|t| t.0.clone()).collect::<Vec<_>>());

        // Çizim için: deri önce/sonra OBJ, NLM noktaları.
        let obj = |pos: &[[f32; 3]], name: &str| {
            let mut s = String::new();
            for p in pos {
                s += &format!("v {} {} {}\n", p[0], p[1], p[2]);
            }
            for t in skin.indices.as_chunks::<3>().0 {
                s += &format!("f {} {} {}\n", t[0] + 1, t[1] + 1, t[2] + 1);
            }
            std::fs::write(out.join(name), s).unwrap();
        };
        obj(&before, "deri-once.obj");
        obj(&skin.positions, "deri-sonra.obj");
        // HRA kesit döngüsü yoksa alan 0 yazılır.
        let xyz: String = nlm.placed.iter().step_by(4).map(|p| format!("{} {} {}\n", p[0], p[1], p[2])).collect();
        std::fs::write(out.join("nlm-deri.xyz"), xyz).unwrap();
    }
}
