//! NLM kadın renkli kesitlerinden doku sınıfı hacmi (kas / yağ / kemik / organ); üst gövde kaslarının
//! ayrılması için ilk adım (docs/veri-kaynaklari.md 3.7).
//!
//! Izgara: `nlm::Volume::read(root, 1001, 1909, 3)` ile aynı (bin 3, 682 x 405 x 909, z = n - 1001).
//! Yöntem (kendi kendini eğiten Naive Bayes + uzamsal önseller):
//! 1. Gövde: kenardan dolgu (doku olmayan) + BT'de gövdeyle örtüşen 2B bileşenler (etiket kartı vb. atılır).
//!    Kesitin en büyük bileşeni gövde, diğerleri gövdeden ayrı kollar (orada BT kayık: kullanılmaz).
//! 2. Renk düzeltme: kesit başına, BT'nin kesin yağ dediği (komşulukta ham <= 960) piksellerin ortanca rengi
//!    hacmin ortancasına çekilir (kanal başına kazanç, z'de ±10 kesit kayan ortanca).
//! 3. Maskeler (`mesh_flags`): önbellekteki ağlar yerleştirilmiş çerçevede 1 mm'de vokselleştirilir, ızgara
//!    `ForwardMap` (ızgara -> BT LPS -> yerleştirilmiş, 4 voksellik kafes, katlanan yerler atılır) ile okunur.
//!    HRA organları: üçgen boyama + kapatma + kesit doldurma (parça yüzeyleri kapalı değil); kas atlası
//!    (`MALE:`) ve BoneHub kemikleri: çift-kesişim (kafatası, kanal, diyafram kubbesi içi dolmasın).
//! 4. Tohumlar (yalnız gövdede): yağ = BT komşuluğu <= 960; kemik = BT >= 1300 ya da BoneHub içi ve >= 1100
//!    (ilik); kas = atlas içi, organ boşluğu dışı, BT 1010-1110; organ = karaciğer, dalak, böbrek,
//!    bağırsak çekirdekleri (kalp: kalp kası renkte kas gibi; akciğer: koyu kaslarla karışıyor).
//! 5. Özellikler: düzeltilmiş renk (parlaklık + iki renklilik, 24^3 ortak histogram, renk uzayında 3x3x3
//!    yumuşatılmış), doku (5x5 değişim katsayısı, ağırlık 0,5), BT (24 kutu, ağırlık 0,5).
//! 6. Organ önseli: boşluk (büyük organların kesit dışbükey zarfı) dışında -3, içinde atlasta -1, değilse +1,5.
//!    Sonsal kesitte 3x3 ortalanır, en büyüğü; < 0,5 ise belirsiz; kas ama renk kas tohumlarının en seyrek
//!    %3'ünde ise boşlukta organ, değilse belirsiz. BoneHub içi (2 voksel aşındırılmış) yağ değilse kemik;
//!    HRA organ maskesi (2 voksel genişletilmiş) içinde kas/belirsiz -> organ. Gövde içi hava/siyah -> organ.
//!
//! Çıktı `tissue.bin`: b"RAMV", u32 sürüm 1, u32 w, h, nz, bin, n0, sonra w*h*nz bayt (x en hızlı).
//! `tissue-prob.bin`: b"RAMP", aynı başlık, kas sonsal olasılığı 0-255 (organ maskesi ve kemik içinde 0).

// Henüz hatta bağlı değil; testlerden çağrılıyor.
#![allow(dead_code)]

use crate::frames::Frames;
use crate::icp::{Similarity, V3};
use crate::nlm::{flood_outside, Volume, PIXEL_MM};
use anyhow::{ensure, Context, Result};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const N0: usize = 1001;
pub const N1: usize = 1909;
pub const BIN: usize = 3;

pub const OUT: u8 = 0;
pub const FAT: u8 = 1;
pub const MUSCLE: u8 = 2;
pub const BONE: u8 = 3;
pub const ORGAN: u8 = 4;
pub const UNSURE: u8 = 5;

/// Makine paylaşımlı: en çok 4 iş parçacığı.
const THREADS: usize = 4;

const W0: usize = 2048;
const H0: usize = 1216;
const REGIONS: [&str; 3] = ["head", "thorax", "abdomen"];

// Maske bitleri (`flags`).
type Flag = u16;
const F_ATLAS: Flag = 1;
const F_HEART: Flag = 2;
const F_LIVER: Flag = 4;
const F_SPLEEN: Flag = 8;
const F_KIDNEY: Flag = 16;
const F_LUNG: Flag = 32;
const F_BOWEL: Flag = 64;
const F_OTHER: Flag = 128;
const F_ORGANS: Flag = F_HEART | F_LIVER | F_SPLEEN | F_KIDNEY | F_LUNG | F_BOWEL | F_OTHER;
/// Organ tohumu verebilecek organlar (kalp/damar ve "diğer" hariç).
const F_SEED_ORGANS: Flag = F_LIVER | F_SPLEEN | F_KIDNEY | F_BOWEL;
/// BoneHub kemikleri (BT'den; ilik dahil iç).
const F_BONE: Flag = 256;
/// Organ "boşluğu" önseli için: organ maskeleri ("diğer" hariç).
const F_CAVITY_ORGANS: Flag = F_LIVER | F_SPLEEN | F_KIDNEY | F_LUNG | F_BOWEL;

/// `data`yı `len` uzunluklu dilimlere bölüp `THREADS` iş parçacığında işler: f(dilim no, dilim).
fn par_slices<T: Send>(data: &mut [T], len: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    let jobs = Mutex::new(data.chunks_mut(len).enumerate().collect::<Vec<_>>());
    std::thread::scope(|s| {
        for _ in 0..THREADS {
            s.spawn(|| loop {
                let Some((i, d)) = jobs.lock().unwrap().pop() else {
                    return;
                };
                f(i, d);
            });
        }
    });
}

/// `0..n` üzerinde paralel eşleme (sıra korunur).
fn par_map<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let mut out: Vec<Option<T>> = (0..n).map(|_| None).collect();
    par_slices(&mut out, 1, |i, o| o[0] = Some(f(i)));
    out.into_iter().map(Option::unwrap).collect()
}

fn png_path(root: &Path, n: usize) -> Option<PathBuf> {
    REGIONS
        .iter()
        .map(|r| root.join(r).join(format!("avf{n}a.png")))
        .find(|p| p.exists())
}

/// `nlm::Volume::read` ile aynı sonuç, ama en çok `THREADS` iş parçacığıyla.
pub fn read_rgb(root: &Path, n0: usize, n1: usize, bin: usize) -> Result<Volume> {
    let (w, h, nz) = (W0 / bin, H0 / bin, n1 - n0 + 1);
    let mut rgb = vec![0u8; w * h * 3 * nz];
    let missing = Mutex::new(Vec::new());
    let err = Mutex::new(None);
    par_slices(&mut rgb, w * h * 3, |z, out| {
        let n = n0 + z;
        let r = (|| -> Result<bool> {
            let Some(f) = png_path(root, n) else {
                return Ok(false);
            };
            let dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&f)?));
            let mut r = dec.read_info()?;
            let mut buf = vec![0u8; r.output_buffer_size().context("png boyutu")?];
            let info = r.next_frame(&mut buf)?;
            if (info.width as usize, info.height as usize) != (W0, H0)
                || info.color_type != png::ColorType::Rgb
            {
                return Ok(false);
            }
            for y in 0..h {
                for x in 0..w {
                    for c in 0..3 {
                        let mut sum = 0u32;
                        for dy in 0..bin {
                            for dx in 0..bin {
                                sum += buf[((y * bin + dy) * W0 + x * bin + dx) * 3 + c] as u32;
                            }
                        }
                        out[(y * w + x) * 3 + c] = (sum / (bin * bin) as u32) as u8;
                    }
                }
            }
            Ok(out.iter().max() != out.iter().min())
        })();
        match r {
            Ok(true) => {}
            Ok(false) => missing.lock().unwrap().push(n),
            Err(e) => *err.lock().unwrap() = Some(e),
        }
    });
    if let Some(e) = err.into_inner().unwrap() {
        return Err(e);
    }
    let mut missing = missing.into_inner().unwrap();
    missing.sort_unstable();
    Ok(Volume {
        n0,
        nz,
        w,
        h,
        bin,
        rgb,
        missing,
    })
}

/// `nlm-register.json` ({scale, rot, trans}): NLM mm -> BT LPS mm.
pub fn read_register(path: &Path) -> Result<Similarity> {
    let j: serde_json::Value = serde_json::from_slice(&std::fs::read(path)?)?;
    let f = |v: &serde_json::Value| v.as_f64().context("sayı değil");
    let rot = j["rot"].as_array().context("rot")?;
    ensure!(rot.len() == 3, "rot 3x3 değil");
    let mut r = [[0.0; 3]; 3];
    for i in 0..3 {
        for k in 0..3 {
            r[i][k] = f(&rot[i][k])?;
        }
    }
    Ok(Similarity {
        scale: f(&j["scale"])?,
        rot: r,
        trans: [0, 1, 2].map(|i| f(&j["trans"][i]).unwrap_or(f64::NAN)),
    })
}

