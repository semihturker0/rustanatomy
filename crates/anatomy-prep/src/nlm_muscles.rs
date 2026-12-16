//! NLM renkli kesitlerinden kas yüzeyleri (adım 3c, son kısım; docs/veri-kaynaklari.md 3.7).
//!
//! Girdi: etiket hacmi (`labels.bin`, kas bölme adımının çıktısı) ve NLM -> BT dönüşümü (`nlm::NlmToCt`,
//! `nlm-ince.json`). Kas başına: maske, küçük adacıkları atma, hafif yumuşatma ([0,2 0,6 0,2]), `ct::surface_nets`
//! (0,5 eş yüzeyi), köşeler NLM mm -> BT LPS mm -> yerleştirilmiş (`frames::Frames::ct_to_placed`).
//!
//! `labels.bin` biçimi (küçük uçlu): b"RAML", u32 sürüm (1), u32 w, h, nz, bin, n0; u32 L, L adet (u32 uzunluk +
//! UTF-8 anahtar, ör. `MALE:FMA9628`); sonra w*h*nz adet u16 (x en hızlı; 0 yok, i -> i. anahtar). Voksel (x, y, z)
//! NLM mm = (x * 0,33 * bin, y * 0,33 * bin, n0 + z) (`nlm::Volume::mm`).

use crate::frames::Frames;
use crate::icp::V3;
use crate::nlm::{NlmToCt, PIXEL_MM};
use anyhow::{ensure, Context, Result};
use std::io::{Read, Write};
use std::path::Path;

/// En büyük bileşenin bu oranından küçük adacıklar atılır.
const ISLAND_FRAC: f64 = 0.05;
/// Bundan küçük adacıklar her durumda atılır (voksel; bin 3'te ~1 mm³).
const ISLAND_MIN: usize = 300;
/// Bundan küçük kaslar hiç yazılmaz (voksel).
const MUSCLE_MIN: usize = 500;
/// Yüzey, köşe dönüşümünden önce en çok bu kadar üçgene indirilir (hattın kendi bütçesi ayrıca var).
const MAX_TRIS: usize = 40_000;
/// Kesme kutusu payı (voksel): yumuşatmadan sonra kenar yine dışarıda kalsın.
const PAD: usize = 3;

pub struct Labels {
    pub w: usize,
    pub h: usize,
    pub nz: usize,
    pub bin: usize,
    pub n0: usize,
    /// Etiket i (1'den) -> `keys[i - 1]`.
    pub keys: Vec<String>,
    pub data: Vec<u16>,
}

impl Labels {
    pub fn read(path: &Path) -> Result<Labels> {
        let mut b = Vec::new();
        std::fs::File::open(path)
            .with_context(|| format!("okunamadı: {}", path.display()))?
            .read_to_end(&mut b)?;
        ensure!(b.len() >= 32 && &b[..4] == b"RAML", "etiket biçimi değil");
        let mut o = 4;
        let u = |o: &mut usize| -> Result<u32> {
            ensure!(*o + 4 <= b.len(), "etiket dosyası kısa");
            let v = u32::from_le_bytes(b[*o..*o + 4].try_into()?);
            *o += 4;
            Ok(v)
        };
        ensure!(u(&mut o)? == 1, "etiket sürümü");
        let mut dims = [0usize; 5];
        for d in &mut dims {
            *d = u(&mut o)? as usize;
        }
        let [w, h, nz, bin, n0] = dims;
        let l = u(&mut o)? as usize;
        let mut keys = Vec::with_capacity(l);
        for _ in 0..l {
            let n = u(&mut o)? as usize;
            ensure!(o + n <= b.len(), "etiket dosyası kısa");
            keys.push(String::from_utf8(b[o..o + n].to_vec())?);
            o += n;
        }
        let len = w * h * nz;
        ensure!(
            b.len() == o + 2 * len,
            "etiket verisi boyu: {} / {}",
            b.len() - o,
            2 * len
        );
        let data = b[o..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        Ok(Labels {
            w,
            h,
            nz,
            bin,
            n0,
            keys,
            data,
        })
    }

    /// Hatta kullanılmaz (etiketleri kas bölme adımı yazar); testler ve geçici etiketler için.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn write(&self, path: &Path) -> Result<()> {
        let mut f = std::io::BufWriter::new(
            std::fs::File::create(path)
                .with_context(|| format!("yazılamadı: {}", path.display()))?,
        );
        f.write_all(b"RAML")?;
        for v in [
            1,
            self.w,
            self.h,
            self.nz,
            self.bin,
            self.n0,
            self.keys.len(),
        ] {
            f.write_all(&(v as u32).to_le_bytes())?;
        }
        for k in &self.keys {
            f.write_all(&(k.len() as u32).to_le_bytes())?;
            f.write_all(k.as_bytes())?;
        }
        for v in &self.data {
            f.write_all(&v.to_le_bytes())?;
        }
        Ok(())
    }

