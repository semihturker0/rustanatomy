//! NLM Visible Human kadın renkli kesitleri (docs/veri-kaynaklari.md 3.7): okuma ve kadının BT'sine hizalama.
//!
//! Dosyalara bakılarak doğrulanan (13 Ara 2026): `PNG_format/<bölge>/avf<n><a|b|c>.png`, 2048 x 1216 RGB;
//! n başın tepesinde 1001, aşağı doğru artar; her n için üç kesit (a, b, c). Arka plan mavi jel, kenarlarda siyah
//! çerçeve, altta Kodak gri ölçek kartı. Görüntü x'i kişinin soluna (LPS +x ile aynı), görüntü y'si öne (LPS -y)
//! doğru artar. NLM'nin belirttiği 0,33 mm piksel / kesit aralığı burada varsayılır; hizalamada ölçek serbest
//! bırakılır ve ölçülür.
//! abdomen `avf1492b`-`avf1497b` arası 16 dosya boş (7 KB); `a` kesitlerinde 1493-1497 boş.

// Henüz hatta bağlı değil (üst gövde kasları, 1. adım: hizalama); yalnız testlerden çağrılıyor.
#![allow(dead_code)]

use crate::icp::{self, IcpOptions, Similarity, V3};
use anyhow::{Context, Result};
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
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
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