/// BT'yi ızgaraya örnekler (en yakın komşu); görüş alanı / hacim dışı 0.
pub fn sample_ct(v: &Volume, reg: &(dyn Fn(V3) -> V3 + Sync), ct: &Path) -> Result<Vec<u16>> {
    let mut kmin = f64::MAX;
    let mut kmax = f64::MIN;
    for z in [0, v.nz - 1] {
        for (x, y) in [(0, 0), (v.w - 1, 0), (0, v.h - 1), (v.w - 1, v.h - 1)] {
            let p = reg(v.mm(x as f64, y as f64, z));
            kmin = kmin.min(p[2]);
            kmax = kmax.max(p[2]);
        }
    }
    let k0 = (kmin.floor() as i64 - 1).max(0) as usize;
    let k1 = ((kmax.ceil() as i64 + 2).max(1) as usize).min(1727);
    let s = crate::ct::read_slab(ct, k0, k1)?;
    let mut out = vec![0u16; v.w * v.h * v.nz];
    par_slices(&mut out, v.w * v.h, |z, o| {
        for y in 0..v.h {
            for x in 0..v.w {
                let p = reg(v.mm(x as f64, y as f64, z));
                let (i, j, k) = (
                    (p[0] / s.spacing[0]).round(),
                    (p[1] / s.spacing[1]).round(),
                    (p[2] / s.spacing[2]).round(),
                );
                if i >= 0.0
                    && j >= 0.0
                    && k >= k0 as f64
                    && (i as usize) < s.nx
                    && (j as usize) < s.ny
                    && (k as usize) < k1
                {
                    o[y * v.w + x] = s.at(i as usize, j as usize, k as usize);
                }
            }
        }
    });
    Ok(out)
}

/// 3B ikili hacim (x en hızlı).
#[derive(Clone)]
pub struct Bits {
    pub n: [usize; 3],
    pub b: Vec<bool>,
}

impl Bits {
    pub fn new(n: [usize; 3]) -> Bits {
        Bits {
            n,
            b: vec![false; n[0] * n[1] * n[2]],
        }
    }
    fn idx(&self, x: usize, y: usize, z: usize) -> usize {
        x + self.n[0] * (y + self.n[1] * z)
    }
    /// Kutu biçimli genişletme (yarıçap r, eksen başına ayrık en büyük süzgeç).
    pub fn dilate(&mut self, r: usize) {
        for ax in 0..3 {
            self.max_axis(ax, r);
        }
    }
    pub fn erode(&mut self, r: usize) {
        self.b.iter_mut().for_each(|v| *v = !*v);
        self.dilate(r);
        self.b.iter_mut().for_each(|v| *v = !*v);
    }
    /// Kesitte (x, y) yalnız.
    pub fn dilate_xy(&mut self, r: usize) {
        self.max_axis(0, r);
        self.max_axis(1, r);
    }
    /// Kesit başına (z) dışbükey zarfın içini doldurur (zarf: işaretli piksel köşeleri, Andrew algoritması).
    pub fn hull_fill_xy(&mut self) {
        let [w, h, _] = self.n;
        for sl in self.b.chunks_mut(w * h) {
            // Satır başına en sol ve en sağ piksel yeter.
            let mut pts: Vec<(i64, i64)> = Vec::new();
            for y in 0..h {
                let row = &sl[y * w..(y + 1) * w];
                if let (Some(a), Some(b)) =
                    (row.iter().position(|v| *v), row.iter().rposition(|v| *v))
                {
                    pts.push((a as i64, y as i64));
                    pts.push((b as i64, y as i64));
                }
            }
            if pts.len() < 3 {
                continue;
            }
            let hull = convex_hull(pts);
            for y in 0..h {
                // Zarfın bu satırla kesişim aralığı.
                let (mut lo, mut hi) = (f64::MAX, f64::MIN);
                let yf = y as f64;
                for k in 0..hull.len() {
                    let (a, b) = (hull[k], hull[(k + 1) % hull.len()]);
                    let (ya, yb) = (a.1 as f64, b.1 as f64);
                    if (ya - yf) * (yb - yf) > 0.0 {
                        continue;
                    }
                    let xs = if ya == yb {
                        vec![a.0 as f64, b.0 as f64]
                    } else {
                        vec![a.0 as f64 + (yf - ya) / (yb - ya) * (b.0 - a.0) as f64]
                    };
                    for x in xs {
                        lo = lo.min(x);
                        hi = hi.max(x);
                    }
                }
                if lo <= hi {
                    for x in lo.ceil().max(0.0) as usize..=(hi.floor() as usize).min(w - 1) {
                        sl[y * w + x] = true;
                    }
                }
            }
        }
    }
    fn max_axis(&mut self, ax: usize, r: usize) {
        let n = self.n;
        let stride = [1, n[0], n[0] * n[1]][ax];
        let len = n[ax];
        let src = self.b.clone();
        let mut line = vec![false; len];
        // Eksene dik her çizgi.
        let (a, b) = match ax {
            0 => (n[1], n[2]),
            1 => (n[0], n[2]),
            _ => (n[0], n[1]),
        };
        for i in 0..a {
            for j in 0..b {
                let base = match ax {
                    0 => self.idx(0, i, j),
                    1 => self.idx(i, 0, j),
                    _ => self.idx(i, j, 0),
                };
                // Son "true"ya uzaklıkla ileri-geri tarama.
                let mut last: i64 = -(r as i64) - 1;
                for (k, l) in line.iter_mut().enumerate() {
                    if src[base + k * stride] {
                        last = k as i64;
                    }
                    *l = k as i64 - last <= r as i64;
                }
                let mut next: i64 = len as i64 + r as i64 + 1;
                for k in (0..len).rev() {
                    if src[base + k * stride] {
                        next = k as i64;
                    }
                    self.b[base + k * stride] = line[k] || next - k as i64 <= r as i64;
                }
            }
        }
    }
}

/// Dışbükey zarf (saat yönünün tersi), Andrew'un monoton zincir algoritması.
fn convex_hull(mut p: Vec<(i64, i64)>) -> Vec<(i64, i64)> {
    p.sort_unstable();
    p.dedup();
    if p.len() < 3 {
        return p;
    }
    let cross = |o: (i64, i64), a: (i64, i64), b: (i64, i64)| {
        (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
    };
    let mut lower: Vec<(i64, i64)> = Vec::new();
    for &q in &p {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], q) <= 0 {
            lower.pop();
        }
        lower.push(q);
    }
    let mut upper: Vec<(i64, i64)> = Vec::new();
    for &q in p.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], q) <= 0 {
            upper.pop();
        }
        upper.push(q);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

/// Üçgenleri (ızgara koordinatı, voksel birimi) yüzey olarak vokseller, `close` kadar kapatır, kesit kesit
/// (z) içini doldurur. Kapalı olmayan HRA parça yüzeyleri (ör. karaciğer kapsülü) için de çalışır.
pub fn splat_fill(tris: &[[V3; 3]], n: [usize; 3], close: usize) -> Bits {
    let mut out = Bits::new(n);
    for i in splat_fill_idx(tris, n, close) {
        out.b[i as usize] = true;
    }
    out
}

/// `splat_fill`, ama yalnız içerideki vokselların ızgara indeksleri (tam ızgara ayırmaz).
pub fn splat_fill_idx(tris: &[[V3; 3]], n: [usize; 3], close: usize) -> Vec<u32> {
    let mut out = Vec::new();
    if tris.is_empty() {
        return out;
    }
    let m = close as i64 + 2;
    let mut lo = [i64::MAX; 3];
    let mut hi = [i64::MIN; 3];
    for t in tris {
        for p in t {
            for a in 0..3 {
                lo[a] = lo[a].min(p[a].round() as i64 - m);
                hi[a] = hi[a].max(p[a].round() as i64 + m);
            }
        }
    }
    for a in 0..3 {
        lo[a] = lo[a].max(-m);
        hi[a] = hi[a].min(n[a] as i64 - 1 + m);
        if lo[a] > hi[a] {
            return out;
        }
    }
    let ln = [0, 1, 2].map(|a| (hi[a] - lo[a] + 1) as usize);
    let mut loc = Bits::new(ln);
    for t in tris {
        let e = |a: usize, b: usize| {
            (0..3)
                .map(|k| (t[a][k] - t[b][k]).powi(2))
                .sum::<f64>()
                .sqrt()
        };
        let steps = ((e(0, 1).max(e(1, 2)).max(e(0, 2)) / 0.5).ceil() as usize).max(1);
        for i in 0..=steps {
            for j in 0..=steps - i {
                let (u, v) = (i as f64 / steps as f64, j as f64 / steps as f64);
                let p =
                    [0, 1, 2].map(|k| t[0][k] + u * (t[1][k] - t[0][k]) + v * (t[2][k] - t[0][k]));
                let q = [0, 1, 2].map(|k| p[k].round() as i64 - lo[k]);
                if (0..3).all(|k| q[k] >= 0 && (q[k] as usize) < ln[k]) {
                    let ix = loc.idx(q[0] as usize, q[1] as usize, q[2] as usize);
                    loc.b[ix] = true;
                }
            }
        }
    }
    loc.dilate(close);
    let s = ln[0] * ln[1];
    for z in 0..ln[2] {
        let sl = &loc.b[z * s..(z + 1) * s];
        let o = flood_outside(ln[0], ln[1], |x, y| sl[y * ln[0] + x]);
        for (i, v) in o.iter().enumerate() {
            if !v {
                loc.b[z * s + i] = true;
            }
        }
    }
    loc.erode(close);
    for z in 0..ln[2] {
        let gz = z as i64 + lo[2];
        if gz < 0 || gz >= n[2] as i64 {
            continue;
        }
        for y in 0..ln[1] {
            let gy = y as i64 + lo[1];
            if gy < 0 || gy >= n[1] as i64 {
                continue;
            }
            for x in 0..ln[0] {
                let gx = x as i64 + lo[0];
                if gx >= 0 && gx < n[0] as i64 && loc.b[loc.idx(x, y, z)] {
                    out.push((gx as usize + n[0] * (gy as usize + n[1] * gz as usize)) as u32);
                }
            }
        }
    }
    out
}