    fn idx(&self, x: usize, y: usize, z: usize) -> usize {
        x + self.w * (y + self.h * z)
    }

    /// Tamamen boş kesitler (kaynakta eksik, ör. n 1493-1497) en yakın dolu komşu kesitten kopyalanır; aksi hâlde
    /// kaslar orada ikiye bölünür. Döner: doldurulan kesitlerin n'leri.
    pub fn fill_empty_slices(&mut self) -> Vec<usize> {
        let plane = self.w * self.h;
        let empty: Vec<bool> = (0..self.nz)
            .map(|z| {
                self.data[z * plane..(z + 1) * plane]
                    .iter()
                    .all(|v| *v == 0)
            })
            .collect();
        let mut filled = Vec::new();
        for z in 0..self.nz {
            if !empty[z] {
                continue;
            }
            let below = (0..z).rev().find(|&k| !empty[k]);
            let above = (z + 1..self.nz).find(|&k| !empty[k]);
            // Yalnız iki yanı dolu boşluklar (hacmin uçları gerçekten boş olabilir).
            let (Some(b), Some(a)) = (below, above) else {
                continue;
            };
            let src = if z - b <= a - z { b } else { a };
            self.data
                .copy_within(src * plane..(src + 1) * plane, z * plane);
            filled.push(self.n0 + z);
        }
        filled
    }

    /// Voksel NLM mm (kesirli voksel koordinatı).
    pub fn mm(&self, p: V3) -> V3 {
        let s = PIXEL_MM * self.bin as f64;
        [p[0] * s, p[1] * s, self.n0 as f64 + p[2]]
    }
}

