//! NLM Visible Human kadın renkli kesitleri (docs/veri-kaynaklari.md 3.7): okuma ve kadının BT'sine hizalama.
//!
//! Dosyalara bakılarak doğrulanan (13 Ara 2026): `PNG_format/<bölge>/avf<n><a|b|c>.png`, 2048 x 1216 RGB;
//! n başın tepesinde 1001, aşağı doğru artar; her n için üç kesit (a, b, c). Arka plan mavi jel, kenarlarda siyah
//! çerçeve, altta Kodak gri ölçek kartı. Görüntü x'i kişinin soluna (LPS +x ile aynı), görüntü y'si öne (LPS -y)
//! doğru artar. NLM'nin belirttiği 0,33 mm piksel / kesit aralığı burada varsayılır; hizalamada ölçek serbest
//! bırakılır ve ölçülür.
//! abdomen `avf1492b`-`avf1497b` arası 16 dosya boş (7 KB); `a` kesitlerinde 1493-1497 boş.

// Hatta yalnız `NlmToCt` (okuma, `nlm_muscles`) kullanılıyor; hizalama ve öznitelikler testlerden çalıştırılır
// (`nlm_register_real`, `nlm_fine_real`).
#![allow(dead_code)]

use crate::icp::{self, IcpOptions, Similarity, V3};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const DIR: &str = "nlm-vhf/PNG_format";
const REGIONS: [&str; 3] = ["head", "thorax", "abdomen"];
const W0: usize = 2048;
const H0: usize = 1216;
/// Varsayılan piksel ve kesit aralığı (mm), NLM'ye göre; hizalama ölçeği ölçer.
pub const PIXEL_MM: f64 = 0.33;

/// Kaba renkli hacim: her n için `a` kesiti, `bin` x `bin` piksel ortalaması.
pub struct Volume {
    pub n0: usize,
    pub nz: usize,
    pub w: usize,
    pub h: usize,
    pub bin: usize,
    pub rgb: Vec<u8>,
    /// Boş ya da eksik kesitler.
    pub missing: Vec<usize>,
}

fn file(root: &Path, n: usize) -> Option<PathBuf> {
    REGIONS
        .iter()
        .map(|r| root.join(r).join(format!("avf{n}a.png")))
        .find(|p| p.exists())
}

impl Volume {
    pub fn read(root: &Path, n0: usize, n1: usize, bin: usize) -> Result<Volume> {
        let (w, h, nz) = (W0 / bin, H0 / bin, n1 - n0 + 1);
        let mut rgb = vec![0u8; w * h * 3 * nz];
        let missing = std::sync::Mutex::new(Vec::new());
        let jobs = std::sync::Mutex::new(rgb.chunks_mut(w * h * 3).enumerate().collect::<Vec<_>>());
        // Paylaşımlı makine: en çok 4 iş parçacığı.
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(4));
        std::thread::scope(|s| -> Result<()> {
            let handles: Vec<_> = (0..threads)
                .map(|_| {
                    s.spawn(|| -> Result<()> {
                        loop {
                            let Some((z, out)) = jobs.lock().unwrap().pop() else {
                                return Ok(());
                            };
                            let n = n0 + z;
                            let Some(f) = file(root, n) else {
                                missing.lock().unwrap().push(n);
                                continue;
                            };
                            let dec = png::Decoder::new(std::io::BufReader::new(
                                std::fs::File::open(&f)?,
                            ));
                            let mut r = dec.read_info()?;
                            let mut buf = vec![0u8; r.output_buffer_size().context("png boyutu")?];
                            let info = r.next_frame(&mut buf)?;
                            if (info.width as usize, info.height as usize) != (W0, H0)
                                || info.color_type != png::ColorType::Rgb
                            {
                                // Boş kesitler (7 KB) farklı biçimde olabilir: eksik sayılır.
                                missing.lock().unwrap().push(n);
                                continue;
                            }
                            for y in 0..h {
                                for x in 0..w {
                                    for c in 0..3 {
                                        let mut sum = 0u32;
                                        for dy in 0..bin {
                                            for dx in 0..bin {
                                                sum += buf
                                                    [((y * bin + dy) * W0 + x * bin + dx) * 3 + c]
                                                    as u32;
                                            }
                                        }
                                        out[(y * w + x) * 3 + c] = (sum / (bin * bin) as u32) as u8;
                                    }
                                }
                            }
                            // Boş kesit: neredeyse tek renk.
                            if out.iter().map(|v| *v as u32).max()
                                == out.iter().map(|v| *v as u32).min()
                            {
                                missing.lock().unwrap().push(n);
                            }
                        }
                    })
                })
                .collect();
            for h in handles {
                h.join().unwrap()?;
            }
            Ok(())
        })?;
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

    pub fn at(&self, x: usize, y: usize, z: usize) -> [u8; 3] {
        let o = ((z * self.h + y) * self.w + x) * 3;
        [self.rgb[o], self.rgb[o + 1], self.rgb[o + 2]]
    }

    /// Doku mu (mavi jel, siyah çerçeve, gri kart değil)? Kırmızı baskın ve yeterince parlak.
    pub fn tissue(&self, x: usize, y: usize, z: usize) -> bool {
        let [r, g, b] = self.at(x, y, z).map(i32::from);
        r >= 45 && r > b + 15 && r >= g
    }

    /// Kesitteki konumun "NLM mm" çerçevesi: (x * piksel, y * piksel, n). Ölçek varsayımdır.
    pub fn mm(&self, x: f64, y: f64, z: usize) -> V3 {
        let p = PIXEL_MM * self.bin as f64;
        [x * p, y * p, (self.n0 + z) as f64]
    }