/// Kapalı ağın içi, düşey (z) ışın çift-kesişim kuralıyla (costal.rs `voxelize` uyarlaması); kafatası,
/// omur gibi delikli kemiklerde kesit doldurmanın aksine boşlukları (beyin, kanal) içeri saymaz.
/// Üçgenler ızgara koordinatında; dönen değer içerideki vokselların indeksleri.
pub fn parity_fill_idx(tris: &[[V3; 3]], n: [usize; 3]) -> Vec<u32> {
    let mut hits: std::collections::HashMap<(usize, usize), Vec<f64>> = Default::default();
    let (jx, jy) = (1.3e-4, 2.7e-4);
    for [a, b, c] in tris {
        let lo = |q: usize| a[q].min(b[q]).min(c[q]);
        let hi = |q: usize| a[q].max(b[q]).max(c[q]);
        let i0 = lo(0).ceil().max(0.0) as usize;
        let i1 = (hi(0).floor() as i64).min(n[0] as i64 - 1);
        let j0 = lo(1).ceil().max(0.0) as usize;
        let j1 = (hi(1).floor() as i64).min(n[1] as i64 - 1);
        if i1 < 0 || j1 < 0 {
            continue;
        }
        let det = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
        if det.abs() < 1e-12 {
            continue;
        }
        for i in i0..=i1 as usize {
            for j in j0..=j1 as usize {
                let (x, y) = (i as f64 + jx, j as f64 + jy);
                let u = ((x - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (y - a[1])) / det;
                let v = ((b[0] - a[0]) * (y - a[1]) - (x - a[0]) * (b[1] - a[1])) / det;
                if u < 0.0 || v < 0.0 || u + v > 1.0 {
                    continue;
                }
                hits.entry((i, j))
                    .or_default()
                    .push(a[2] + u * (b[2] - a[2]) + v * (c[2] - a[2]));
            }
        }
    }
    let mut out = Vec::new();
    for ((i, j), mut h) in hits {
        h.sort_by(f64::total_cmp);
        for p in h.as_chunks::<2>().0 {
            let k0 = p[0].ceil().max(0.0) as usize;
            let k1 = (p[1].floor() as i64).min(n[2] as i64 - 1);
            for k in k0 as i64..=k1 {
                out.push((i + n[0] * (j + n[1] * k as usize)) as u32);
            }
        }
    }
    out
}

/// Önbellekteki parçanın hangi maskeye girdiği (bit) ya da hiçbirine.
fn part_flag(key: &str, system: &str) -> Option<Flag> {
    let name = key.to_ascii_lowercase();
    let has = |w: &[&str]| w.iter().any(|s| name.contains(s));
    if key.starts_with("MALE:") {
        return (system == "muscular").then_some(F_ATLAS);
    }
    if key.starts_with("BH:") {
        return (system == "skeletal").then_some(F_BONE);
    }
    if !key.starts_with("HRA:") || key.starts_with("HRA:Yao_") {
        return None;
    }
    match system {
        "cardiovascular" => Some(F_HEART),
        "respiratory" => Some(F_LUNG),
        "urinary" => Some(F_KIDNEY),
        "nervous" | "endocrine" => Some(F_OTHER),
        "other" if name.contains("spleen") => Some(F_SPLEEN),
        "other" => Some(F_OTHER),
        // Meme (yağ + bez) renkle ayrılıyor; maske pektoral kasları yerdi.
        "reproductive" => (!has(&[
            "nipple",
            "areola",
            "lactiferous",
            "mammary",
            "suspensory",
            "fat_",
        ]))
        .then_some(F_OTHER),
        "digestive" => {
            if has(&["omentum", "epiploic"]) {
                None
            } else if has(&[
                "duoden",
                "jejenum",
                "ileum",
                "colon",
                "caecum",
                "rectum",
                "appendix",
                "ileocecal",
                "sphincter",
                "pancrea",
                "ucinate",
            ]) {
                Some(F_BOWEL)
            } else if has(&[
                "tongue", "gingiva", "ginviva", "palate", "mucosa", "teeth", "gland", "frenulum",
                "papillae", "mouth",
            ]) {
                // Ağız (baş; dil zaten kas). Köşe sayısı çok yüksek (diş eti 1,7 M), dönüşüm pahalı.
                None
            } else {
                Some(F_LIVER)
            }
        }
        _ => None,
    }
}

/// Izgara (voksel) -> yerleştirilmiş çerçeve (metre): `step` voksellik kafeste `Frames::ct_to_placed` (ileri
/// yön, Newton yok), arada üç doğrusal. Gövdeden uzak kafes noktaları hesaplanmaz (NaN).
pub struct ForwardMap {
    step: usize,
    n: [usize; 3],
    p: Vec<V3>,
}

impl ForwardMap {
    pub fn build(
        fr: &Frames,
        reg: &(dyn Fn(V3) -> V3 + Sync),
        grid: [usize; 3],
        step: usize,
        need: impl Fn(usize, usize, usize) -> bool + Sync,
    ) -> ForwardMap {
        let n = grid.map(|g| (g - 1) / step + 2);
        let s = PIXEL_MM * BIN as f64;
        let layers = par_map(n[2], |k| {
            let mut out = Vec::with_capacity(n[0] * n[1]);
            for j in 0..n[1] {
                for i in 0..n[0] {
                    let g = [i * step, j * step, k * step];
                    // Kafes hücresi çevresinde gövde var mı (seyrek bakış).
                    let mut any = false;
                    'a: for dz in (0..=2 * step).step_by(2) {
                        for dy in (0..=2 * step).step_by(2) {
                            for dx in (0..=2 * step).step_by(2) {
                                let (x, y, z) = (
                                    (g[0] + dx).wrapping_sub(step),
                                    (g[1] + dy).wrapping_sub(step),
                                    (g[2] + dz).wrapping_sub(step),
                                );
                                if x < grid[0] && y < grid[1] && z < grid[2] && need(x, y, z) {
                                    any = true;
                                    break 'a;
                                }
                            }
                        }
                    }
                    out.push(if any {
                        let lps = reg([g[0] as f64 * s, g[1] as f64 * s, (g[2] + N0) as f64]);
                        fr.ct_to_placed(lps)
                    } else {
                        [f64::NAN; 3]
                    });
                }
            }
            out
        });
        let mut m = ForwardMap {
            step,
            n,
            p: layers.concat(),
        };
        m.drop_folds();
        m
    }

    /// Katlanma denetimi: kafes noktasında ileri farklarla Jacobian (mm / voksel). Determinantın işareti
    /// çoğunluğa ters ya da büyüklüğü 0,3-3 dışında, ya da bir eksen 0,5-2 kat dışında gerilmişse nokta atılır
    /// (NaN). Pelviste ve el içinde kemik ağırlıkları değişirken dönüşüm katlanıyor (frames.rs).
    fn drop_folds(&mut self) -> usize {
        let n = self.n;
        let id = |i: usize, j: usize, k: usize| i + n[0] * (j + n[1] * k);
        let s = self.step as f64;
        let mut dets = vec![f64::NAN; self.p.len()];
        for k in 0..n[2] - 1 {
            for j in 0..n[1] - 1 {
                for i in 0..n[0] - 1 {
                    let p = self.p[id(i, j, k)];
                    let cols = [id(i + 1, j, k), id(i, j + 1, k), id(i, j, k + 1)]
                        .map(|q| [0, 1, 2].map(|a| (self.p[q][a] - p[a]) * 1000.0 / s));
                    if p[0].is_nan() || cols.iter().any(|c| c[0].is_nan()) {
                        continue;
                    }
                    let len = cols.map(|c| (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt());
                    let [a, b, c] = cols;
                    let det = a[0] * (b[1] * c[2] - b[2] * c[1])
                        - a[1] * (b[0] * c[2] - b[2] * c[0])
                        + a[2] * (b[0] * c[1] - b[1] * c[0]);
                    dets[id(i, j, k)] = if len.iter().all(|l| (0.5..2.0).contains(l)) {
                        det
                    } else {
                        0.0
                    };
                }
            }
        }
        let pos = dets.iter().filter(|d| **d > 0.0).count();
        let neg = dets.iter().filter(|d| **d < 0.0).count();
        let sign = if pos >= neg { 1.0 } else { -1.0 };
        let mut dropped = 0;
        for (p, d) in self.p.iter_mut().zip(&dets) {
            let d = d * sign;
            if !d.is_nan() && !(0.3..3.0).contains(&d) {
                *p = [f64::NAN; 3];
                dropped += 1;
            }
        }
        dropped
    }

    /// Üç doğrusal ara değer; köşelerden biri NaN ise None.
    pub fn at(&self, x: usize, y: usize, z: usize) -> Option<V3> {
        let g = [x, y, z];
        let c = g.map(|v| v / self.step);
        let f = [0, 1, 2].map(|a| (g[a] % self.step) as f64 / self.step as f64);
        let mut out = [0.0; 3];
        for corner in 0..8 {
            let d = [corner & 1, (corner >> 1) & 1, (corner >> 2) & 1];
            let w: f64 = (0..3)
                .map(|a| if d[a] == 1 { f[a] } else { 1.0 - f[a] })
                .product();
            if w == 0.0 {
                continue;
            }
            let i = [0, 1, 2].map(|a| (c[a] + d[a]).min(self.n[a] - 1));
            let p = self.p[i[0] + self.n[0] * (i[1] + self.n[1] * i[2])];
            if p[0].is_nan() {
                return None;
            }
            for a in 0..3 {
                out[a] += w * p[a];
            }
        }
        Some(out)
    }
}

/// Kas atlası ve HRA organ maskeleri (bit başına), ızgarada. Ağlar yerleştirilmiş çerçevede 1 mm'lik ızgarada
/// vokselleştirilir (`splat_fill`), ızgara vokseli `ForwardMap` ile oraya taşınıp okunur. Köşe başına ters
/// dönüşüm (Newton) bu iş için çok yavaştı. İkinci değer: parça başına özet.
pub fn mesh_flags(
    parts_bin: &Path,
    fmap: &ForwardMap,
    grid: [usize; 3],
) -> Result<(Vec<Flag>, Vec<String>)> {
    let parts = crate::cache::read_parts(parts_bin)?;
    let sel: Vec<_> = parts
        .iter()
        .filter_map(|p| part_flag(&p.key, &p.system).map(|f| (p, f)))
        .collect();
    // Yerleştirilmiş ızgara: kafesin kapsadığı bölge (mm), 1 mm.
    let mut lo = [f64::MAX; 3];
    let mut hi = [f64::MIN; 3];
    for p in fmap.p.iter().filter(|p| !p[0].is_nan()) {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a] * 1000.0 - 5.0);
            hi[a] = hi[a].max(p[a] * 1000.0 + 5.0);
        }
    }
    let lo = lo.map(f64::floor);
    let pn = [0, 1, 2].map(|a| (hi[a] - lo[a]).ceil() as usize + 1);
    let pflags = Mutex::new(vec![0 as Flag; pn[0] * pn[1] * pn[2]]);
    let res = par_map(sel.len(), |i| {
        let (p, f) = sel[i];
        let v: Vec<V3> = p
            .positions
            .iter()
            .map(|q| [0, 1, 2].map(|a| q[a] as f64 * 1000.0 - lo[a]))
            .collect();
        let tris: Vec<[V3; 3]> = p
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| [v[t[0] as usize], v[t[1] as usize], v[t[2] as usize]])
            .collect();
        let m = match f {
            F_BONE => parity_fill_idx(&tris, pn),
            // Kas ağları kapalı ama ince kabuklu olabilir (diyafram kubbesi): kesit doldurma halkanın içini de
            // doldururdu. Çift-kesişim, delikli ağdaki sütun taşmalarına karşı kesit doldurmayla kesiştirilir.
            F_ATLAS => {
                let s: std::collections::HashSet<u32> =
                    splat_fill_idx(&tris, pn, 1).into_iter().collect();
                parity_fill_idx(&tris, pn)
                    .into_iter()
                    .filter(|i| s.contains(i))
                    .collect()
            }
            _ => splat_fill_idx(&tris, pn, 2),
        };
        let mut fl = pflags.lock().unwrap();
        for i in &m {
            fl[*i as usize] |= f;
        }
        (tris.len(), m.len())
    });
    let pflags = pflags.into_inner().unwrap();
    let mut flags = vec![0 as Flag; grid[0] * grid[1] * grid[2]];
    par_slices(&mut flags, grid[0] * grid[1], |z, o| {
        for y in 0..grid[1] {
            for x in 0..grid[0] {
                let Some(q) = fmap.at(x, y, z) else { continue };
                let u = [0, 1, 2].map(|a| (q[a] * 1000.0 - lo[a]).round());
                if (0..3).all(|a| u[a] >= 0.0 && (u[a] as usize) < pn[a]) {
                    let i = u[0] as usize + pn[0] * (u[1] as usize + pn[1] * u[2] as usize);
                    o[y * grid[0] + x] = pflags[i];
                }
            }
        }
    });
    let log = res
        .iter()
        .zip(&sel)
        .map(|((t, c), (p, f))| format!("{} bit {f} üçgen {t} voksel(yerl.) {c}", p.key))
        .collect();
    Ok((flags, log))
}