/// Bir kasın yüzeyi.
pub struct MuscleSurface {
    /// Etiket anahtarı (`MALE:FMA...`).
    pub key: String,
    /// Kalan voksellerin hacmi (BT mm³, küresel ölçekle).
    pub volume_mm3: f64,
    /// Atılan adacık sayısı ve vokselleri.
    pub islands_dropped: (usize, usize),
    /// Yerleştirilmiş çerçeve (glTF metre).
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

/// Kesilmiş kutuda 6-komşu bağlı bileşenler; küçük adacıklar maskeden silinir. Döner: (atılan sayı, voksel).
fn drop_islands(mask: &mut [bool], n: [usize; 3]) -> (usize, usize) {
    let mut comp = vec![u32::MAX; mask.len()];
    let mut sizes: Vec<usize> = Vec::new();
    let mut stack = Vec::new();
    for s in 0..mask.len() {
        if !mask[s] || comp[s] != u32::MAX {
            continue;
        }
        let c = sizes.len() as u32;
        let mut size = 0;
        comp[s] = c;
        stack.push(s);
        while let Some(i) = stack.pop() {
            size += 1;
            let (x, y, z) = (i % n[0], (i / n[0]) % n[1], i / (n[0] * n[1]));
            let mut nb = |ok: bool, j: usize| {
                if ok && mask[j] && comp[j] == u32::MAX {
                    comp[j] = c;
                    stack.push(j);
                }
            };
            nb(x > 0, i.wrapping_sub(1));
            nb(x + 1 < n[0], i + 1);
            nb(y > 0, i.wrapping_sub(n[0]));
            nb(y + 1 < n[1], i + n[0]);
            nb(z > 0, i.wrapping_sub(n[0] * n[1]));
            nb(z + 1 < n[2], i + n[0] * n[1]);
        }
        sizes.push(size);
    }
    let largest = sizes.iter().copied().max().unwrap_or(0);
    let keep: Vec<bool> = sizes
        .iter()
        .map(|&s| s == largest || (s >= ISLAND_MIN && s as f64 >= ISLAND_FRAC * largest as f64))
        .collect();
    let mut dropped = (0, 0);
    for (c, k) in keep.iter().enumerate() {
        if !k {
            dropped.0 += 1;
            dropped.1 += sizes[c];
        }
    }
    for i in 0..mask.len() {
        if mask[i] && !keep[comp[i] as usize] {
            mask[i] = false;
        }
    }
    dropped
}

/// Ayrılabilir [0,2 0,6 0,2] yumuşatma (σ ~0,6 voksel; kenarlar kıstırılır). Kutu ortalaması (1/3) tek voksel
/// kalınlığındaki kas yapraklarını 0,5 eşiğinin altına düşürüyordu (geçici etiketlerle denendi, 13 Ara 2026).
fn blur(f: &[f32], n: [usize; 3]) -> Vec<f32> {
    let mut cur = f.to_vec();
    for axis in 0..3 {
        let stride = [1, n[0], n[0] * n[1]][axis];
        let mut next = vec![0f32; cur.len()];
        for (i, out) in next.iter_mut().enumerate() {
            let c = [i % n[0], (i / n[0]) % n[1], i / (n[0] * n[1])][axis];
            let a = if c > 0 { cur[i - stride] } else { cur[i] };
            let b = if c + 1 < n[axis] {
                cur[i + stride]
            } else {
                cur[i]
            };
            *out = 0.2 * a + 0.6 * cur[i] + 0.2 * b;
        }
        cur = next;
    }
    cur
}

/// Bir etiketin yüzeyi, voksel koordinatlarında (kesirli). (köşeler, üçgenler, voksel, adacık)
pub fn label_surface(
    labels: &Labels,
    label: u16,
    lo: [usize; 3],
    hi: [usize; 3],
) -> (Vec<V3>, Vec<u32>, usize, (usize, usize)) {
    // Kutu: [lo - PAD, hi + PAD] (hacim dışına taşan kısım boş sayılır).
    let o = lo.map(|v| v as i64 - PAD as i64);
    let n = [0, 1, 2].map(|i| hi[i] - lo[i] + 1 + 2 * PAD);
    let dims = [labels.w, labels.h, labels.nz];
    let mut mask = vec![false; n[0] * n[1] * n[2]];
    for z in 0..n[2] {
        for y in 0..n[1] {
            for x in 0..n[0] {
                let g = [x as i64 + o[0], y as i64 + o[1], z as i64 + o[2]];
                if (0..3).any(|i| g[i] < 0 || g[i] >= dims[i] as i64) {
                    continue;
                }
                let v = labels.data[labels.idx(g[0] as usize, g[1] as usize, g[2] as usize)];
                mask[x + n[0] * (y + n[1] * z)] = v == label;
            }
        }
    }
    let dropped = drop_islands(&mut mask, n);
    let voxels = mask.iter().filter(|m| **m).count();
    if voxels == 0 {
        return (Vec::new(), Vec::new(), 0, dropped);
    }
    let f: Vec<f32> = mask.iter().map(|m| if *m { 1.0 } else { 0.0 }).collect();
    let f = blur(&f, n);
    let field: Vec<f32> = f.iter().map(|v| 0.5 - v).collect();
    let (pos, idx) = crate::ct::surface_nets(&field, n);
    let pos = pos
        .into_iter()
        .map(|p| [0, 1, 2].map(|i| p[i] + o[i] as f64))
        .collect();
    (pos, idx, voxels, dropped)
}

/// Etiket başına sınır kutusu (voksel, dahil); etiketi olmayanlar None.
fn bounds(labels: &Labels) -> Vec<Option<([usize; 3], [usize; 3])>> {
    let mut b: Vec<Option<([usize; 3], [usize; 3])>> = vec![None; labels.keys.len() + 1];
    for z in 0..labels.nz {
        for y in 0..labels.h {
            for x in 0..labels.w {
                let l = labels.data[labels.idx(x, y, z)] as usize;
                if l == 0 || l > labels.keys.len() {
                    continue;
                }
                let p = [x, y, z];
                b[l] = Some(match b[l] {
                    None => (p, p),
                    Some((lo, hi)) => (
                        [0, 1, 2].map(|i| lo[i].min(p[i])),
                        [0, 1, 2].map(|i| hi[i].max(p[i])),
                    ),
                });
            }
        }
    }
    b
}

/// Etiketlerin yüzeyleri, yerleştirilmiş çerçevede. 4 iş parçacığı. `only`: yalnız bu FMA'lar (`None`: hepsi).
pub fn surfaces(
    labels: &Labels,
    map: &NlmToCt,
    frames: &Frames,
    only: Option<&std::collections::BTreeSet<String>>,
) -> Vec<MuscleSurface> {
    let mut b = bounds(labels);
    if let Some(only) = only {
        for (l, key) in labels.keys.iter().enumerate() {
            if !only.contains(fma_of(key)) {
                b[l + 1] = None;
            }
        }
    }
    let s = map.global().scale;
    let vox_mm3 = (PIXEL_MM * labels.bin as f64 * s).powi(2) * s;
    let jobs = std::sync::Mutex::new((1..b.len()).rev().collect::<Vec<usize>>());
    let out = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|sc| {
        for _ in 0..4 {
            sc.spawn(|| loop {
                let Some(l) = jobs.lock().unwrap().pop() else {
                    return;
                };
                let Some((lo, hi)) = b[l] else { continue };
                let (pos, idx, voxels, dropped) = label_surface(labels, l as u16, lo, hi);
                if voxels < MUSCLE_MIN || idx.is_empty() {
                    continue;
                }
                // Voksel -> NLM mm -> LPS mm; sadeleştirme LPS'te (mm, f32 yeter), sonra yerleştirilmiş.
                let lps: Vec<[f32; 3]> = pos
                    .iter()
                    .map(|p| map.nlm_to_ct(labels.mm(*p)).map(|v| v as f32))
                    .collect();
                let (lps, idx) = crate::simplify::weld(&lps, &idx);
                let (lps, idx) = if idx.len() / 3 > MAX_TRIS {
                    crate::simplify::simplify(&lps, &idx, MAX_TRIS)
                } else {
                    (lps, idx)
                };
                let positions = lps
                    .iter()
                    .map(|p| frames.ct_to_placed(p.map(f64::from)).map(|v| v as f32))
                    .collect();
                out.lock().unwrap().push(MuscleSurface {
                    key: labels.keys[l - 1].clone(),
                    volume_mm3: voxels as f64 * vox_mm3,
                    islands_dropped: dropped,
                    positions,
                    indices: idx,
                });
            });
        }
    });
    let mut v = out.into_inner().unwrap();
    v.sort_by(|a, b| a.key.cmp(&b.key));
    v
}