    /// Gövde dış yüzeyi: kesit başına kenardan dokuya ulaşılamayan (doku olmayan) bölge dışarısı; dışarıya komşu
    /// doku pikselleri. `stride` ile seyreltilir. NLM mm.
    pub fn outline(&self, stride: usize) -> Vec<V3> {
        let mut pts = Vec::new();
        for z in (0..self.nz).step_by(stride) {
            if self.missing.contains(&(self.n0 + z)) {
                continue;
            }
            let outside = flood_outside(self.w, self.h, |x, y| self.tissue(x, y, z));
            for y in 1..self.h - 1 {
                for x in 1..self.w - 1 {
                    if outside[y * self.w + x] {
                        continue;
                    }
                    let edge = [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
                        .iter()
                        .any(|&(a, b)| outside[b * self.w + a]);
                    if edge && (x + y) % stride == 0 {
                        pts.push(self.mm(x as f64, y as f64, z));
                    }
                }
            }
        }
        pts
    }
}

/// Kesitin kenarından, `solid` olmayan pikseller boyunca dolgu: dışarısı.
pub fn flood_outside(w: usize, h: usize, solid: impl Fn(usize, usize) -> bool) -> Vec<bool> {
    let mut out = vec![false; w * h];
    let mut stack = Vec::new();
    for x in 0..w {
        stack.push((x, 0));
        stack.push((x, h - 1));
    }
    for y in 0..h {
        stack.push((0, y));
        stack.push((w - 1, y));
    }
    while let Some((x, y)) = stack.pop() {
        if out[y * w + x] || solid(x, y) {
            continue;
        }
        out[y * w + x] = true;
        if x > 0 {
            stack.push((x - 1, y));
        }
        if x + 1 < w {
            stack.push((x + 1, y));
        }
        if y > 0 {
            stack.push((x, y - 1));
        }
        if y + 1 < h {
            stack.push((x, y + 1));
        }
    }
    out
}

/// BT gövde dış yüzeyi (LPS mm), `k0..k1` dilimleri, `stride` seyreltme. Görüş alanı sınırına `fov_margin_mm`
/// kadar yakın noktalar atılır (orada yüzey gerçek değil, kesik).
pub fn ct_outline(ct: &Path, k0: usize, k1: usize, stride: usize) -> Result<Vec<V3>> {
    use crate::bonehub::{FOV_CENTER_MM, FOV_RADIUS_MM};
    let s = crate::ct::read_slab(ct, k0, k1)?;
    let (w, h) = (s.nx, s.ny);
    let mut pts = Vec::new();
    for k in (k0..k1).step_by(stride) {
        // Gövde: ham > 600 (HU > ~-420). Masa ince ve gövdeden ayrı kalıyor; dolgu kenardan.
        let outside = flood_outside(w, h, |i, j| s.at(i, j, k) > 600);
        for j in 1..h - 1 {
            for i in 1..w - 1 {
                if outside[j * w + i] || (i + j) % stride != 0 {
                    continue;
                }
                let edge = [(i - 1, j), (i + 1, j), (i, j - 1), (i, j + 1)]
                    .iter()
                    .any(|&(a, b)| outside[b * w + a]);
                if !edge {
                    continue;
                }
                let p = [
                    i as f64 * s.spacing[0],
                    j as f64 * s.spacing[1],
                    k as f64 * s.spacing[2],
                ];
                let r = (p[0] - FOV_CENTER_MM[0]).hypot(p[1] - FOV_CENTER_MM[1]);
                if r < FOV_RADIUS_MM - 8.0 {
                    pts.push(p);
                }
            }
        }
    }
    Ok(pts)
}

/// NLM mm -> LPS mm benzerlik dönüşümü: dış yüzey ICP'si. Başlangıç: y ve z ters (görüntü y öne, n aşağı),
/// ağırlık merkezleri çakışık. Hesap metrede (icp seçenekleri metre).
pub fn register(nlm: &[V3], ct: &[V3]) -> icp::IcpResult {
    let m = |p: &V3| p.map(|v| v / 1000.0);
    let src: Vec<V3> = nlm.iter().map(m).collect();
    let dst: Vec<V3> = ct.iter().map(m).collect();
    let c = |v: &[V3]| {
        let n = v.len() as f64;
        v.iter().fold([0.0; 3], |a, p| {
            [a[0] + p[0] / n, a[1] + p[1] / n, a[2] + p[2] / n]
        })
    };
    let (cs, cd) = (c(&src), c(&dst));
    let rot = [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]];
    let r = Similarity {
        scale: 1.0,
        rot,
        trans: [0.0; 3],
    };
    let rc = r.apply(cs);
    let init = Similarity {
        trans: [cd[0] - rc[0], cd[1] - rc[1], cd[2] - rc[2]],
        ..r
    };
    let o = |max_dist: f64, with_scale: bool| IcpOptions {
        iterations: 100,
        trim: 0.2,
        with_scale,
        max_dist,
        cell: 0.01,
    };
    let a = icp::icp_from(&src, dst.clone(), o(0.08, false), init);
    let b = icp::icp_from(&src, dst.clone(), o(0.03, true), a.transform);
    let mut res = icp::icp_from(&src, dst, o(0.015, true), b.transform);
    // Sonuç mm çerçevesinde: öteleme metreden mm'ye.
    res.transform.trans = res.transform.trans.map(|v| v * 1000.0);
    res
}

// ---------------------------------------------------------------------------------------------------------------
// İnce hizalama (adım 3c): küresel benzerliğin üstüne bölgesel rijit düzeltmeler.
//
// Özellik seçimi: dış yüzey (deri) + yağ/yağsız doku sınırı (kas yüzeyi). Renkten kemik denendi (13 Ara 2026,
// n 1550 tam çözünürlük, 5x5 ortalama): kemik (202, 158, 100) / (206, 173, 122), yağ (175, 157, 107) /
// (162, 132, 93); renkle ayrılmıyor. Yağ/yağsız ayrımı ise iki kaynakta da güçlü: renkli kesitte sarı yağ ile
// koyu kırmızı kas (g/r ~0,85 / ~0,45), BT'de yağ ~920 ile kas ~1050 (ham). Kas segmentasyonu için en önemli sınır
// da bu. BT kemiği (ham > 1250) yalnız bağımsız denetimde kullanılır: kemik vokselinin renkli kesitte açık renkli
// (yağsız olmayan) dokuya düşme oranı.
// ---------------------------------------------------------------------------------------------------------------

/// Yağsız doku (kas, organ) için yeşil/kırmızı oranı üst sınırı (yüzde).
const LEAN_GR_PCT: i32 = 62;
/// BT ham eşikleri: gövde, yağ/yağsız sınırı, kemik.
const CT_BODY: f32 = 600.0;
const CT_LEAN: f32 = 990.0;
const CT_BONE: f32 = 1250.0;
/// BT görüş alanı sınırına bu kadar (mm) yakın noktalar kullanılmaz (orada kesik).
const FOV_MARGIN_MM: f64 = 8.0;
/// Blok sınırı (n): 1493-1497 `a` kesitleri boş; sınır bu aralıkta.
pub const BLOCK_N: f64 = 1495.0;
/// Bölge ağırlığı: 1 / (d + EPS)^POW, d bölge kemiğine uzaklık (mm).
const W_EPS_MM: f64 = 10.0;
const W_POW: i32 = 4;
/// Ağırlık için uzaklık alanı ızgarası (mm) ve en büyük uzaklık.
const DIST_CELL_MM: f64 = 8.0;
const DIST_MAX_MM: f64 = 250.0;

/// İki sınıf öznitelik noktası (NLM mm ya da LPS mm).
#[derive(Default, Clone)]
pub struct Features {
    /// Dış yüzey.
    pub skin: Vec<V3>,
    /// Yağsız dokunun açık renkli dokuyla (yağ, kemik) sınırı.
    pub lean: Vec<V3>,
}

impl Volume {
    /// Yağsız doku: koyu kırmızı (kas, organ).
    pub fn lean(&self, x: usize, y: usize, z: usize) -> bool {
        let [r, g, _] = self.at(x, y, z).map(i32::from);
        self.tissue(x, y, z) && g * 100 < r * LEAN_GR_PCT
    }