pub const BODY_MAIN: u8 = 1;
pub const BODY_LIMB: u8 = 2;

/// Gövde maskesi (kesit başına): kenardan dolgunun ulaşamadığı ve BT'de gövdeyle (ham > 600) örtüşen
/// 2B bileşenler. Etiket kartı, gri ölçek kartı gibi gövde dışı adaları atar. Değer: 0 dışarı, `BODY_MAIN`
/// kesitin en büyük bileşeni (gövde), `BODY_LIMB` diğerleri (gövdeden ayrı kollar; BT orada kayık).
pub fn body_mask(v: &Volume, ct: &[u16]) -> Vec<u8> {
    let (w, h) = (v.w, v.h);
    let mut out = vec![0u8; w * h * v.nz];
    par_slices(&mut out, w * h, |z, o| {
        let tissue = |x: usize, y: usize| v.tissue(x, y, z);
        let outside = flood_outside(w, h, tissue);
        // 4-komşulu bileşenler.
        let mut lab = vec![u32::MAX; w * h];
        let mut keep = Vec::new();
        let mut st = Vec::new();
        for s in 0..w * h {
            if outside[s] || lab[s] != u32::MAX {
                continue;
            }
            let id = keep.len() as u32;
            let (mut area, mut body, mut fov) = (0usize, 0usize, 0usize);
            st.push(s);
            lab[s] = id;
            while let Some(i) = st.pop() {
                area += 1;
                let c = ct[z * w * h + i];
                if c > 0 {
                    fov += 1;
                }
                if c > 600 {
                    body += 1;
                }
                let (x, y) = (i % w, i / w);
                let mut push = |j: usize| {
                    if !outside[j] && lab[j] == u32::MAX {
                        lab[j] = id;
                        st.push(j);
                    }
                };
                if x > 0 {
                    push(i - 1);
                }
                if x + 1 < w {
                    push(i + 1);
                }
                if y > 0 {
                    push(i - w);
                }
                if y + 1 < h {
                    push(i + w);
                }
            }
            // BT görüş alanı dışında kalan (kol) bileşenler: BT bilgisi yoksa alana bak.
            let ok = area >= 30
                && if fov * 2 >= area {
                    body * 5 >= area
                } else {
                    area >= 300 && body * 5 >= fov
                };
            keep.push((ok, area));
        }
        let main = (0..keep.len())
            .filter(|i| keep[*i].0)
            .max_by_key(|i| keep[*i].1);
        for i in 0..w * h {
            let l = lab[i] as usize;
            o[i] = if lab[i] == u32::MAX || !keep[l].0 {
                0
            } else if Some(l) == main {
                BODY_MAIN
            } else {
                BODY_LIMB
            };
        }
    });
    out
}

/// Kesitte (2r+1)^2 kutu en küçük ve en büyük değeri (BT tohumları için; 0 = bilinmiyor da en küçük sayılır).
fn minmax_xy(a: &[u16], w: usize, h: usize, r: usize) -> (Vec<u16>, Vec<u16>) {
    let mut lo = a.to_vec();
    let mut hi = a.to_vec();
    for pass in 0..2 {
        let (sl, sh) = (lo.clone(), hi.clone());
        for y in 0..h {
            for x in 0..w {
                let (mut mn, mut mx) = (u16::MAX, 0u16);
                for d in 0..=2 * r {
                    let (xx, yy) = if pass == 0 {
                        ((x + d).wrapping_sub(r), y)
                    } else {
                        (x, (y + d).wrapping_sub(r))
                    };
                    if xx < w && yy < h {
                        mn = mn.min(sl[yy * w + xx]);
                        mx = mx.max(sh[yy * w + xx]);
                    }
                }
                lo[y * w + x] = mn;
                hi[y * w + x] = mx;
            }
        }
    }
    (lo, hi)
}