/// Gerilmiş üçgenler: yerleştirilmiş çerçevede (metre) bir kenarı `max_edge`'den uzun olanlar. `frames`'in güvenilmez
/// olduğu yerde (el, ön kol, pelvis altı) komşu köşeler farklı kemiklerin dönüşümüyle taşınıp kas uzak bir yere
/// gerilebiliyor (13 Ara 2026: sol ön kol kasları kalçaya uzanan yaprak). Döner: (kalan indeksler, atılan üçgen).
pub fn drop_stretched(positions: &[[f32; 3]], indices: &[u32], max_edge: f32) -> (Vec<u32>, usize) {
    let d2 = |a: u32, b: u32| {
        let (p, q) = (positions[a as usize], positions[b as usize]);
        (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f32>()
    };
    let lim = max_edge * max_edge;
    let mut kept = Vec::with_capacity(indices.len());
    let mut dropped = 0;
    for t in indices.as_chunks::<3>().0 {
        if d2(t[0], t[1]) > lim || d2(t[1], t[2]) > lim || d2(t[2], t[0]) > lim {
            dropped += 1;
        } else {
            kept.extend_from_slice(t);
        }
    }
    (kept, dropped)
}

/// Etiket anahtarındaki FMA (`MALE:FMA9628` -> `FMA9628`; öneksiz anahtar olduğu gibi).
pub fn fma_of(key: &str) -> &str {
    key.rsplit(':').next().unwrap_or(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sphere_labels() -> Labels {
        // 40^3, iki küre: etiket 1 (r 8) ve uzakta küçük adacık (r 2, aynı etiket), etiket 2 (r 5).
        let n = 40;
        let mut data = vec![0u16; n * n * n];
        for z in 0..n {
            for y in 0..n {
                for x in 0..n {
                    let d = |c: [f64; 3]| {
                        ((x as f64 - c[0]).powi(2)
                            + (y as f64 - c[1]).powi(2)
                            + (z as f64 - c[2]).powi(2))
                        .sqrt()
                    };
                    let i = x + n * (y + n * z);
                    if d([12.0, 12.0, 12.0]) <= 8.0 || d([33.0, 33.0, 33.0]) <= 2.0 {
                        data[i] = 1;
                    } else if d([28.0, 12.0, 28.0]) <= 5.0 {
                        data[i] = 2;
                    }
                }
            }
        }
        Labels {
            w: n,
            h: n,
            nz: n,
            bin: 3,
            n0: 1001,
            keys: vec!["MALE:FMA1".into(), "MALE:FMA2".into()],
            data,
        }
    }

    #[test]
    fn stretched_triangles_are_dropped() {
        let p = [
            [0.0, 0.0, 0.0],
            [0.001, 0.0, 0.0],
            [0.0, 0.001, 0.0],
            [0.5, 0.0, 0.0],
        ];
        let (k, n) = drop_stretched(&p, &[0, 1, 2, 0, 1, 3], 0.02);
        assert_eq!((k, n), (vec![0, 1, 2], 1));
    }

    #[test]
    fn labels_roundtrip_and_fill() {
        let mut l = sphere_labels();
        let dir = std::env::temp_dir().join(format!("nlm-muscles-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("labels.bin");
        l.write(&p).unwrap();
        let r = Labels::read(&p).unwrap();
        assert_eq!((r.w, r.nz, r.n0, &r.keys), (40, 40, 1001, &l.keys));
        assert_eq!(r.data, l.data);
        std::fs::remove_dir_all(&dir).unwrap();
        // 12. kesiti boşalt: komşudan dolar (21-22 de iki küre arasında boş); uçtaki boş kesitler dolmaz.
        let plane = 40 * 40;
        l.data[12 * plane..13 * plane].fill(0);
        let filled = l.fill_empty_slices();
        assert_eq!(filled, vec![1001 + 12, 1001 + 21, 1001 + 22]);
        assert!(l.data[12 * plane..13 * plane].contains(&1));
    }

    #[test]
    fn surface_drops_island_and_keeps_volume() {
        let l = sphere_labels();
        let b = bounds(&l);
        let (lo, hi) = b[1].unwrap();
        let (pos, idx, voxels, dropped) = label_surface(&l, 1, lo, hi);
        assert_eq!(dropped.0, 1, "adacık atılmalı");
        // Kalan: r 8 küre (~2145 voksel).
        let exact = 4.0 / 3.0 * std::f64::consts::PI * 512.0;
        assert!((voxels as f64 - exact).abs() / exact < 0.05, "{voxels}");
        // Yüzey adacığın yanına gitmez.
        assert!(pos.iter().all(|p| p[0] < 25.0));
        let p32: Vec<[f32; 3]> = pos.iter().map(|p| p.map(|v| v as f32)).collect();
        let v = crate::simplify::volume(&p32, &idx);
        assert!(v > 0.0 && (v - exact).abs() / exact < 0.1, "{v} / {exact}");
    }

    #[test]
    fn fma_prefix() {
        assert_eq!(fma_of("MALE:FMA9628"), "FMA9628");
        assert_eq!(fma_of("FMA9628"), "FMA9628");
    }

    /// Üçgen ağını voksel ızgarasına çevirir (z doğrultusunda ışın paritesi; `costal::voxelize`'dan uyarlandı).
    /// Köşeler voksel biriminde.
    fn voxelize(pos: &[V3], idx: &[u32], l: &mut Labels, label: u16) {
        let (w, h, nz) = (l.w, l.h, l.nz);
        let mut hits: Vec<Vec<f64>> = vec![Vec::new(); w * h];
        let (jx, jy) = (1.3e-4, 2.7e-4);
        for t in idx.as_chunks::<3>().0 {
            let [a, b, c] = [0, 1, 2].map(|q| pos[t[q] as usize]);
            let lo = |q: usize| a[q].min(b[q]).min(c[q]);
            let hi = |q: usize| a[q].max(b[q]).max(c[q]);
            let i0 = lo(0).ceil().max(0.0) as usize;
            let i1 = (hi(0).floor() as i64).min(w as i64 - 1);
            let j0 = lo(1).ceil().max(0.0) as usize;
            let j1 = (hi(1).floor() as i64).min(h as i64 - 1);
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
                    hits[i + w * j].push(a[2] + u * (b[2] - a[2]) + v * (c[2] - a[2]));
                }
            }
        }
        for i in 0..w {
            for j in 0..h {
                let hz = &mut hits[i + w * j];
                hz.sort_by(f64::total_cmp);
                for p in hz.as_chunks::<2>().0 {
                    let k0 = p[0].ceil().max(0.0) as usize;
                    let k1 = (p[1].floor() as i64).min(nz as i64 - 1);
                    for k in k0 as i64..=k1 {
                        let o = l.idx(i, j, k as usize);
                        l.data[o] = label;
                    }
                }
            }
        }
    }

    /// Geçici etiket hacmi (kas bölme çıktısı gelene kadar, yalnız hattı denemek için): önbellekteki erkekten
    /// uyarlanan kaslar (`MALE:`) yerleştirilmiş -> BT -> NLM ızgarasına (bin 3, n 1001-1909) voksele çevrilir.
    /// `NLM_TISSUE` (tissue.bin) varsa yalnız kas (2) vokselleri kalır. Sonra yüzeyler çıkarılıp hacimler erkekten
    /// uyarlanan yüzeyin hacmiyle karşılaştırılır (zincirin gidiş-dönüş denetimi).
    /// `NLM_FINE=<nlm-ince.json> [NLM_LABELS_OUT=<labels.bin>] cargo test --release -p anatomy-prep -- --ignored
    /// nlm_temp_labels --nocapture`
    #[test]
    #[ignore]
    fn nlm_temp_labels() {
        let dbg = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/debug"));
        let frames = Frames::read(&dbg.join(crate::cache::FRAMES)).unwrap();
        let parts = crate::cache::read_parts(&dbg.join(crate::cache::PARTS)).unwrap();
        let map = NlmToCt::read(Path::new(&std::env::var("NLM_FINE").unwrap())).unwrap();
        // Yer darsa (dosya ~0,5 GB) `NLM_TEMP_BIN=6` ile kaba ızgara (biçim aynı, başlıkta bin).
        let bin: usize = std::env::var("NLM_TEMP_BIN").map_or(3, |s| s.parse().unwrap());
        let (w, h, nz, n0) = (2048 / bin, 1216 / bin, 909, 1001);
        let mut l = Labels {
            w,
            h,
            nz,
            bin,
            n0,
            keys: Vec::new(),
            data: vec![0; w * h * nz],
        };
        let px = PIXEL_MM * bin as f64;
        let t = std::time::Instant::now();
        let muscles: Vec<_> = parts
            .iter()
            .filter(|p| p.key.starts_with("MALE:") && p.system == "muscular")
            .collect();
        // Yerleştirilmiş -> BT: `placed_to_ct` (Newton) bu iş için çok yavaş (30 dk'da bitmedi). Yaklaşık ters:
        // en yakın kemiklerin ters dönüşümlerinin ağırlıklı ortalaması (`frames.rs` başlangıç tahmini, aynı ağırlık).
        let ff = frames.to_file();
        let sims: Vec<crate::icp::Similarity> = ff
            .bones
            .iter()
            .map(|b| crate::icp::Similarity {
                scale: b.scale,
                rot: b.rot,
                trans: b.trans,
            })
            .collect();
        let inv: Vec<_> = sims.iter().map(|s| s.inverse()).collect();
        let sample_bone: Vec<usize> = ff.samples.iter().map(|s| s.0 as usize).collect();
        let placed_grid = crate::icp::Grid::new(
            ff.samples
                .iter()
                .map(|(b, p)| sims[*b as usize].apply(*p))
                .collect(),
            0.02,
        );
        let placed_to_ct = |q: V3| -> V3 {
            let mut best: Vec<(usize, f64)> = Vec::new();
            for (i, d2) in placed_grid.k_nearest(q, 48, 0.15) {
                let b = sample_bone[i];
                match best.iter_mut().find(|x| x.0 == b) {
                    Some(x) => x.1 = x.1.min(d2.sqrt()),
                    None => best.push((b, d2.sqrt())),
                }
            }
            if best.is_empty() {
                return frames.placed_to_ct(q);
            }
            let w: Vec<f64> = best.iter().map(|x| 1.0 / (x.1 + 0.005).powi(4)).collect();
            let s: f64 = w.iter().sum();
            let mut p = [0.0; 3];
            for ((b, _), wb) in best.iter().zip(&w) {
                let r = inv[*b].apply(q);
                for i in 0..3 {
                    p[i] += wb / s * r[i];
                }
            }
            crate::ct::raw_to_lps_mm(p)
        };
        // Köşe dönüşümü 4 iş parçacığında; önce 3000 üçgene sadeleştir.
        let jobs = std::sync::Mutex::new((0..muscles.len()).collect::<Vec<_>>());
        let done = std::sync::Mutex::new(Vec::new());
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| loop {
                    let Some(i) = jobs.lock().unwrap().pop() else {
                        return;
                    };
                    let p = muscles[i];
                    let (pos, idx) = crate::simplify::weld(&p.positions, &p.indices);
                    let (pos, idx) = crate::simplify::simplify(&pos, &idx, 3000);
                    let vox: Vec<V3> = pos
                        .iter()
                        .map(|q| {
                            let c = map.ct_to_nlm(placed_to_ct(q.map(f64::from)));
                            [c[0] / px, c[1] / px, c[2] - n0 as f64]
                        })
                        .collect();
                    done.lock().unwrap().push((i, vox, idx));
                });
            }
        });
        let mut done = done.into_inner().unwrap();
        done.sort_by_key(|x| x.0);
        for (i, vox, idx) in done {
            let inside = vox.iter().any(|v| {
                v[0] >= 0.0
                    && v[1] >= 0.0
                    && v[2] >= 0.0
                    && v[0] < w as f64
                    && v[1] < h as f64
                    && v[2] < nz as f64
            });
            if !inside {
                continue;
            }
            l.keys.push(muscles[i].key.clone());
            let label = l.keys.len() as u16;
            voxelize(&vox, &idx, &mut l, label);
        }
        if let Ok(tp) = std::env::var("NLM_TISSUE") {
            let b = std::fs::read(tp).unwrap();
            let body = &b[b.len() - w * h * nz..];
            let mut kept = 0usize;
            for (v, t) in l.data.iter_mut().zip(body) {
                if *t != 2 {
                    *v = 0;
                } else if *v != 0 {
                    kept += 1;
                }
            }
            println!("doku maskesiyle kalan kas vokseli: {kept}");
        }
        println!(
            "{} etiket ({:.0} sn)",
            l.keys.len(),
            t.elapsed().as_secs_f32()
        );
        if let Ok(out) = std::env::var("NLM_LABELS_OUT") {
            l.write(Path::new(&out)).unwrap();
            println!("yazıldı: {out}");
        }
        l.fill_empty_slices();
        let surf = surfaces(&l, &map, &frames, None);
        let mut ratios = Vec::new();
        for s in &surf {
            let src = parts.iter().find(|p| p.key == s.key).unwrap();
            let v0 = crate::simplify::volume(&src.positions, &src.indices) * 1e9;
            let v1 = crate::simplify::volume(&s.positions, &s.indices) * 1e9;
            ratios.push((v1 / v0, s.key.clone()));
            println!(
                "{} voksel {:.1} cm³, yüzey {:.1} cm³, kaynak {:.1} cm³, {} üçgen, adacık {:?}",
                s.key,
                s.volume_mm3 / 1000.0,
                v1 / 1000.0,
                v0 / 1000.0,
                s.indices.len() / 3,
                s.islands_dropped
            );
        }
        ratios.sort_by(|a, b| a.0.total_cmp(&b.0));
        if !ratios.is_empty() {
            println!(
                "{} yüzey; hacim oranı (yüzey / kaynak) ortanca {:.2}, %10 {:.2}, %90 {:.2}; toplam {:.0} sn",
                ratios.len(),
                ratios[ratios.len() / 2].0,
                ratios[ratios.len() / 10].0,
                ratios[ratios.len() * 9 / 10].0,
                t.elapsed().as_secs_f32()
            );
        }
    }

    /// Önbellekteki dönüşüm; `NLM_DROP_BONES=RIB,THORACIC`: o kemiklerin örnekleri çıkarılır (gerilmeyi hangi kemiğin
    /// yaptığını ayırmak için).
    fn test_frames(dbg: &Path) -> Frames {
        let mut ff = Frames::read(&dbg.join(crate::cache::FRAMES)).unwrap().to_file();
        if let Ok(d) = std::env::var("NLM_DROP_BONES") {
            let drop: Vec<bool> = ff.bones.iter().map(|b| d.split(',').any(|k| b.key.contains(k))).collect();
            ff.samples.retain(|s| !drop[s.0 as usize]);
        }
        Frames::from_file(ff)
    }

    /// Gerilmiş üçgenler nerede (NLM kesit no, kemik ağırlıkları); etiket yüzeyi ve elle tohumlanmış yüzey ayrı ayrı.
    /// `NLM_DIR=<labels.bin, nlm-ince.json, nlm-yuzey> NLM_FMAS=FMA38461,... cargo test --release -p anatomy-prep --
    /// --ignored nlm_stretch_where --nocapture` (`assets/debug/frames.json` okunur).
    #[test]
    #[ignore]
    fn nlm_stretch_where() {
        let dir = std::path::PathBuf::from(std::env::var("NLM_DIR").unwrap());
        let want = std::env::var("NLM_FMAS").unwrap();
        let dbg = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/debug"));
        let frames = test_frames(dbg);
        let map = NlmToCt::read(&dir.join("nlm-ince.json")).unwrap();
        let mut l = Labels::read(&dir.join("labels.bin")).unwrap();
        l.fill_empty_slices();
        let b = bounds(&l);
        for fma in want.split(',') {
            let show = |ad: &str, nlm: &[V3], idx: &[u32]| {
                let lps: Vec<V3> = nlm.iter().map(|p| map.nlm_to_ct(*p)).collect();
                let pos: Vec<[f32; 3]> = lps.iter().map(|p| frames.ct_to_placed(*p).map(|v| v as f32)).collect();
                let (kept, d) = drop_stretched(&pos, idx, 0.02);
                let good: std::collections::HashSet<[u32; 3]> = kept.as_chunks::<3>().0.iter().copied().collect();
                println!("{fma} {ad}: gerilmiş {d}/{}", idx.len() / 3);
                let mut h = std::collections::BTreeMap::new();
                for t in idx.as_chunks::<3>().0.iter().filter(|t| !good.contains(*t)) {
                    let p = nlm[t[0] as usize];
                    let w = frames.raw_weights(crate::ct::lps_mm_to_raw(lps[t[0] as usize]).map(f64::from));
                    let e = h.entry((p[2] / 5.0) as i64 * 5).or_insert((0usize, [0.0; 2], String::new()));
                    e.0 += 1;
                    e.1 = [e.1[0] + p[0] / PIXEL_MM, e.1[1] + p[1] / PIXEL_MM];
                    e.2 = w.iter().take(4).map(|(k, v)| format!("{k} {v:.2}")).collect::<Vec<_>>().join(" ");
                }
                for (n, (c, s, w)) in h {
                    println!("   n {n}-{}: {c} üçgen, piksel ({:.0},{:.0}), {w}", n + 4, s[0] / c as f64, s[1] / c as f64);
                }
            };
            let k = l.keys.iter().position(|k| fma_of(k) == fma).unwrap() + 1;
            if let Some((lo, hi)) = b[k] {
                let (pos, idx, vox, dr) = label_surface(&l, k as u16, lo, hi);
                let nlm: Vec<V3> = pos.iter().map(|p| l.mm(*p)).collect();
                println!("{fma} etiket n {}-{}, {vox} voksel, adacık {dr:?}", lo[2] + l.n0, hi[2] + l.n0);
                show("etiket (sadeleştirilmemiş)", &nlm, &idx);
            }
            let f = dir.join("nlm-yuzey").join(format!("{fma}.stl"));
            if f.exists() {
                let raw = crate::stl::parse(fma, &std::fs::read(&f).unwrap()).unwrap();
                let (pos, idx) = crate::simplify::weld(&raw.positions, &raw.indices);
                let nlm: Vec<V3> = pos.iter().map(|p| [-p[0], p[2], p[1]].map(|v| f64::from(v) * 1000.0)).collect();
                show("doğrudan", &nlm, &idx);
            }
        }
    }

    /// İnce yapılar (tendon) hatta bozuluyor mu: `nlm-yuzey/*.stl` -> `direct_surface` (kaynak + sadeleştirme +
    /// yerleştirme) -> deri içine çekme. Kas başına üçgen, gerilmiş üçgen, kapalı hacim ve itilen köşe; `TENDON_OUT`
    /// verilirse iki aşamanın STL'leri ve kol kemikleri (önbellekten) oraya yazılır.
    /// `NLM_DIR=... [NLM_DROP_BONES=RIB] [TENDON_OUT=...] cargo test --release -p anatomy-prep -- --ignored
    /// nlm_direct_stages --nocapture`
    #[test]
    #[ignore]
    fn nlm_direct_stages() {
        let dir = std::path::PathBuf::from(std::env::var("NLM_DIR").unwrap());
        let out = std::env::var("TENDON_OUT").ok().map(std::path::PathBuf::from);
        let dbg = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/debug"));
        let frames = test_frames(dbg);
        let parts = crate::cache::read_parts(&dbg.join(crate::cache::PARTS)).unwrap();
        let map = NlmToCt::read(&dir.join("nlm-ince.json")).unwrap();
        let skin = parts.iter().find(|p| p.key == "HRA:VH_F_skin").unwrap();
        let field = crate::arm::SkinField::new(&crate::obj::ObjPart {
            positions: skin.positions.clone(),
            indices: skin.indices.clone(),
            ..Default::default()
        });
        let stl = |name: &str, pos: &[[f32; 3]], idx: &[u32]| {
            let Some(o) = &out else { return };
            let mut b = vec![0u8; 80];
            b.extend_from_slice(&((idx.len() / 3) as u32).to_le_bytes());
            for t in idx.as_chunks::<3>().0 {
                b.extend_from_slice(&[0; 12]);
                for i in t {
                    for v in pos[*i as usize] {
                        b.extend_from_slice(&v.to_le_bytes());
                    }
                }
                b.extend_from_slice(&[0; 2]);
            }
            std::fs::write(o.join(format!("{name}.stl")), b).unwrap();
        };
        if let Some(o) = &out {
            std::fs::create_dir_all(o).unwrap();
            for p in &parts {
                let arm = ["ULNA", "RADIUS", "HUMERUS", "METACARPAL", "HAND"].iter().any(|k| p.key.contains(k));
                let carpal = ["SCAPHOID", "LUNATE", "TRIQ", "PISI", "TRAPEZ", "CAPIT", "HAMATE"];
                if p.key.starts_with("BH:") && (arm || carpal.iter().any(|k| p.key.contains(k))) {
                    stl(&p.key.replace(':', "_"), &p.positions, &p.indices);
                }
            }
            stl("deri", &skin.positions, &skin.indices);
        }
        let mut files: Vec<_> = std::fs::read_dir(dir.join("nlm-yuzey")).unwrap().map(|e| e.unwrap().path()).collect();
        files.sort();
        for f in files {
            let fma = f.file_stem().unwrap().to_string_lossy().into_owned();
            let raw = crate::stl::parse(&fma, &std::fs::read(&f).unwrap()).unwrap();
            let v0 = crate::simplify::volume(&raw.positions, &raw.indices).abs() * 1e6;
            let mut p = crate::direct_surface(&dir, &fma, &map, &frames).unwrap().unwrap();
            let (_, stretched) = drop_stretched(&p.positions, &p.indices, 0.02);
            let v1 = crate::simplify::volume(&p.positions, &p.indices).abs() * 1e6;
            stl(&format!("{fma}-yer"), &p.positions, &p.indices);
            let k = field.pull_inside(&mut p.positions, &p.indices, 0.001, 0.05, 15);
            let v2 = crate::simplify::volume(&p.positions, &p.indices).abs() * 1e6;
            stl(&format!("{fma}-cek"), &p.positions, &p.indices);
            println!(
                "{fma}: {} -> {} üçgen, gerilmiş {stretched}, itilen {k}/{}, hacim {v0:.1} (NLM mm) -> {v1:.1} -> {v2:.1} cm³",
                raw.indices.len() / 3,
                p.indices.len() / 3,
                p.positions.len()
            );
        }
    }
}