    /// Kesit içi öznitelikler (`stride` kesit ve piksel seyreltme). NLM mm.
    pub fn features(&self, stride: usize) -> Features {
        let mut f = Features::default();
        for z in (0..self.nz).step_by(stride) {
            if self.missing.contains(&(self.n0 + z)) {
                continue;
            }
            let outside = flood_outside(self.w, self.h, |x, y| self.tissue(x, y, z));
            for y in 1..self.h - 1 {
                for x in 1..self.w - 1 {
                    if outside[y * self.w + x] || (x + y) % stride != 0 {
                        continue;
                    }
                    let nb = [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)];
                    let p = self.mm(x as f64, y as f64, z);
                    if nb.iter().any(|&(a, b)| outside[b * self.w + a]) {
                        f.skin.push(p);
                    } else if self.lean(x, y, z)
                        && nb.iter().any(|&(a, b)| {
                            !outside[b * self.w + a] && self.tissue(a, b, z) && !self.lean(a, b, z)
                        })
                    {
                        f.lean.push(p);
                    }
                }
            }
        }
        f
    }
}

/// BT'de kesit içi 3x3 ortalama.
fn ct_smooth(s: &crate::ct::Slab, i: usize, j: usize, k: usize) -> f32 {
    let mut sum = 0.0;
    for dj in 0..3 {
        for di in 0..3 {
            sum += s.at(i + di - 1, j + dj - 1, k) as f32;
        }
    }
    sum / 9.0
}

fn in_fov(p: V3) -> bool {
    use crate::bonehub::{FOV_CENTER_MM, FOV_RADIUS_MM};
    (p[0] - FOV_CENTER_MM[0]).hypot(p[1] - FOV_CENTER_MM[1]) < FOV_RADIUS_MM - FOV_MARGIN_MM
}

/// BT öznitelikleri (LPS mm), `Volume::features` ile aynı tanım: deri (ham > 600'ün dış sınırı) ve yağsız (ham
/// >= 990, <= 1250) vokselin açık dokuya (yağ < 990 ya da kemik > 1250) komşu olduğu yerler. Görüş alanı kenarı atılır.
pub fn ct_features(s: &crate::ct::Slab, k0: usize, k1: usize, stride: usize) -> Features {
    let (w, h) = (s.nx, s.ny);
    let mut f = Features::default();
    let mut v = vec![0f32; w * h];
    for k in (k0.max(s.k0)..k1).step_by(stride) {
        for j in 1..h - 1 {
            for i in 1..w - 1 {
                v[j * w + i] = ct_smooth(s, i, j, k);
            }
        }
        let outside = flood_outside(w, h, |i, j| s.at(i, j, k) as f32 > CT_BODY);
        let lean = |c: f32| (CT_LEAN..=CT_BONE).contains(&c);
        for j in 2..h - 2 {
            for i in 2..w - 2 {
                if outside[j * w + i] || (i + j) % stride != 0 {
                    continue;
                }
                let p = [
                    i as f64 * s.spacing[0],
                    j as f64 * s.spacing[1],
                    k as f64 * s.spacing[2],
                ];
                if !in_fov(p) {
                    continue;
                }
                let nb = [(i - 1, j), (i + 1, j), (i, j - 1), (i, j + 1)];
                if nb.iter().any(|&(a, b)| outside[b * w + a]) {
                    f.skin.push(p);
                } else if lean(v[j * w + i])
                    && nb
                        .iter()
                        .any(|&(a, b)| !outside[b * w + a] && !lean(v[b * w + a]))
                {
                    f.lean.push(p);
                }
            }
        }
    }
    f
}

/// Benzerlik dönüşümünün dosya biçimi (`nlm-register.json` ile aynı alanlar; öteleme mm).
#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
pub struct SimJson {
    pub scale: f64,
    pub rot: [[f64; 3]; 3],
    pub trans: V3,
}

impl SimJson {
    pub fn sim(&self) -> Similarity {
        Similarity {
            scale: self.scale,
            rot: self.rot,
            trans: self.trans,
        }
    }
}

impl From<Similarity> for SimJson {
    fn from(s: Similarity) -> SimJson {
        SimJson {
            scale: s.scale,
            rot: s.rot,
            trans: s.trans,
        }
    }
}

/// Uzuv bölgesi: rijit düzeltme + ağırlık için kemik örnekleri.
#[derive(Serialize, Deserialize, Clone)]
pub struct LimbJson {
    pub name: String,
    pub corr: SimJson,
    /// Bölge kemiklerinin örnekleri, küresel çerçevede (düzeltmeden önce, LPS mm).
    pub anchors: Vec<V3>,
}

/// `nlm-ince.json`.
#[derive(Serialize, Deserialize, Clone)]
pub struct NlmToCtFile {
    /// NLM mm -> LPS mm (`nlm-register.json`).
    pub global: SimJson,
    /// Blok sınırı ve yumuşak geçişin yarı genişliği (n birimi).
    pub block_n: f64,
    pub block_half: f64,
    /// Gövde düzeltmeleri (küresel dönüşümden sonra, LPS mm): sınırın üstü ve altı.
    pub torso_upper: SimJson,
    pub torso_lower: SimJson,
    /// Gövde kemik örnekleri (küresel çerçevede, LPS mm).
    pub torso_anchors: Vec<V3>,
    pub limbs: Vec<LimbJson>,
    /// Ölçüm özeti (bilgi için).
    #[serde(default)]
    pub notes: Vec<String>,
}

/// Kemik örneklerinden uzaklık alanı (kaba ızgara, 26-komşu Dijkstra; yaklaşık Öklid).
struct DistField {
    o: V3,
    n: [usize; 3],
    d: Vec<f32>,
}