/// Renk düzeltme kazancı (kesit başına, kanal başına): BT-yağ piksellerinin ortanca rengi -> hacim ortancası.
pub fn fat_gains(v: &Volume, body: &[u8], ct: &[u16]) -> Vec<[f32; 3]> {
    let (w, h) = (v.w, v.h);
    let med: Vec<Option<[f32; 3]>> = par_map(v.nz, |z| {
        let s = &ct[z * w * h..(z + 1) * w * h];
        let (lo, hi) = minmax_xy(s, w, h, 2);
        let mut ch: [Vec<u8>; 3] = Default::default();
        for i in 0..w * h {
            if body[z * w * h + i] == BODY_MAIN && lo[i] > 700 && hi[i] <= 960 {
                let c = v.at(i % w, i / w, z);
                for k in 0..3 {
                    ch[k].push(c[k]);
                }
            }
        }
        (ch[0].len() >= 200).then(|| {
            ch.map(|mut c| {
                let m = c.len() / 2;
                *c.select_nth_unstable(m).1 as f32
            })
        })
    });
    // z'de ±10 kesit kayan ortanca; boş kesitler en yakından.
    let sm: Vec<Option<[f32; 3]>> = (0..v.nz)
        .map(|z| {
            let lo = z.saturating_sub(10);
            let hi = (z + 10).min(v.nz - 1);
            let mut c: Vec<[f32; 3]> = (lo..=hi).filter_map(|k| med[k]).collect();
            if c.is_empty() {
                return None;
            }
            Some([0, 1, 2].map(|k| {
                c.sort_by(|a, b| a[k].total_cmp(&b[k]));
                c[c.len() / 2][k]
            }))
        })
        .collect();
    let mut all: Vec<[f32; 3]> = sm.iter().flatten().copied().collect();
    let refc = [0, 1, 2].map(|k| {
        all.sort_by(|a, b| a[k].total_cmp(&b[k]));
        all.get(all.len() / 2).map_or(1.0, |c| c[k])
    });
    (0..v.nz)
        .map(|z| {
            let near = (0..v.nz)
                .filter(|k| sm[*k].is_some())
                .min_by_key(|k| k.abs_diff(z));
            match near.and_then(|k| sm[k]) {
                Some(c) => [0, 1, 2].map(|k| (refc[k] / c[k].max(1.0)).clamp(0.5, 2.0)),
                None => [1.0; 3],
            }
        })
        .collect()
}

/// Organ boşluğu dışında organ sınıfının log önseli.
const ORGAN_OUTSIDE_PRIOR: f32 = -3.0;
/// Organ boşluğu içinde (HRA maskesi dışında kalan mide, bağırsak kıvrımları için) organ önseli.
const ORGAN_CAVITY_PRIOR: f32 = 1.5;
/// Organ boşluğu içinde, kas atlası içinde (diyafram, psoas) organ önseli.
const ORGAN_ATLAS_PRIOR: f32 = -1.0;

// Özellik kutuları.
const CB: usize = 24;
const TB: usize = 12;
const KB: usize = 24;
const NCLS: usize = 4;
const CLS: [u8; NCLS] = [FAT, MUSCLE, BONE, ORGAN];

/// Düzeltilmiş renk -> ortak renk kutusu (parlaklık, r ve g renkliliği).
pub fn color_bin(c: [f32; 3]) -> usize {
    let s = c[0] + c[1] + c[2] + 1e-3;
    let l = (s / 3.0 / 256.0).clamp(0.0, 0.9999);
    let cr = ((c[0] / s - 0.25) / 0.6).clamp(0.0, 0.9999);
    let cg = ((c[1] / s - 0.05) / 0.4).clamp(0.0, 0.9999);
    let q = |v: f32| (v * CB as f32) as usize;
    (q(l) * CB + q(cr)) * CB + q(cg)
}

/// Doku: 5x5 parlaklık değişim katsayısı (std / ortalama) kutusu.
fn tex_bin(cv: f32) -> usize {
    ((cv / 0.3 * TB as f32) as usize).min(TB - 1)
}

/// BT kutusu; 0 (bilinmiyor) ayrı tutulmaz: en alt kutu.
fn ct_bin(v: u16) -> usize {
    ((v.saturating_sub(800) as usize * KB) / 600).min(KB - 1)
}

/// Sınıf başına özellik histogramları (Laplace düzeltmeli log olasılık).
pub struct Model {
    color: Vec<[f32; NCLS]>,
    tex: Vec<[f32; NCLS]>,
    ct: Vec<[f32; NCLS]>,
    /// BT'nin ağırlığı (hizalama hatası kenarda BT'yi yanıltır).
    pub ct_weight: f32,
    /// Kas renk log yoğunluğunun alt eşiği (tipiklik).
    pub muscle_min: f32,
    pub counts: [u64; NCLS],
}

impl Model {
    fn fit(samples: &[[u64; NCLS]], tex: &[[u64; NCLS]], ct: &[[u64; NCLS]]) -> Model {
        let mut counts = [0u64; NCLS];
        for s in tex {
            for c in 0..NCLS {
                counts[c] += s[c];
            }
        }
        // Taban: sınıfın kendi örnek sayısına göreli (eps / kutu sayısı); görülmemiş kutuda hiçbir sınıf kayırılmaz.
        let lp = |h: &[[f64; NCLS]], eps: f64| -> Vec<[f32; NCLS]> {
            let k = h.len() as f64;
            h.iter()
                .map(|s| {
                    std::array::from_fn(|c| {
                        let n = counts[c].max(1) as f64;
                        ((s[c] / n + eps / k) / (1.0 + eps)).ln() as f32
                    })
                })
                .collect()
        };
        let f = |h: &[[u64; NCLS]]| -> Vec<[f64; NCLS]> {
            h.iter().map(|s| s.map(|v| v as f64)).collect()
        };
        // Renk histogramı renk uzayında 3x3x3 kutu ortalamasıyla yumuşatılır (seyrek sınıflar için).
        let mut col = vec![[0f64; NCLS]; samples.len()];
        if samples.len() == CB * CB * CB {
            for a in 0..CB {
                for b in 0..CB {
                    for c in 0..CB {
                        let mut acc = [0f64; NCLS];
                        let mut k = 0.0;
                        for da in a.saturating_sub(1)..(a + 2).min(CB) {
                            for db in b.saturating_sub(1)..(b + 2).min(CB) {
                                for dc in c.saturating_sub(1)..(c + 2).min(CB) {
                                    let s = samples[(da * CB + db) * CB + dc];
                                    for (x, v) in acc.iter_mut().zip(s) {
                                        *x += v as f64;
                                    }
                                    k += 1.0;
                                }
                            }
                        }
                        col[(a * CB + b) * CB + c] = acc.map(|v| v / k);
                    }
                }
            }
        } else {
            col = f(samples);
        }
        let color = lp(&col, 0.02);
        // Kas tipikliği: kas tohumlarının en seyrek %3'ünün düştüğü renk kutularının yoğunluk eşiği.
        let mut d: Vec<(f32, u64)> = color
            .iter()
            .zip(samples)
            .map(|(l, s)| (l[1], s[1]))
            .collect();
        d.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut acc = 0u64;
        let mut muscle_min = f32::MIN;
        for (l, s) in d {
            acc += s;
            if acc as f64 > 0.03 * counts[1] as f64 {
                muscle_min = l;
                break;
            }
        }
        Model {
            color,
            tex: lp(&f(tex), 0.02),
            ct: lp(&f(ct), 0.02),
            ct_weight: 0.5,
            counts,
            muscle_min,
        }
    }

    /// Renk, kas tohumlarında yeterince sık görülen bir kutuda mı?
    fn muscle_typical(&self, cb: usize) -> bool {
        self.color[cb][1] >= self.muscle_min
    }

    /// Sonsal olasılıklar; `prior` sınıf başına log önsel eki (0 = eşit).
    fn posterior(
        &self,
        cb: usize,
        tb: usize,
        kb: Option<usize>,
        prior: [f32; NCLS],
    ) -> [f32; NCLS] {
        let mut l: [f32; NCLS] =
            std::array::from_fn(|c| self.color[cb][c] + 0.5 * self.tex[tb][c] + prior[c]);
        if let Some(k) = kb {
            for (c, v) in l.iter_mut().enumerate() {
                *v += self.ct_weight * self.ct[k][c];
            }
        }
        let m = l.iter().copied().fold(f32::MIN, f32::max);
        let e = l.map(|v| (v - m).exp());
        let s: f32 = e.iter().sum();
        e.map(|v| v / s)
    }
}

/// Bir kesitin düzeltilmiş rengi ve doku değeri.
fn slice_features(v: &Volume, z: usize, gain: [f32; 3]) -> (Vec<[f32; 3]>, Vec<f32>) {
    let (w, h) = (v.w, v.h);
    let col: Vec<[f32; 3]> = (0..w * h)
        .map(|i| {
            let c = v.at(i % w, i / w, z);
            [0, 1, 2].map(|k| (c[k] as f32 * gain[k]).min(255.0))
        })
        .collect();
    let lum: Vec<f32> = col.iter().map(|c| (c[0] + c[1] + c[2]) / 3.0).collect();
    // Tümleşik görüntülerle 5x5 ortalama ve kare ortalama.
    let (w1, h1) = (w + 1, h + 1);
    let mut s1 = vec![0f64; w1 * h1];
    let mut s2 = vec![0f64; w1 * h1];
    for y in 0..h {
        for x in 0..w {
            let l = lum[y * w + x] as f64;
            let i = (y + 1) * w1 + x + 1;
            s1[i] = l + s1[i - 1] + s1[i - w1] - s1[i - w1 - 1];
            s2[i] = l * l + s2[i - 1] + s2[i - w1] - s2[i - w1 - 1];
        }
    }
    let mut tex = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let (x0, x1) = (x.saturating_sub(2), (x + 3).min(w));
            let (y0, y1) = (y.saturating_sub(2), (y + 3).min(h));
            let a =
                |s: &[f64]| s[y1 * w1 + x1] - s[y0 * w1 + x1] - s[y1 * w1 + x0] + s[y0 * w1 + x0];
            let n = ((x1 - x0) * (y1 - y0)) as f64;
            let m = a(&s1) / n;
            let var = (a(&s2) / n - m * m).max(0.0);
            tex[y * w + x] = (var.sqrt() / m.max(1.0)) as f32;
        }
    }
    (col, tex)
}