impl DistField {
    fn new(anchors: &[V3], lo: V3, hi: V3) -> DistField {
        let c = DIST_CELL_MM;
        let n = [0, 1, 2].map(|i| ((hi[i] - lo[i]) / c).ceil() as usize + 1);
        let idx = |a: [usize; 3]| a[0] + n[0] * (a[1] + n[1] * a[2]);
        let mut d = vec![f32::INFINITY; n[0] * n[1] * n[2]];
        let mut heap = std::collections::BinaryHeap::new();
        let center = |a: [usize; 3]| [0, 1, 2].map(|i| lo[i] + a[i] as f64 * c);
        for p in anchors {
            let a =
                [0, 1, 2].map(|i| (((p[i] - lo[i]) / c).round().max(0.0) as usize).min(n[i] - 1));
            let q = center(a);
            let dd = ((0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f64>()).sqrt() as f32;
            if dd < d[idx(a)] {
                d[idx(a)] = dd;
                heap.push((std::cmp::Reverse(ordered(dd)), a));
            }
        }
        while let Some((std::cmp::Reverse(dk), a)) = heap.pop() {
            let da = f32::from_bits(dk);
            if da > d[idx(a)] || da as f64 > DIST_MAX_MM {
                continue;
            }
            for dz in -1i64..=1 {
                for dy in -1i64..=1 {
                    for dx in -1i64..=1 {
                        let b = [a[0] as i64 + dx, a[1] as i64 + dy, a[2] as i64 + dz];
                        if (0..3).any(|i| b[i] < 0 || b[i] >= n[i] as i64) {
                            continue;
                        }
                        let b = b.map(|x| x as usize);
                        let step = (((dx * dx + dy * dy + dz * dz) as f64).sqrt() * c) as f32;
                        if da + step < d[idx(b)] {
                            d[idx(b)] = da + step;
                            heap.push((std::cmp::Reverse(ordered(da + step)), b));
                        }
                    }
                }
            }
        }
        DistField { o: lo, n, d }
    }

    /// Üç doğrusal ara değer; ızgara dışında kenara kıstırılır.
    fn at(&self, p: V3) -> f64 {
        let c = DIST_CELL_MM;
        let mut base = [0usize; 3];
        let mut t = [0f64; 3];
        for i in 0..3 {
            let u = ((p[i] - self.o[i]) / c).clamp(0.0, (self.n[i] - 1) as f64 - 1e-9);
            base[i] = u.floor() as usize;
            t[i] = u - base[i] as f64;
        }
        let mut s = 0.0;
        for corner in 0..8 {
            let mut w = 1.0;
            let mut a = base;
            for i in 0..3 {
                let bit = (corner >> i) & 1;
                if bit == 1 {
                    a[i] = (a[i] + 1).min(self.n[i] - 1);
                    w *= t[i];
                } else {
                    w *= 1.0 - t[i];
                }
            }
            let v = self.d[a[0] + self.n[0] * (a[1] + self.n[1] * a[2])];
            s += w * (v as f64).min(DIST_MAX_MM);
        }
        s
    }
}

/// f32'nin sıralanabilir biti (yalnız negatif olmayan değerler için).
fn ordered(v: f32) -> u32 {
    v.max(0.0).to_bits()
}

fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `NlmToCt::lattice`: NLM mm -> LPS mm, üç doğrusal ara değerli.
pub struct Lattice {
    n: [usize; 3],
    o: V3,
    cell: V3,
    p: Vec<V3>,
}

impl Lattice {
    pub fn apply(&self, q: V3) -> V3 {
        let u = [0, 1, 2]
            .map(|a| ((q[a] - self.o[a]) / self.cell[a]).clamp(0.0, (self.n[a] - 1) as f64 - 1e-9));
        let c = u.map(|v| v as usize);
        let mut out = [0.0; 3];
        for k in 0..8usize {
            let d = [k & 1, (k >> 1) & 1, (k >> 2) & 1];
            let w: f64 = (0..3)
                .map(|a| {
                    let t = u[a] - c[a] as f64;
                    if d[a] == 1 { t } else { 1.0 - t }
                })
                .product();
            let i = [0, 1, 2].map(|a| (c[a] + d[a]).min(self.n[a] - 1));
            let v = self.p[i[0] + self.n[0] * (i[1] + self.n[1] * i[2])];
            for a in 0..3 {
                out[a] += w * v[a];
            }
        }
        out
    }
}

/// NLM mm -> BT LPS mm, bölgesel düzeltmeli.
pub struct NlmToCt {
    pub file: NlmToCtFile,
    global: Similarity,
    upper: Similarity,
    lower: Similarity,
    limbs: Vec<Similarity>,
    /// 0 gövde, sonra uzuvlar.
    fields: Vec<DistField>,
}

impl NlmToCt {
    pub fn new(file: NlmToCtFile) -> NlmToCt {
        let all = file
            .torso_anchors
            .iter()
            .chain(file.limbs.iter().flat_map(|l| &l.anchors));
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for p in all {
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        if lo[0] > hi[0] {
            (lo, hi) = ([0.0; 3], [1.0; 3]);
        }
        let (lo, hi) = (lo.map(|v| v - 150.0), hi.map(|v| v + 150.0));
        // Bölge başına uzaklık alanı (~50 bölge): birbirinden bağımsız, paralel.
        let anchors: Vec<&Vec<V3>> =
            std::iter::once(&file.torso_anchors).chain(file.limbs.iter().map(|l| &l.anchors)).collect();
        let fields = crate::par::map(&anchors, |a| a.len(), |a| DistField::new(a, lo, hi));
        NlmToCt {
            global: file.global.sim(),
            upper: file.torso_upper.sim(),
            lower: file.torso_lower.sim(),
            limbs: file.limbs.iter().map(|l| l.corr.sim()).collect(),
            fields,
            file,
        }
    }

    /// Yalnız küresel dönüşüm (düzeltmesiz).
    pub fn global_only(global: Similarity) -> NlmToCt {
        let id = SimJson::from(Similarity::IDENTITY);
        NlmToCt::new(NlmToCtFile {
            global: global.into(),
            block_n: BLOCK_N,
            block_half: 8.0,
            torso_upper: id,
            torso_lower: id,
            torso_anchors: Vec::new(),
            limbs: Vec::new(),
            notes: Vec::new(),
        })
    }

    pub fn read(path: &Path) -> Result<NlmToCt> {
        let b = std::fs::read(path).with_context(|| format!("okunamadı: {}", path.display()))?;
        Ok(NlmToCt::new(serde_json::from_slice(&b)?))
    }

    pub fn write(&self, path: &Path) -> Result<()> {
        std::fs::write(path, serde_json::to_vec(&self.file)?)
            .with_context(|| format!("yazılamadı: {}", path.display()))
    }

    pub fn global(&self) -> Similarity {
        self.global
    }

    /// Küresel çerçevedeki noktanın bölge ağırlıkları: 0 gövde, sonra uzuvlar (toplam 1).
    pub fn weights(&self, q0: V3) -> Vec<f64> {
        if self.file.limbs.is_empty() {
            return vec![1.0];
        }
        let mut w: Vec<f64> = self
            .fields
            .iter()
            .map(|f| 1.0 / (f.at(q0) + W_EPS_MM).powi(W_POW))
            .collect();
        let s: f64 = w.iter().sum();
        for x in &mut w {
            *x /= s;
        }
        w
    }

    /// Gövde düzeltmesi: blok sınırında yumuşak geçiş.
    fn torso(&self, n: f64, q0: V3) -> V3 {
        let h = self.file.block_half.max(1e-6);
        let t = smoothstep((n - (self.file.block_n - h)) / (2.0 * h));
        let (a, b) = (self.upper.apply(q0), self.lower.apply(q0));
        [0, 1, 2].map(|i| a[i] + t * (b[i] - a[i]))
    }

    /// NLM mm -> LPS mm.
    pub fn nlm_to_ct(&self, p: V3) -> V3 {
        let q0 = self.global.apply(p);
        let w = self.weights(q0);
        let t = self.torso(p[2], q0);
        let mut out = t.map(|v| v * w[0]);
        for (i, c) in self.limbs.iter().enumerate() {
            let q = c.apply(q0);
            for a in 0..3 {
                out[a] += w[i + 1] * q[a];
            }
        }
        out
    }

    /// NLM voksel ızgarasında `step` vokselde bir hesaplanmış ileri dönüşüm: voksel başına `nlm_to_ct` bölge
    /// sayısıyla (48) ağırlaşıyor, dönüşüm ise pürüzsüz.
    pub fn lattice(&self, grid: [usize; 3], bin: usize, n0: usize, step: usize) -> Lattice {
        let n = grid.map(|g| (g - 1) / step + 2);
        let cell = [PIXEL_MM * bin as f64, PIXEL_MM * bin as f64, 1.0].map(|v| v * step as f64);
        let o = [0.0, 0.0, n0 as f64];
        let mut p = vec![[0.0; 3]; n[0] * n[1] * n[2]];
        let layer = n[0] * n[1];
        let jobs = std::sync::Mutex::new(p.chunks_mut(layer).enumerate().collect::<Vec<_>>());
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| loop {
                    let Some((k, out)) = jobs.lock().unwrap().pop() else {
                        return;
                    };
                    for (i, q) in out.iter_mut().enumerate() {
                        let c = [i % n[0], i / n[0], k];
                        *q = self.nlm_to_ct([0, 1, 2].map(|a| o[a] + c[a] as f64 * cell[a]));
                    }
                });
            }
        });
        Lattice { n, o, cell, p }
    }

    /// LPS mm -> NLM mm (sabit nokta yinelemesi; düzeltmeler küçük).
    pub fn ct_to_nlm(&self, q: V3) -> V3 {
        let inv = self.global.inverse();
        let mut p = inv.apply(q);
        for _ in 0..20 {
            let f = self.nlm_to_ct(p);
            let e = [0, 1, 2].map(|i| q[i] - f[i]);
            if e.iter().map(|v| v * v).sum::<f64>() < 1e-8 {
                break;
            }
            // Doğrusal kısım: R^T / s.
            let d = inv.apply(e);
            let o = inv.apply([0.0; 3]);
            p = [0, 1, 2].map(|i| p[i] + d[i] - o[i]);
        }
        p
    }
}

/// Bölge ince hizalama girdisi (LPS mm kemik örnekleri).
pub struct FineInput<'a> {
    pub global: Similarity,
    /// NLM öznitelikleri, NLM mm.
    pub nlm: &'a Features,
    /// BT öznitelikleri, LPS mm.
    pub ct: &'a Features,
    pub torso_bones: Vec<V3>,
    /// (ad, kemik örnekleri)
    pub limbs: Vec<(String, Vec<V3>)>,
}

/// Bir bölgenin ölçümü: kalıntı (mm) ortanca / %90, düzeltmeden önce ve sonra.
#[derive(Debug, Clone)]
pub struct RegionReport {
    pub name: String,
    pub pairs: usize,
    pub before: [f64; 2],
    pub after: [f64; 2],
    pub angle_deg: f64,
    pub shift_mm: f64,
}

/// İki sınıflı, kırpılmış, rijit ICP (küresel çerçevede). `src` / `dst`: [deri, yağsız]. Sonuç: düzeltme ve
/// 25 mm içindeki eşleşmelerin uzaklıkları (önce, sonra).
fn icp2(src: [&[V3]; 2], dst: [&[V3]; 2]) -> (Similarity, Vec<f64>, Vec<f64>) {
    let grids = dst.map(|d| icp::Grid::new(d.to_vec(), 5.0));
    let residuals = |t: &Similarity| -> Vec<f64> {
        let mut r = Vec::new();
        for c in 0..2 {
            for p in src[c] {
                if let Some((_, d2)) = grids[c].nearest(t.apply(*p), 25.0) {
                    r.push(d2.sqrt());
                }
            }
        }
        r
    };
    let before = residuals(&Similarity::IDENTITY);
    let mut t = Similarity::IDENTITY;
    for (max_dist, iters) in [(25.0, 15), (12.0, 15), (6.0, 15)] {
        for _ in 0..iters {
            let mut pairs: Vec<(V3, V3, f64)> = Vec::new();
            for c in 0..2 {
                for p in src[c] {
                    if let Some((q, d2)) = grids[c].nearest(t.apply(*p), max_dist) {
                        pairs.push((*p, q, d2));
                    }
                }
            }
            if pairs.len() < 50 {
                break;
            }
            pairs.sort_by(|a, b| a.2.total_cmp(&b.2));
            pairs.truncate(pairs.len() * 8 / 10);
            let (a, b): (Vec<V3>, Vec<V3>) = pairs.iter().map(|x| (x.0, x.1)).unzip();
            let next = icp::horn(&a, &b, false);
            let moved = a.iter().map(|p| {
                let (u, v) = (next.apply(*p), t.apply(*p));
                (0..3).map(|i| (u[i] - v[i]).powi(2)).sum::<f64>()
            });
            let change = moved.fold(0.0f64, f64::max).sqrt();
            t = next;
            if change < 0.01 {
                break;
            }
        }
    }
    let after = residuals(&t);
    (t, before, after)
}

fn median_p90(mut v: Vec<f64>) -> [f64; 2] {
    if v.is_empty() {
        return [f64::NAN; 2];
    }
    v.sort_by(f64::total_cmp);
    [v[v.len() / 2], v[v.len() * 9 / 10]]
}

fn subsample(v: Vec<V3>, max: usize) -> Vec<V3> {
    let step = v.len().div_ceil(max).max(1);
    v.into_iter().step_by(step).collect()
}

/// En büyük kabul edilen düzeltme: bundan büyüğü yanlış eşleşme sayılır, düzeltme uygulanmaz.
const MAX_SHIFT_MM: f64 = 40.0;
const MAX_ANGLE_DEG: f64 = 20.0;