/// Sınıflandırma sonucu.
pub struct Tissue {
    pub w: usize,
    pub h: usize,
    pub nz: usize,
    pub class: Vec<u8>,
    /// Kas sonsal olasılığı 0-255.
    pub prob: Vec<u8>,
    pub model: Model,
    /// Kesit başına renk kazancı.
    pub gains: Vec<[f32; 3]>,
}

/// Tüm hat: gövde, kazanç, tohumlar, model, sınıflar.
pub fn classify(v: &Volume, ct: &[u16], flags: &[Flag]) -> Tissue {
    let (w, h, nz) = (v.w, v.h, v.nz);
    let n = [w, h, nz];
    let body = body_mask(v, ct);
    let gains = fat_gains(v, &body, ct);
    // Maskeler: organ (genişletilmiş / çekirdek), atlas çekirdeği.
    let mk = |bits: Flag| Bits {
        n,
        b: flags.iter().map(|f| f & bits != 0).collect(),
    };
    let mut organ_dil = mk(F_ORGANS);
    organ_dil.dilate(2);
    let mut organ_core = mk(F_SEED_ORGANS);
    organ_core.erode(2);
    let atlas = mk(F_ATLAS);
    // BoneHub kemik içi (ilik dahil), 2 voksel aşındırılmış: hizalama hatasına pay.
    let mut bone_core = mk(F_BONE);
    bone_core.erode(2);
    // Organ boşluğu: büyük göğüs/karın organlarının (karaciğer, dalak, böbrek, akciğer, bağırsak) kesit başına
    // dışbükey zarfı. Dışında organ önseli düşük (koyu kol/sırt kasları organ renk modeline kaçmasın); içinde,
    // atlas dışında yüksek (HRA'da olmayan mide, yerinde olmayan bağırsak kıvrımları).
    let mut cavity = mk(F_CAVITY_ORGANS);
    cavity.hull_fill_xy();
    let missing: Vec<bool> = (0..nz).map(|z| v.missing.contains(&(v.n0 + z))).collect();

    // 1. geçiş: tohum histogramları.
    let hist = par_map(nz, |z| {
        let mut hc = vec![[0u64; NCLS]; CB * CB * CB];
        let mut ht = vec![[0u64; NCLS]; TB];
        let mut hk = vec![[0u64; NCLS]; KB];
        if missing[z] {
            return (hc, ht, hk);
        }
        let o = z * w * h;
        let s = &ct[o..o + w * h];
        let (lo, hi) = minmax_xy(s, w, h, 1);
        let (col, tex) = slice_features(v, z, gains[z]);
        for i in 0..w * h {
            let g = o + i;
            // Gövdeden ayrı kollarda BT kayık: tohum yok.
            if body[g] != BODY_MAIN || !v.tissue(i % w, i / w, z) {
                continue;
            }
            let (l, u) = (lo[i], hi[i]);
            let cls = if l > 700 && u <= 960 {
                Some(0)
            } else if l >= 1300 || (bone_core.b[g] && l >= 1100) {
                Some(2)
            } else if atlas.b[g] && !cavity.b[g] && l >= 1010 && u <= 1110 {
                Some(1)
            } else if organ_core.b[g] && u < 1250 && (u < 800 || l >= 990) {
                Some(3)
            } else {
                None
            };
            if let Some(c) = cls {
                hc[color_bin(col[i])][c] += 1;
                ht[tex_bin(tex[i])][c] += 1;
                hk[ct_bin(s[i])][c] += 1;
            }
        }
        (hc, ht, hk)
    });
    let mut hc = vec![[0u64; NCLS]; CB * CB * CB];
    let mut ht = vec![[0u64; NCLS]; TB];
    let mut hk = vec![[0u64; NCLS]; KB];
    for (a, b, c) in &hist {
        for (d, s) in [(&mut hc, a), (&mut ht, b), (&mut hk, c)] {
            for (x, y) in d.iter_mut().zip(s.iter()) {
                for k in 0..NCLS {
                    x[k] += y[k];
                }
            }
        }
    }
    drop(hist);
    let model = Model::fit(&hc, &ht, &hk);

    // 2. geçiş: sınıflar.
    let mut class = vec![OUT; w * h * nz];
    let mut prob = vec![0u8; w * h * nz];
    {
        let mut both: Vec<(&mut [u8], &mut [u8])> = class
            .chunks_mut(w * h)
            .zip(prob.chunks_mut(w * h))
            .collect();
        par_slices(&mut both, 1, |z, cp| {
            if missing[z] {
                return;
            }
            let (cl, pr) = (&mut *cp[0].0, &mut *cp[0].1);
            let o = z * w * h;
            let (col, tex) = slice_features(v, z, gains[z]);
            let mut post = vec![[0f32; NCLS]; w * h];
            for i in 0..w * h {
                let b = body[o + i];
                if b != 0 && v.tissue(i % w, i / w, z) {
                    let c = ct[o + i];
                    let mut prior = [0.0; NCLS];
                    prior[3] = if !cavity.b[o + i] {
                        ORGAN_OUTSIDE_PRIOR
                    } else if atlas.b[o + i] {
                        ORGAN_ATLAS_PRIOR
                    } else {
                        ORGAN_CAVITY_PRIOR
                    };
                    post[i] = model.posterior(
                        color_bin(col[i]),
                        tex_bin(tex[i]),
                        (c > 0 && b == BODY_MAIN).then(|| ct_bin(c)),
                        prior,
                    );
                }
            }
            for y in 0..h {
                for x in 0..w {
                    let i = y * w + x;
                    if body[o + i] == 0 {
                        continue;
                    }
                    if !v.tissue(x, y, z) {
                        // Gövde içi hava / siyah (akciğer, bağırsak gazı).
                        cl[i] = ORGAN;
                        continue;
                    }
                    let mut p = [0f32; NCLS];
                    let mut k = 0f32;
                    for yy in y.saturating_sub(1)..(y + 2).min(h) {
                        for xx in x.saturating_sub(1)..(x + 2).min(w) {
                            let q = post[yy * w + xx];
                            if q.iter().sum::<f32>() > 0.0 {
                                for c in 0..NCLS {
                                    p[c] += q[c];
                                }
                                k += 1.0;
                            }
                        }
                    }
                    let p = p.map(|v| v / k.max(1.0));
                    let (best, pm) =
                        p.iter()
                            .enumerate()
                            .fold((0, 0f32), |a, (c, v)| if *v > a.1 { (c, *v) } else { a });
                    let mut c = CLS[best];
                    if pm < 0.5 {
                        c = UNSURE;
                    }
                    // Kas renginde değilse (ör. mide içeriği) kas sayılmaz.
                    if c == MUSCLE && !model.muscle_typical(color_bin(col[i])) {
                        c = if cavity.b[o + i] { ORGAN } else { UNSURE };
                    }
                    if body[o + i] == BODY_MAIN && bone_core.b[o + i] && c != FAT {
                        c = BONE;
                    } else if (c == MUSCLE || c == UNSURE) && organ_dil.b[o + i] {
                        c = ORGAN;
                    }
                    cl[i] = c;
                    pr[i] =
                        if organ_dil.b[o + i] || (body[o + i] == BODY_MAIN && bone_core.b[o + i]) {
                            0
                        } else {
                            (p[1] * 255.0).round() as u8
                        };
                }
            }
        });
    }
    // Eksik kesitler: en yakın dolu kesitten kopya.
    for z in 0..nz {
        if !missing[z] {
            continue;
        }
        if let Some(k) = (0..nz)
            .filter(|k| !missing[*k])
            .min_by_key(|k| k.abs_diff(z))
        {
            class.copy_within(k * w * h..(k + 1) * w * h, z * w * h);
            prob.copy_within(k * w * h..(k + 1) * w * h, z * w * h);
        }
    }
    Tissue {
        w,
        h,
        nz,
        class,
        prob,
        model,
        gains,
    }
}