/// Bölgesel ince hizalama. Bölgeler: gövde (blok sınırının üstü / altı) ve her uzuv. Noktalar en yüksek ağırlıklı
/// bölgeye verilir (ağırlık > 0,7); her bölge kendi rijit düzeltmesini bulur. Uzuv kemik örnekleri iki turda
/// düzeltmenin tersiyle küresel çerçeveye taşınır (ağırlıklar NLM'deki konuma göre olsun).
pub fn refine(inp: &FineInput) -> (NlmToCt, Vec<RegionReport>) {
    let g = inp.global;
    let ginv = g.inverse();
    let id = SimJson::from(Similarity::IDENTITY);
    let mut file = NlmToCtFile {
        global: g.into(),
        block_n: BLOCK_N,
        block_half: 8.0,
        torso_upper: id,
        torso_lower: id,
        torso_anchors: subsample(inp.torso_bones.clone(), 6000),
        limbs: inp
            .limbs
            .iter()
            .map(|(n, a)| LimbJson {
                name: n.clone(),
                corr: id,
                anchors: subsample(a.clone(), 3000),
            })
            .collect(),
        notes: Vec::new(),
    };
    // NLM noktaları küresel çerçevede, n'leriyle.
    let src: [Vec<(V3, f64)>; 2] = [&inp.nlm.skin, &inp.nlm.lean].map(|v| {
        v.iter()
            .map(|p| (g.apply(*p), p[2]))
            .filter(|x| in_fov(x.0))
            .collect()
    });
    let mut reports = Vec::new();
    for round in 0..2 {
        let m = NlmToCt::new(file.clone());
        // BT noktalarının bölgesi: BT kemik örneklerine göre (düzeltilmiş konum), n küresel tersle.
        let ct_m = {
            let mut f = file.clone();
            f.torso_anchors = subsample(inp.torso_bones.clone(), 6000);
            for (l, (_, a)) in f.limbs.iter_mut().zip(&inp.limbs) {
                l.anchors = subsample(a.clone(), 3000);
            }
            NlmToCt::new(f)
        };
        let region_of = |m: &NlmToCt, q: V3, n: f64| -> Option<usize> {
            let w = m.weights(q);
            let (best, wb) = w
                .iter()
                .enumerate()
                .fold((0, 0.0), |a, (i, &x)| if x > a.1 { (i, x) } else { a });
            if wb < 0.7 {
                return None;
            }
            Some(match best {
                0 if n < BLOCK_N => 0,
                0 => 1,
                i => i + 1,
            })
        };
        let nreg = 2 + file.limbs.len();
        let mut s: Vec<[Vec<V3>; 2]> = vec![[Vec::new(), Vec::new()]; nreg];
        let mut d: Vec<[Vec<V3>; 2]> = vec![[Vec::new(), Vec::new()]; nreg];
        for c in 0..2 {
            for (q, n) in &src[c] {
                if let Some(r) = region_of(&m, *q, *n) {
                    s[r][c].push(*q);
                }
            }
            for p in [&inp.ct.skin, &inp.ct.lean][c] {
                let n = ginv.apply(*p)[2];
                if let Some(r) = region_of(&ct_m, *p, n) {
                    d[r][c].push(*p);
                }
            }
        }
        reports.clear();
        for r in 0..nreg {
            let name = match r {
                0 => "gövde (blok üstü)".to_owned(),
                1 => "gövde (blok altı)".to_owned(),
                i => file.limbs[i - 2].name.clone(),
            };
            let ss = [0, 1].map(|c| subsample(s[r][c].clone(), 40000));
            let (t, before, after) = icp2([&ss[0], &ss[1]], [&d[r][0], &d[r][1]]);
            let shift = {
                let c = ss[1]
                    .iter()
                    .chain(&ss[0])
                    .fold([0.0; 3], |a, p| [a[0] + p[0], a[1] + p[1], a[2] + p[2]]);
                let k = (ss[0].len() + ss[1].len()).max(1) as f64;
                let c = c.map(|v| v / k);
                let q = t.apply(c);
                (0..3).map(|i| (q[i] - c[i]).powi(2)).sum::<f64>().sqrt()
            };
            let ok = shift <= MAX_SHIFT_MM && t.angle_deg() <= MAX_ANGLE_DEG && before.len() > 200;
            let t = if ok { t } else { Similarity::IDENTITY };
            reports.push(RegionReport {
                name: if ok {
                    name
                } else {
                    format!("{name} (reddedildi)")
                },
                pairs: before.len(),
                before: median_p90(before),
                after: if ok { median_p90(after) } else { [f64::NAN; 2] },
                angle_deg: t.angle_deg(),
                shift_mm: if ok { shift } else { 0.0 },
            });
            match r {
                0 => file.torso_upper = t.into(),
                1 => file.torso_lower = t.into(),
                i => file.limbs[i - 2].corr = t.into(),
            }
        }
        // Uzuv kemik örnekleri küresel çerçeveye (NLM'deki yerlerine).
        for (l, (_, a)) in file.limbs.iter_mut().zip(&inp.limbs) {
            let inv = l.corr.sim().inverse();
            l.anchors = subsample(a.iter().map(|p| inv.apply(*p)).collect(), 3000);
        }
        let _ = round;
    }
    file.notes = reports
        .iter()
        .map(|r| {
            format!(
                "{}: {} eşleşme, kalıntı ortanca/%90 {:.1}/{:.1} -> {:.1}/{:.1} mm, dönme {:.1}°, kayma {:.1} mm",
                r.name, r.pairs, r.before[0], r.before[1], r.after[0], r.after[1], r.angle_deg, r.shift_mm
            )
        })
        .collect();
    (NlmToCt::new(file), reports)
}

/// (gövde kemik köşeleri, [(uzuv adı, kemik köşeleri)]), LPS mm.
pub type BoneSets = (Vec<V3>, Vec<(String, Vec<V3>)>);

/// BoneHub kemiklerini (LPS mm köşeler) gövde ve uzuv kümelerine ayırır.
pub fn bone_sets(bh_dir: &Path) -> Result<BoneSets> {
    let bones = crate::bonehub::read_dir(bh_dir)?;
    let mut torso = Vec::new();
    let mut limbs: Vec<(String, Vec<V3>)> =
        ["sol üst kol", "sol ön kol", "sağ üst kol", "sağ ön kol"]
            .iter()
            .map(|n| (n.to_string(), Vec::new()))
            .collect();
    for b in &bones {
        let left = b.name.ends_with("_LEFT");
        let side = if left { 0 } else { 2 };
        let set = if b.name.starts_with("HUMERUS") {
            Some(side)
        } else if b.name.starts_with("RADIUS")
            || b.name.starts_with("ULNA")
            || b.region.starts_with("HAND")
        {
            Some(side + 1)
        } else if b.region.starts_with("FOOT")
            || ["TIBIA", "FIBULA", "PATELLA"]
                .iter()
                .any(|x| b.name.starts_with(x))
        {
            continue;
        } else {
            None
        };
        let pts = b
            .part
            .positions
            .iter()
            .map(|v| crate::ct::raw_to_lps_mm(v.map(f64::from)));
        match set {
            Some(i) => limbs[i].1.extend(pts),
            None => torso.extend(pts),
        }
    }
    Ok((torso, limbs))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flood_marks_only_reachable() {
        // 5x5, ortada 3x3 halka; halkanın içi dışarı sayılmaz.
        let solid = |x: usize, y: usize| {
            (1..=3).contains(&x) && (1..=3).contains(&y) && !(x == 2 && y == 2)
        };
        let o = flood_outside(5, 5, solid);
        assert!(o[0] && !o[2 * 5 + 2] && !o[5 + 1]);
    }

    fn rot_z(a: f64) -> [[f64; 3]; 3] {
        let (s, c) = a.sin_cos();
        [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
    }

    fn dist(a: V3, b: V3) -> f64 {
        (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
    }

    /// Gövde (x ~ 0) ve tek uzuv (x ~ 200 mm) kemik örnekleri; uzuv 5 mm kaymış, 2° dönmüş.
    fn toy() -> NlmToCt {
        let line = |x: f64| -> Vec<V3> { (0..100).map(|i| [x, 0.0, i as f64 * 5.0]).collect() };
        let limb = Similarity {
            scale: 1.0,
            rot: rot_z(2f64.to_radians()),
            trans: [5.0, 0.0, 0.0],
        };
        let global = Similarity {
            scale: 1.01,
            rot: [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]],
            trans: [10.0, 400.0, 1760.0],
        };
        let id = SimJson::from(Similarity::IDENTITY);
        NlmToCt::new(NlmToCtFile {
            global: global.into(),
            block_n: BLOCK_N,
            block_half: 8.0,
            torso_upper: id,
            torso_lower: Similarity {
                trans: [0.0, 3.0, 0.0],
                ..Similarity::IDENTITY
            }
            .into(),
            torso_anchors: line(0.0),
            limbs: vec![LimbJson {
                name: "uzuv".into(),
                corr: limb.into(),
                anchors: line(200.0),
            }],
            notes: Vec::new(),
        })
    }

    #[test]
    fn regional_map_blends_and_inverts() {
        let m = toy();
        let g = m.global();
        // NLM noktası: küresel çerçevede gövde kemiğinin yanında, blok üstünde -> yalnız küresel.
        let at = |q0: V3| g.inverse().apply(q0);
        let p = at([2.0, 0.0, 300.0]);
        assert!(p[2] < BLOCK_N - 8.0);
        assert!(dist(m.nlm_to_ct(p), [2.0, 0.0, 300.0]) < 0.01);
        // Blok altında (n büyük, z küçük) gövde: +3 mm y.
        let p = at([2.0, 0.0, 100.0]);
        assert!(p[2] > BLOCK_N + 8.0);
        assert!(dist(m.nlm_to_ct(p), [2.0, 3.0, 100.0]) < 0.01);
        // Uzuv kemiğinin üstünde: uzuv düzeltmesi.
        let q0 = [200.0, 0.0, 250.0];
        let want = m.file.limbs[0].corr.sim().apply(q0);
        assert!(dist(m.nlm_to_ct(at(q0)), want) < 0.05);
        // Arada ağırlıklar toplamı 1, ikisi de anlamlı; gidiş-dönüş.
        let w = m.weights([100.0, 0.0, 250.0]);
        assert!((w.iter().sum::<f64>() - 1.0).abs() < 1e-9 && w[0] > 0.2 && w[1] > 0.2);
        for q0 in [
            [100.0, 10.0, 250.0],
            [150.0, -20.0, 30.0],
            [50.0, 0.0, 400.0],
        ] {
            let p = at(q0);
            let back = m.ct_to_nlm(m.nlm_to_ct(p));
            assert!(dist(back, p) < 1e-3, "{q0:?}: {back:?} / {p:?}");
        }
        // Dosyaya yaz-oku aynı sonuç.
        let r =
            NlmToCt::new(serde_json::from_slice(&serde_json::to_vec(&m.file).unwrap()).unwrap());
        let p = at([120.0, 5.0, 200.0]);
        assert_eq!(m.nlm_to_ct(p), r.nlm_to_ct(p));
    }

    #[test]
    fn dist_field_is_close_to_euclid() {
        let a = vec![[0.0, 0.0, 0.0]];
        let f = DistField::new(&a, [-100.0; 3], [100.0; 3]);
        for p in [[30.0, 0.0, 0.0], [20.0, 20.0, 20.0], [-50.0, 10.0, 70.0]] {
            let e = dist(p, [0.0; 3]);
            assert!(
                (f.at(p) - e).abs() < 0.12 * e + DIST_CELL_MM,
                "{p:?}: {} / {e}",
                f.at(p)
            );
        }
    }

    #[test]
    fn icp2_recovers_small_rigid_motion() {
        // Deri: elipsoit yüzeyi; yağsız: içte küçük bir elipsoit. Kaynak, hedefin 4 mm / 2° kaydırılmışı.
        let ell = |r: [f64; 3]| -> Vec<V3> {
            let mut v = Vec::new();
            for i in 0..60 {
                for j in 0..30 {
                    let (t, f) = (
                        i as f64 / 60.0 * std::f64::consts::TAU,
                        j as f64 / 29.0 * std::f64::consts::PI,
                    );
                    v.push([
                        r[0] * t.cos() * f.sin(),
                        r[1] * t.sin() * f.sin(),
                        r[2] * f.cos(),
                    ]);
                }
            }
            v
        };
        let dst = [ell([150.0, 100.0, 300.0]), ell([60.0, 40.0, 200.0])];
        let t = Similarity {
            scale: 1.0,
            rot: rot_z(2f64.to_radians()),
            trans: [4.0, -2.0, 3.0],
        };
        let inv = t.inverse();
        let src = [0, 1].map(|c| dst[c].iter().map(|p| inv.apply(*p)).collect::<Vec<_>>());
        let (got, before, after) = icp2([&src[0], &src[1]], [&dst[0], &dst[1]]);
        let mut e = 0.0f64;
        for p in &src[0] {
            e = e.max(dist(got.apply(*p), t.apply(*p)));
        }
        assert!(e < 0.5, "en büyük hata {e} mm");
        assert!(median_p90(after)[0] < median_p90(before)[0]);
    }

    /// Gerçek veriyle: `NLM_OUT=<klasör> cargo test --release -p anatomy-prep -- --ignored nlm --nocapture`.
    #[test]
    #[ignore]
    fn nlm_register_real() {
        let raw = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/raw");
        let t = std::time::Instant::now();
        let v = Volume::read(&raw.join(DIR), 1001, 1909, 4).unwrap();
        println!(
            "okuma {:.1} sn, boş {:?}",
            t.elapsed().as_secs_f32(),
            v.missing
        );
        let a = v.outline(3);
        let b = ct_outline(&raw.join(crate::FEMALE_CT), 800, 1727, 3).unwrap();
        println!("nokta: NLM {} BT {}", a.len(), b.len());
        let r = register(&a, &b);
        let tr = r.transform;
        println!(
            "rms {:.1} mm, ortanca {:.1} mm, ölçek {:.4} (piksel {:.4} mm), dönme {:.2}°, öteleme {:.1?}",
            r.rms * 1000.0,
            r.median * 1000.0,
            tr.scale,
            tr.scale * PIXEL_MM,
            tr.compose(&Similarity { rot: [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]], ..Similarity::IDENTITY }).angle_deg(),
            tr.trans
        );
        if let Ok(dir) = std::env::var("NLM_OUT") {
            overlay(&v, &tr, &raw.join(crate::FEMALE_CT), Path::new(&dir)).unwrap();
        }
    }

    /// İnce hizalama, gerçek veriyle:
    /// `NLM_OUT=<klasör> cargo test --release -p anatomy-prep -- --ignored nlm_fine_real --nocapture`.
    /// Küresel dönüşüm `NLM_GLOBAL` (varsayılan `data/raw/nlm-vhf/derived/nlm-register.json`); sonuç `<NLM_OUT>/nlm-ince.json`.
    #[test]
    #[ignore]
    fn nlm_fine_real() {
        let raw = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/raw"));
        let out = PathBuf::from(std::env::var("NLM_OUT").unwrap());
        let gpath = std::env::var("NLM_GLOBAL")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                Path::new(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../data/raw/nlm-vhf/derived/nlm-register.json"
                ))
                .to_path_buf()
            });
        let global: SimJson = serde_json::from_slice(&std::fs::read(gpath).unwrap()).unwrap();
        let t = std::time::Instant::now();
        let v = Volume::read(&raw.join(DIR), 1001, 1909, 3).unwrap();
        println!(
            "okuma {:.0} sn, boş {:?}",
            t.elapsed().as_secs_f32(),
            v.missing
        );
        let nf = v.features(2);
        let s = crate::ct::read_slab(&raw.join(crate::FEMALE_CT), 790, 1727).unwrap();
        let cf = ct_features(&s, 790, 1727, 2);
        println!(
            "öznitelik: NLM deri {} yağsız {}, BT deri {} yağsız {} ({:.0} sn)",
            nf.skin.len(),
            nf.lean.len(),
            cf.skin.len(),
            cf.lean.len(),
            t.elapsed().as_secs_f32()
        );
        let (torso, limbs) = bone_sets(&raw.join("bonehub-female")).unwrap();
        let (fine, rep) = refine(&FineInput {
            global: global.sim(),
            nlm: &nf,
            ct: &cf,
            torso_bones: torso,
            limbs,
        });
        for n in &fine.file.notes {
            println!("{n}");
        }
        let _ = rep;
        fine.write(&out.join("nlm-ince.json")).unwrap();
        let before = NlmToCt::global_only(global.sim());
        for (tag, m) in [("once", &before), ("sonra", &fine)] {
            for (r, hit, n) in bone_hits(&v, &s, m, &fine) {
                println!(
                    "kemik isabeti {tag} {r}: {hit}/{n} = %{:.1}",
                    100.0 * hit as f64 / n.max(1) as f64
                );
            }
            overlay_map(&v, &|p| m.nlm_to_ct(p), &s, &out, tag).unwrap();
        }
        println!("toplam {:.0} sn", t.elapsed().as_secs_f32());
    }

    /// BT kortikal kemik vokselleri (yumuşatılmış ham > 1300) renkli kesitte açık renkli dokuya (doku ve yağsız
    /// değil) düşüyor mu? Bölge `regions` modelinin ağırlıklarıyla. (bölge, isabet, toplam)
    fn bone_hits(
        v: &Volume,
        s: &crate::ct::Slab,
        m: &NlmToCt,
        regions: &NlmToCt,
    ) -> Vec<(String, usize, usize)> {
        let mut names = vec!["gövde".to_owned()];
        names.extend(regions.file.limbs.iter().map(|l| l.name.clone()));
        let mut acc = vec![(0usize, 0usize); names.len()];
        let px = PIXEL_MM * v.bin as f64;
        for k in (s.k0..s.k0 + s.data.len() / (s.nx * s.ny)).step_by(3) {
            for j in (2..s.ny - 2).step_by(3) {
                for i in (2..s.nx - 2).step_by(3) {
                    if ct_smooth(s, i, j, k) <= 1300.0 {
                        continue;
                    }
                    let q = [
                        i as f64 * s.spacing[0],
                        j as f64 * s.spacing[1],
                        k as f64 * s.spacing[2],
                    ];
                    if !in_fov(q) {
                        continue;
                    }
                    let w = regions.weights(q);
                    let r = w
                        .iter()
                        .enumerate()
                        .fold((0, 0.0), |a, (i, &x)| if x > a.1 { (i, x) } else { a })
                        .0;
                    let p = m.ct_to_nlm(q);
                    let (x, y, z) = (
                        (p[0] / px).round(),
                        (p[1] / px).round(),
                        p[2].round() - v.n0 as f64,
                    );
                    if x < 1.0
                        || y < 1.0
                        || z < 0.0
                        || x >= v.w as f64
                        || y >= v.h as f64
                        || z >= v.nz as f64
                    {
                        continue;
                    }
                    let (x, y, z) = (x as usize, y as usize, z as usize);
                    if v.missing.contains(&(v.n0 + z)) {
                        continue;
                    }
                    acc[r].1 += 1;
                    if v.tissue(x, y, z) && !v.lean(x, y, z) {
                        acc[r].0 += 1;
                    }
                }
            }
        }
        names
            .into_iter()
            .zip(acc)
            .map(|(n, (a, b))| (n, a, b))
            .collect()
    }

    /// Birkaç kesitte BT kemiğini (ham > 1250) yeşil, BT yağ/yağsız sınırını mor boyar. `map`: NLM mm -> LPS mm.
    fn overlay_map(
        v: &Volume,
        map: &dyn Fn(V3) -> V3,
        s: &crate::ct::Slab,
        dir: &Path,
        tag: &str,
    ) -> Result<()> {
        let nk = s.data.len() / (s.nx * s.ny);
        for n in [1100usize, 1300, 1400, 1480, 1510, 1550, 1700, 1850] {
            let z = n - v.n0;
            let mut px = vec![0u8; v.w * v.h * 3];
            for y in 0..v.h {
                for x in 0..v.w {
                    let c = v.at(x, y, z);
                    let p = map(v.mm(x as f64, y as f64, z));
                    let (i, j, k) = (
                        (p[0] / s.spacing[0]).round(),
                        (p[1] / s.spacing[1]).round(),
                        p[2].round(),
                    );
                    let inside = i >= 2.0
                        && j >= 2.0
                        && k >= s.k0 as f64
                        && (i as usize) < s.nx - 2
                        && (j as usize) < s.ny - 2
                        && (k as usize) < s.k0 + nk;
                    let val = if inside {
                        s.at(i as usize, j as usize, k as usize)
                    } else {
                        0
                    };
                    let o = (y * v.w + x) * 3;
                    px[o..o + 3].copy_from_slice(&if val > 1250 { [40, 255, 40] } else { c });
                }
            }
            let f = std::fs::File::create(dir.join(format!("ince-{tag}-{n}.png")))?;
            let mut e = png::Encoder::new(std::io::BufWriter::new(f), v.w as u32, v.h as u32);
            e.set_color(png::ColorType::Rgb);
            e.set_depth(png::BitDepth::Eight);
            e.write_header()?.write_image_data(&px)?;
        }
        Ok(())
    }

    /// Birkaç kesitte BT kemiğini (ham > 1250) NLM görüntüsünün üstüne yeşil boyar.
    fn overlay(v: &Volume, t: &Similarity, ct: &Path, dir: &Path) -> Result<()> {
        let s = crate::ct::read_slab(ct, 0, 1727)?;
        for n in [1100usize, 1250, 1300, 1400, 1550, 1700, 1850] {
            let z = n - v.n0;
            let mut px = vec![0u8; v.w * v.h * 3];
            for y in 0..v.h {
                for x in 0..v.w {
                    let c = v.at(x, y, z);
                    let p = t.apply(v.mm(x as f64, y as f64, z));
                    let (i, j, k) = (
                        (p[0] / s.spacing[0]).round(),
                        (p[1] / s.spacing[1]).round(),
                        p[2].round(),
                    );
                    let bone = i >= 0.0
                        && j >= 0.0
                        && k >= 0.0
                        && (i as usize) < s.nx
                        && (j as usize) < s.ny
                        && (k as usize) < 1727
                        && s.at(i as usize, j as usize, k as usize) > 1250;
                    let o = (y * v.w + x) * 3;
                    px[o..o + 3].copy_from_slice(&if bone { [40, 255, 40] } else { c });
                }
            }
            let f = std::fs::File::create(dir.join(format!("nlm-bt-{n}.png")))?;
            let mut e = png::Encoder::new(std::io::BufWriter::new(f), v.w as u32, v.h as u32);
            e.set_color(png::ColorType::Rgb);
            e.set_depth(png::BitDepth::Eight);
            e.write_header()?.write_image_data(&px)?;
        }
        Ok(())
    }
}