/// `tissue.bin` (b"RAMV") ya da `tissue-prob.bin` (b"RAMP"): önce geçici adla yazılır, sonra yeniden adlandırılır.
pub fn write_volume(path: &Path, magic: &[u8; 4], t: &Tissue, data: &[u8]) -> Result<()> {
    let tmp = path.with_extension("tmp");
    {
        let mut f = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        f.write_all(magic)?;
        for x in [1, t.w, t.h, t.nz, BIN, N0] {
            f.write_all(&(x as u32).to_le_bytes())?;
        }
        f.write_all(data)?;
        f.flush()?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// `write_volume` biçimini okur: (w, h, nz, bin, n0, veri).
pub fn read_volume(path: &Path, magic: &[u8; 4]) -> Result<([usize; 5], Vec<u8>)> {
    let mut b = Vec::new();
    std::fs::File::open(path)?.read_to_end(&mut b)?;
    ensure!(b.len() >= 28 && &b[..4] == magic, "biçim değil");
    let u = |i: usize| u32::from_le_bytes(b[4 + 4 * i..8 + 4 * i].try_into().unwrap()) as usize;
    ensure!(u(0) == 1, "sürüm");
    let hd = [u(1), u(2), u(3), u(4), u(5)];
    ensure!(b.len() == 28 + hd[0] * hd[1] * hd[2], "boy");
    Ok((hd, b[28..].to_vec()))
}

pub fn class_color(c: u8) -> [u8; 3] {
    match c {
        FAT => [235, 210, 90],
        MUSCLE => [200, 30, 30],
        BONE => [245, 245, 245],
        ORGAN => [60, 110, 230],
        UNSURE => [120, 120, 120],
        _ => [0, 0, 0],
    }
}

fn write_png(path: &Path, w: usize, h: usize, px: &[u8]) -> Result<()> {
    let f = std::fs::File::create(path)?;
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), w as u32, h as u32);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.write_header()?.write_image_data(px)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const RAW: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/raw");
    const DEBUG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/debug");
    const DERIVED: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../data/raw/nlm-vhf/derived"
    );

    #[test]
    fn dilate_erode_box() {
        let mut b = Bits::new([9, 9, 9]);
        let i = b.idx(4, 4, 4);
        b.b[i] = true;
        b.dilate(2);
        assert_eq!(b.b.iter().filter(|v| **v).count(), 125);
        assert!(b.b[b.idx(2, 6, 2)] && !b.b[b.idx(1, 4, 4)]);
        b.erode(1);
        assert_eq!(b.b.iter().filter(|v| **v).count(), 27);
        let mut c = Bits::new([5, 5, 5]);
        let j = c.idx(2, 2, 2);
        c.b[j] = true;
        c.dilate_xy(1);
        assert_eq!(c.b.iter().filter(|v| **v).count(), 9);
    }

    /// Küpün yüzeyi, x = 0 yüzünde 1 voksellik yarık (kapalı değil), dolduruluyor.
    #[test]
    fn splat_fill_open_cube() {
        let p = |x: f64, y: f64, z: f64| [2.0 + x * 8.0, 2.0 + y * 8.0, 2.0 + z * 8.0];
        let v = [
            p(0., 0., 0.),
            p(1., 0., 0.),
            p(1., 1., 0.),
            p(0., 1., 0.),
            p(0., 0., 1.),
            p(1., 0., 1.),
            p(1., 1., 1.),
            p(0., 1., 1.),
        ];
        let idx = [
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7,
            6,
        ];
        let mut tris: Vec<[V3; 3]> = idx
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| [v[t[0]], v[t[1]], v[t[2]]])
            .collect();
        // x = 2 yüzü y 2..9 arası: y 9..10 boyunca yarık.
        let (a, b, c, d) = (
            [2.0, 2.0, 2.0],
            [2.0, 9.0, 2.0],
            [2.0, 9.0, 10.0],
            [2.0, 2.0, 10.0],
        );
        tris.push([a, b, c]);
        tris.push([a, c, d]);
        let m = splat_fill(&tris, [14, 14, 14], 1);
        let n = m.b.iter().filter(|v| **v).count();
        assert!((8 * 8 * 8..=10 * 10 * 10).contains(&n), "{n}");
        assert!(m.b[m.idx(6, 6, 6)] && !m.b[m.idx(12, 6, 6)] && !m.b[m.idx(0, 0, 0)]);
    }

    /// İki ayrı organ lekesi: zarf aralarını (mide yeri) doldurur, dışarıyı değil.
    #[test]
    fn hull_fills_between_blobs() {
        let mut b = Bits::new([20, 20, 1]);
        for (x, y) in [(2, 2), (3, 2), (2, 3), (15, 2), (15, 15), (2, 15)] {
            let i = b.idx(x, y, 0);
            b.b[i] = true;
        }
        b.hull_fill_xy();
        assert!(b.b[b.idx(8, 8, 0)] && b.b[b.idx(15, 8, 0)] && b.b[b.idx(2, 9, 0)]);
        assert!(!b.b[b.idx(17, 17, 0)] && !b.b[b.idx(1, 1, 0)] && !b.b[b.idx(16, 16, 0)]);
    }

    /// İç içe iki kapalı küp (kabuk): çift-kesişim içini boş bırakır, kesit doldurma doldururdu.
    #[test]
    fn parity_fill_shell() {
        let cube = |o: f64, s: f64| {
            let p = |x: f64, y: f64, z: f64| [o + x * s, o + y * s, o + z * s];
            let v = [
                p(0., 0., 0.),
                p(1., 0., 0.),
                p(1., 1., 0.),
                p(0., 1., 0.),
                p(0., 0., 1.),
                p(1., 0., 1.),
                p(1., 1., 1.),
                p(0., 1., 1.),
            ];
            let idx = [
                0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2,
                7, 6, 3, 0, 4, 3, 4, 7,
            ];
            idx.as_chunks::<3>()
                .0
                .iter()
                .map(|t| [v[t[0]], v[t[1]], v[t[2]]])
                .collect::<Vec<[V3; 3]>>()
        };
        let mut tris = cube(1.5, 12.0);
        tris.extend(cube(5.5, 4.0));
        let n = [16, 16, 16];
        let m = parity_fill_idx(&tris, n);
        let has = |x: usize, y: usize, z: usize| m.contains(&((x + 16 * (y + 16 * z)) as u32));
        assert!(has(3, 3, 3) && has(7, 3, 7) && !has(7, 7, 7) && !has(15, 3, 3));
        assert_eq!(m.len(), 12 * 12 * 12 - 4 * 4 * 4);
    }

    /// Kafes: 1 mm / voksel doğrusal dönüşümde ara değer doğru; bir noktayı ters yöne atınca katlanma atılır.
    #[test]
    fn forward_map_interp_and_folds() {
        let n = [6, 6, 6];
        let id = |i: usize, j: usize, k: usize| i + 6 * (j + 6 * k);
        let mut p = vec![[0.0; 3]; 216];
        for k in 0..6 {
            for j in 0..6 {
                for i in 0..6 {
                    // Izgara (i*2, j*2, k*2) voksel -> metre; y ekseni ters (çerçeve dönüşümü gibi).
                    p[id(i, j, k)] = [i as f64 * 0.002, -(j as f64) * 0.002, k as f64 * 0.002];
                }
            }
        }
        let mut m = ForwardMap { step: 2, n, p };
        let q = m.at(3, 5, 1).unwrap();
        assert!(
            (q[0] - 0.003).abs() < 1e-9
                && (q[1] + 0.005).abs() < 1e-9
                && (q[2] - 0.001).abs() < 1e-9
        );
        assert_eq!(m.drop_folds(), 0);
        // Katlanma: (2,2,2) noktası x'te komşusunun ötesine.
        m.p[id(2, 2, 2)][0] = 0.009;
        assert!(m.drop_folds() >= 1);
        assert!(m.at(4, 4, 4).is_none());
    }

    #[test]
    fn bins_separate_typical_colors() {
        // Kas (koyu kırmızı), yağ (soluk sarı), karaciğer (kahve) farklı renk kutularında.
        let a = color_bin([150.0, 40.0, 35.0]);
        let b = color_bin([230.0, 205.0, 150.0]);
        let c = color_bin([120.0, 60.0, 40.0]);
        assert!(a != b && b != c && a != c);
        assert_eq!(ct_bin(0), 0);
        assert_eq!(ct_bin(5000), KB - 1);
        assert_eq!(tex_bin(10.0), TB - 1);
    }

    /// Sentetik model: tohumlardan öğrenilen histogramla renk ve BT ayrımı.
    #[test]
    fn model_learns_synthetic_classes() {
        let mut hc = vec![[0u64; NCLS]; CB * CB * CB];
        let mut ht = vec![[0u64; NCLS]; TB];
        let mut hk = vec![[0u64; NCLS]; KB];
        let cols = [
            [230.0, 205.0, 150.0],
            [150.0, 40.0, 35.0],
            [240.0, 160.0, 120.0],
            [110.0, 70.0, 50.0],
        ];
        let cts = [900u16, 1060, 1400, 1080];
        for c in 0..NCLS {
            hc[color_bin(cols[c])][c] += 1000;
            ht[tex_bin(0.1)][c] += 1000;
            hk[ct_bin(cts[c])][c] += 1000;
        }
        let m = Model::fit(&hc, &ht, &hk);
        for c in 0..NCLS {
            let p = m.posterior(
                color_bin(cols[c]),
                tex_bin(0.1),
                Some(ct_bin(cts[c])),
                [0.0; NCLS],
            );
            assert!(p[c] > 0.9, "{c} {p:?}");
        }
        // Rengi kas, BT'si yağ: renk baskın (BT ağırlığı 0,5).
        let p = m.posterior(
            color_bin(cols[1]),
            tex_bin(0.1),
            Some(ct_bin(900)),
            [0.0; NCLS],
        );
        assert!(p[1] > 0.5, "{p:?}");
    }

    #[test]
    fn volume_roundtrip() {
        let dir = std::env::temp_dir().join(format!("ramv-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let t = Tissue {
            w: 2,
            h: 2,
            nz: 2,
            class: (0..8).collect(),
            prob: vec![0; 8],
            model: Model::fit(&[[1; NCLS]], &[[1; NCLS]], &[[1; NCLS]]),
            gains: vec![],
        };
        let p = dir.join("t.bin");
        write_volume(&p, b"RAMV", &t, &t.class).unwrap();
        let (hd, d) = read_volume(&p, b"RAMV").unwrap();
        assert_eq!(hd, [2, 2, 2, BIN, N0]);
        assert_eq!(d, t.class);
        assert!(!p.with_extension("tmp").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Gerçek veri: `cargo test --release -p anatomy-prep -- --ignored nlm_tissue_real --nocapture`.
    /// Çıktı (TISSUE_WRITE=1 ile) `data/raw/nlm-vhf/derived/tissue.bin` ve `tissue-prob.bin`; görüntüler `$RUSTANATOMY_WORK/nlm-tissue/` (yoksa geçici klasör).
    #[test]
    #[ignore]
    fn nlm_tissue_real() {
        let t0 = std::time::Instant::now();
        let work = std::env::var_os("RUSTANATOMY_WORK")
            .map_or_else(std::env::temp_dir, std::path::PathBuf::from)
            .join("nlm-tissue");
        // Büyük çıktılar gerçek diske (git dışı türetilmiş veri), /tmp değil.
        let derived = Path::new(DERIVED);
        // /tmp paylaşımlı ve küçük (tmpfs): renk ve BT önbelleklenmez, yalnız maske bitleri (gzip).
        let v = read_rgb(&Path::new(RAW).join(crate::nlm::DIR), N0, N1, BIN).unwrap();
        println!(
            "rgb {}x{}x{} eksik {:?} {:.0} sn",
            v.w,
            v.h,
            v.nz,
            v.missing,
            t0.elapsed().as_secs_f32()
        );
        let n = [v.w, v.h, v.nz];
        let fine = crate::nlm::NlmToCt::read(&derived.join("nlm-ince.json"))
            .unwrap()
            .lattice([v.w, v.h, v.nz], BIN, N0, 4);
        let reg = |p: V3| fine.apply(p);
        let ct = sample_ct(&v, &reg, &Path::new(RAW).join(crate::FEMALE_CT)).unwrap();
        println!("bt {:.0} sn", t0.elapsed().as_secs_f32());
        let fp = work.join("flags16.bin.gz");
        let cached = std::fs::File::open(&fp).ok().and_then(|f| {
            let mut b = Vec::new();
            flate2::read::GzDecoder::new(f).read_to_end(&mut b).ok()?;
            (b.len() == 2 * v.w * v.h * v.nz).then(|| {
                b.as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| Flag::from_le_bytes(*c))
                    .collect::<Vec<Flag>>()
            })
        });
        let flags = match cached {
            Some(b) => b,
            None => {
                let fr = Frames::read(&Path::new(DEBUG).join("frames.json")).unwrap();
                let fm = ForwardMap::build(&fr, &reg, n, 4, |x, y, z| {
                    ct[x + n[0] * (y + n[1] * z)] > 300 || v.tissue(x, y, z)
                });
                println!("kafes {:.0} sn", t0.elapsed().as_secs_f32());
                let (f, log) =
                    mesh_flags(&Path::new(DEBUG).join("female-parts.bin"), &fm, n).unwrap();
                std::fs::write(work.join("flags-log.txt"), log.join("\n")).unwrap();
                let mut e = flate2::write::GzEncoder::new(
                    std::fs::File::create(&fp).unwrap(),
                    flate2::Compression::fast(),
                );
                let b: Vec<u8> = f.iter().flat_map(|x| x.to_le_bytes()).collect();
                e.write_all(&b).unwrap();
                e.finish().unwrap();
                f
            }
        };
        println!("maskeler {:.0} sn", t0.elapsed().as_secs_f32());
        let t = classify(&v, &ct, &flags);
        println!(
            "sınıflama {:.0} sn; tohum sayıları (yağ, kas, kemik, organ) {:?}",
            t0.elapsed().as_secs_f32(),
            t.model.counts
        );
        report(&t, &flags);
        if let Ok(pr) = std::env::var("PROBE") {
            for q in pr.split(';') {
                let a: Vec<usize> = q.split(',').filter_map(|s| s.parse().ok()).collect();
                let (nn, x, y) = (a[0], a[1], a[2]);
                let z = nn - N0;
                let c = v.at(x, y, z);
                let g = t.gains[z];
                let cc = [0, 1, 2].map(|k| (c[k] as f32 * g[k]).min(255.0));
                let cb = color_bin(cc);
                println!(
                    "sonda {nn} ({x},{y}): rgb {c:?} düz. {cc:?} renk-logp {:?} kas-eşik {} sınıf {} bt {}",
                    t.model.color[cb],
                    t.model.muscle_min,
                    t.class[(z * v.h + y) * v.w + x],
                    ct[(z * v.h + y) * v.w + x]
                );
            }
        }
        for nn in [1150usize, 1300, 1420, 1550, 1700, 1850] {
            side_by_side(&v, &t, &flags, nn, &work.join(format!("doku-{nn}.png"))).unwrap();
        }
        // Ortak çıktı yalnız TISSUE_WRITE=1 ile (deneme koşularında 250 MB yazmamak için).
        if std::env::var("TISSUE_WRITE").as_deref() == Ok("1") {
            write_volume(&derived.join("tissue.bin"), b"RAMV", &t, &t.class).unwrap();
            let p = derived.join("tissue-prob.bin");
            if let Err(e) = write_volume(&p, b"RAMP", &t, &t.prob) {
                let _ = std::fs::remove_file(p.with_extension("tmp"));
                println!("tissue-prob.bin yazılamadı: {e}");
            }
        }
        println!("bitti {:.0} sn", t0.elapsed().as_secs_f32());
    }

    fn report(t: &Tissue, flags: &[Flag]) {
        let mut tot = [0u64; 6];
        for c in &t.class {
            tot[*c as usize] += 1;
        }
        let body: u64 = tot[1..].iter().sum();
        println!("sınıflar (gövde içi oranı):");
        for (c, n) in ["dışarı", "yağ", "kas", "kemik", "organ", "belirsiz"]
            .iter()
            .zip(tot)
        {
            println!("  {c}: {n} ({:.1}%)", 100.0 * n as f64 / body as f64);
        }
        for (name, bit, excl) in [
            ("kas atlası", F_ATLAS, 0),
            (
                "kas atlası (organ/kemik maskesi dışı)",
                F_ATLAS,
                F_ORGANS | F_BONE,
            ),
            ("kalp+damar", F_HEART, 0),
            ("karaciğer", F_LIVER, 0),
            ("dalak", F_SPLEEN, 0),
            ("böbrek/üriner", F_KIDNEY, 0),
            ("akciğer/hava yolu", F_LUNG, 0),
            ("bağırsak/pankreas", F_BOWEL, 0),
            ("diğer organ", F_OTHER, 0),
            ("BoneHub kemik", F_BONE, 0),
        ] {
            let mut k = [0u64; 6];
            for (c, f) in t.class.iter().zip(flags) {
                if f & bit != 0 && f & excl == 0 {
                    k[*c as usize] += 1;
                }
            }
            let s: u64 = k[1..].iter().sum();
            let pc = |i: usize| 100.0 * k[i] as f64 / s.max(1) as f64;
            println!(
                "  {name}: {s} voksel; kas {:.1}%, yağ {:.1}%, kemik {:.1}%, organ {:.1}%, belirsiz {:.1}%",
                pc(2),
                pc(1),
                pc(3),
                pc(4),
                pc(5)
            );
        }
    }

    /// Gövde kutusuna kırpılmış, 2x büyütülmüş 2x2 pano: renkli kesit | sınıf haritası // maske sınırları
    /// (organ mavi, atlas yeşil) renkli kesit üstünde | kas olasılığı (gri).
    fn side_by_side(v: &Volume, t: &Tissue, flags: &[Flag], n: usize, path: &Path) -> Result<()> {
        let (w, h) = (v.w, v.h);
        let z = n - v.n0;
        let cls = |x: usize, y: usize| t.class[(z * h + y) * w + x];
        let (mut x0, mut x1, mut y0, mut y1) = (w, 0, h, 0);
        for y in 0..h {
            for x in 0..w {
                if cls(x, y) != OUT {
                    (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
                }
            }
        }
        let (x0, y0) = (x0.saturating_sub(5), y0.saturating_sub(5));
        println!("pano {n}: kırpma kökeni ({x0}, {y0}), 2x");
        let (x1, y1) = ((x1 + 6).min(w), (y1 + 6).min(h));
        let (cw, ch, s) = (x1 - x0, y1 - y0, 2);
        let (pw, ph) = (2 * cw * s, 2 * ch * s);
        let mut px = vec![0u8; pw * ph * 3];
        for y in y0..y1 {
            for x in x0..x1 {
                let i = (z * h + y) * w + x;
                let c = v.at(x, y, z);
                let edge = |bit: Flag| {
                    let me = flags[i] & bit != 0;
                    [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .any(|(a, b)| {
                            let (xx, yy) = (x as i64 + a, y as i64 + b);
                            xx >= 0
                                && yy >= 0
                                && (xx as usize) < w
                                && (yy as usize) < h
                                && (flags[(z * h + yy as usize) * w + xx as usize] & bit != 0) != me
                        })
                };
                let o = if edge(F_ORGANS) {
                    [60, 140, 255]
                } else if edge(F_ATLAS) {
                    [40, 255, 40]
                } else {
                    c
                };
                let p = t.prob[i];
                let panels = [c, class_color(t.class[i]), o, [p, p, p]];
                for (k, col) in panels.iter().enumerate() {
                    let (ox, oy) = ((k % 2) * cw * s, (k / 2) * ch * s);
                    for dy in 0..s {
                        for dx in 0..s {
                            let (px_x, px_y) = (ox + (x - x0) * s + dx, oy + (y - y0) * s + dy);
                            px[(px_y * pw + px_x) * 3..(px_y * pw + px_x) * 3 + 3]
                                .copy_from_slice(col);
                        }
                    }
                }
            }
        }
        write_png(path, pw, ph, &px)
    }
}
