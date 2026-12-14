//! Kadın bedeni: BT (LPS mm) <-> yerleştirilmiş konum (glTF metre, uygulamadaki çerçeve) dönüşümü.
//!
//! Kadın iskeleti BoneHub kemiklerinden; her kemik kendi benzerlik dönüşümüyle (`bonehub::Placed::from_raw`,
//! ham BT çerçevesi -> yerleştirilmiş) taşındı: omurlar disklere, kollar deriye, kafatası beyne... Bu yüzden tek bir
//! dönüşüm yok. Bir noktanın karşılığı, ona en yakın kemiklerin dönüşümlerinin uzaklığa göre ağırlıklı ortalaması
//! (yakın kemik baskın). Ters yön (yerleştirilmiş -> BT) yinelemeyle çözülür.
//!
//! Doğrulama (13 Ara 2026, `frames_real` testi): kemik köşelerinde BT konumu farkı ortanca 0,00 mm, %95 1,67 mm;
//! kas köşelerinde gidiş-dönüş %96,7 nokta 2 mm altında (bkz. `placed_to_ct_checked`).
//!
//! Kapsam: BoneHub'dan gelen kemikler (üst gövde, kollar, baş, omurga, ayaklar). Pelvis ve bacaklar BoneHub'dan
//! alınmadığı için kalça altında dönüşüm en yakın omurdan/ayaktan gelir: orada kullanma.

// Bu dosyanın çoğu NLM kas segmentasyonu (adım 3c) içindir; hatta şimdilik yalnız `new` ve `write` kullanılıyor.
#![allow(dead_code)]

use crate::ct::{lps_mm_to_raw, raw_to_lps_mm};
use crate::icp::{Grid, Similarity, V3};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// Ağırlık: 1 / (d + EPS)^POW. Küçük EPS ve büyük POW: kemiğe yakın noktada o kemik neredeyse tek başına.
const EPS: f64 = 0.005;
const POW: i32 = 4;
/// Komşu arama: en çok bu kadar örnek, bu yarıçapta (metre).
const K: usize = 48;
const RADIUS: f64 = 0.15;

#[derive(Serialize, Deserialize, Clone)]
pub struct BoneTransform {
    /// `BH:<kemik>`
    pub key: String,
    pub scale: f64,
    pub rot: [[f64; 3]; 3],
    pub trans: V3,
}

impl BoneTransform {
    fn similarity(&self) -> Similarity {
        Similarity {
            scale: self.scale,
            rot: self.rot,
            trans: self.trans,
        }
    }
}

/// Diske yazılan biçim (`assets/debug/frames.json`).
#[derive(Serialize, Deserialize)]
pub struct FramesFile {
    pub bones: Vec<BoneTransform>,
    /// (kemik sırası, ham çerçevede nokta, metre)
    pub samples: Vec<(u32, V3)>,
}

pub struct Frames {
    bones: Vec<Similarity>,
    inverse: Vec<Similarity>,
    keys: Vec<String>,
    sample_bone: Vec<u32>,
    raw: Grid,
    placed: Grid,
}

impl Frames {
    /// `samples_per_bone` kadar yüzey noktası (ham çerçeve) kemik başına.
    pub fn new(bones: Vec<(String, Similarity, Vec<V3>)>, samples_per_bone: usize) -> Frames {
        let mut file = FramesFile {
            bones: Vec::new(),
            samples: Vec::new(),
        };
        for (i, (key, t, pts)) in bones.into_iter().enumerate() {
            file.bones.push(BoneTransform {
                key,
                scale: t.scale,
                rot: t.rot,
                trans: t.trans,
            });
            let step = pts.len().div_ceil(samples_per_bone).max(1);
            file.samples
                .extend(pts.into_iter().step_by(step).map(|p| (i as u32, p)));
        }
        Frames::from_file(file)
    }

    pub fn from_file(f: FramesFile) -> Frames {
        let bones: Vec<Similarity> = f.bones.iter().map(|b| b.similarity()).collect();
        let inverse = bones.iter().map(|t| t.inverse()).collect();
        let sample_bone: Vec<u32> = f.samples.iter().map(|s| s.0).collect();
        let raw_pts: Vec<V3> = f.samples.iter().map(|s| s.1).collect();
        let placed_pts: Vec<V3> = f
            .samples
            .iter()
            .map(|(b, p)| bones[*b as usize].apply(*p))
            .collect();
        Frames {
            keys: f.bones.into_iter().map(|b| b.key).collect(),
            bones,
            inverse,
            sample_bone,
            raw: Grid::new(raw_pts, 0.02),
            placed: Grid::new(placed_pts, 0.02),
        }
    }

    pub fn to_file(&self) -> FramesFile {
        FramesFile {
            bones: self
                .keys
                .iter()
                .zip(&self.bones)
                .map(|(k, t)| BoneTransform {
                    key: k.clone(),
                    scale: t.scale,
                    rot: t.rot,
                    trans: t.trans,
                })
                .collect(),
            samples: (0..self.sample_bone.len())
                .map(|i| (self.sample_bone[i], self.raw.point(i)))
                .collect(),
        }
    }

    pub fn write(&self, path: &std::path::Path) -> Result<()> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(path, serde_json::to_vec(&self.to_file())?)
            .with_context(|| format!("yazılamadı: {}", path.display()))
    }

    pub fn read(path: &std::path::Path) -> Result<Frames> {
        let b = std::fs::read(path).with_context(|| format!("okunamadı: {}", path.display()))?;
        Ok(Frames::from_file(serde_json::from_slice(&b)?))
    }

    pub fn bone_keys(&self) -> &[String] {
        &self.keys
    }

    /// Bir noktaya en yakın kemiklerin ağırlıkları (normalize). `grid` ham ya da yerleştirilmiş örnekler.
    fn weights(&self, grid: &Grid, p: V3) -> Vec<(usize, f64)> {
        let mut near = grid.k_nearest(p, K, RADIUS);
        if near.is_empty() {
            near = grid.k_nearest(p, 1, 2.0);
        }
        let mut best: Vec<(usize, f64)> = Vec::new();
        for (i, d2) in near {
            let b = self.sample_bone[i] as usize;
            let d = d2.sqrt();
            match best.iter_mut().find(|x| x.0 == b) {
                Some(x) => x.1 = x.1.min(d),
                None => best.push((b, d)),
            }
        }
        let mut w: Vec<(usize, f64)> = best
            .into_iter()
            .map(|(b, d)| (b, 1.0 / (d + EPS).powi(POW)))
            .collect();
        let s: f64 = w.iter().map(|x| x.1).sum();
        for x in &mut w {
            x.1 /= s;
        }
        w
    }

    /// Ham çerçevedeki bir noktanın kemik ağırlıkları (kemik anahtarı, ağırlık), büyükten küçüğe (teşhis için).
    pub fn raw_weights(&self, p: V3) -> Vec<(&str, f64)> {
        let mut w: Vec<(&str, f64)> =
            self.weights(&self.raw, p).into_iter().map(|(b, w)| (self.keys[b].as_str(), w)).collect();
        w.sort_by(|a, b| b.1.total_cmp(&a.1));
        w
    }

    /// Ham BT çerçevesi (glTF eksenleri, metre) -> yerleştirilmiş.
    pub fn raw_to_placed(&self, p: V3) -> V3 {
        let mut out = [0.0; 3];
        for (b, w) in self.weights(&self.raw, p) {
            let q = self.bones[b].apply(p);
            for i in 0..3 {
                out[i] += w * q[i];
            }
        }
        out
    }

    /// Yerleştirilmiş -> ham BT çerçevesi. Başlangıç: yerleştirilmiş uzayda ağırlıklı ters dönüşüm; sonra
    /// Newton benzeri düzeltme (Jacobian yerine baskın kemiğin ters dönüşümü).
    pub fn placed_to_raw(&self, q: V3) -> V3 {
        let w = self.weights(&self.placed, q);
        let mut p = [0.0; 3];
        for (b, wb) in &w {
            let r = self.inverse[*b].apply(q);
            for i in 0..3 {
                p[i] += wb * r[i];
            }
        }
        // Newton: sayısal Jacobian (merkezi fark), adım küçültmeli (hata artarsa yarıya).
        let err = |p: V3| {
            let f = self.raw_to_placed(p);
            [q[0] - f[0], q[1] - f[1], q[2] - f[2]]
        };
        let norm = |e: V3| e.iter().map(|x| x * x).sum::<f64>();
        let mut e = err(p);
        for _ in 0..30 {
            if norm(e) < 1e-14 {
                break;
            }
            let h = 1e-4;
            let mut j = [[0.0; 3]; 3];
            for c in 0..3 {
                let (mut a, mut b) = (p, p);
                a[c] += h;
                b[c] -= h;
                let (fa, fb) = (self.raw_to_placed(a), self.raw_to_placed(b));
                for r in 0..3 {
                    j[r][c] = (fa[r] - fb[r]) / (2.0 * h);
                }
            }
            let Some(d) = solve3(j, e) else { break };
            let mut step = 1.0;
            loop {
                let cand = [0, 1, 2].map(|i| p[i] + step * d[i]);
                let ec = err(cand);
                if norm(ec) < norm(e) || step < 1e-3 {
                    p = cand;
                    e = ec;
                    break;
                }
                step *= 0.5;
            }
        }
        p
    }

    /// BT LPS mm -> yerleştirilmiş (metre).
    pub fn ct_to_placed(&self, lps_mm: V3) -> V3 {
        self.raw_to_placed(lps_mm_to_raw(lps_mm).map(f64::from))
    }

    /// Yerleştirilmiş (metre) -> BT LPS mm.
    pub fn placed_to_ct(&self, q: V3) -> V3 {
        raw_to_lps_mm(self.placed_to_raw(q))
    }

    /// `placed_to_ct`, ama gidiş-dönüş `tol_mm`'den kötüyse None. Gerçek veride (13 Ara 2026, erkekten uyarlanan
    /// kas köşeleri) %3,3 nokta 2 mm'yi aşıyor: dış oblik alt kısmı, pelvik taban (pelvis BoneHub'dan değil) ve el
    /// içi kasları (parmaklar ayrı ayrı döndürüldü; dönüşüm orada katlanıyor).
    pub fn placed_to_ct_checked(&self, q: V3, tol_mm: f64) -> Option<V3> {
        let raw = self.placed_to_raw(q);
        let back = self.raw_to_placed(raw);
        let e = (0..3).map(|i| (back[i] - q[i]).powi(2)).sum::<f64>().sqrt() * 1000.0;
        (e <= tol_mm).then(|| raw_to_lps_mm(raw))
    }
}

/// 3x3 doğrusal sistem (Cramer); tekilse None.
fn solve3(a: [[f64; 3]; 3], b: V3) -> Option<V3> {
    let det = |m: [[f64; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let d = det(a);
    if d.abs() < 1e-15 {
        return None;
    }
    Some([0, 1, 2].map(|c| {
        let mut m = a;
        for r in 0..3 {
            m[r][c] = b[r];
        }
        det(m) / d
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rot_z(a: f64) -> [[f64; 3]; 3] {
        let (s, c) = a.sin_cos();
        [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
    }

    /// Gerçek önbellekle (`anatomy-prep` bir kez çalışmış olmalı):
    /// `cargo test --release -p anatomy-prep -- --ignored frames_real --nocapture`.
    #[test]
    #[ignore]
    fn frames_real() {
        let d = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/debug");
        let f = Frames::read(&d.join(crate::cache::FRAMES)).unwrap();
        let parts = crate::cache::read_parts(&d.join(crate::cache::PARTS)).unwrap();
        let stats = |name: &str, mut e: Vec<f64>| {
            e.sort_by(f64::total_cmp);
            println!(
                "{name}: {} nokta, ortanca {:.2} mm, %95 {:.2} mm, en kötü {:.2} mm",
                e.len(),
                e[e.len() / 2],
                e[e.len() * 95 / 100],
                e[e.len() - 1]
            );
        };
        // 1) Kemik köşesi: yerleştirilmiş -> BT -> kendi kemiğinin dönüşümüyle geri; kendi dönüşümüyle tutarlılık.
        let mut bone_err = Vec::new();
        for (bi, key) in f.bone_keys().iter().enumerate() {
            let Some(p) = parts.iter().find(|p| &p.key == key) else {
                continue;
            };
            for v in p.positions.iter().step_by(97) {
                let q = v.map(f64::from);
                let own = f.inverse[bi].apply(q);
                let got = f.placed_to_raw(q);
                bone_err.push(
                    (0..3)
                        .map(|i| (own[i] - got[i]).powi(2))
                        .sum::<f64>()
                        .sqrt()
                        * 1000.0,
                );
            }
        }
        stats("kemik köşesi, BT konumu farkı", bone_err);
        // 2) Kas köşesi gidiş-dönüş.
        let mut rt = Vec::new();
        let mut bad: std::collections::BTreeMap<String, usize> = Default::default();
        for p in parts
            .iter()
            .filter(|p| p.key.starts_with("MALE:") && p.system == "muscular")
        {
            for v in p.positions.iter().step_by(211) {
                let q = v.map(f64::from);
                let back = f.ct_to_placed(f.placed_to_ct(q));
                let e = (0..3).map(|i| (back[i] - q[i]).powi(2)).sum::<f64>().sqrt() * 1000.0;
                if e > 2.0 {
                    *bad.entry(p.key.clone()).or_default() += 1;
                }
                rt.push(e);
            }
        }
        stats("kas köşesi gidiş-dönüş", rt);
        println!(
            "2 mm üstü: {} nokta; parçalar: {bad:?}",
            bad.values().sum::<usize>()
        );
    }

    /// İki "kemik": biri yerinde, biri döndürülüp kaydırılmış. Kemik üstünde dönüşüm o kemiğinki;
    /// gidiş-dönüş kimlik.
    #[test]
    fn blend_and_inverse() {
        let line =
            |x0: f64| -> Vec<V3> { (0..50).map(|i| [x0 + i as f64 * 0.002, 0.0, 0.0]).collect() };
        let a = Similarity::IDENTITY;
        let b = Similarity {
            scale: 1.0,
            rot: rot_z(0.3),
            trans: [0.01, 0.02, 0.0],
        };
        let f = Frames::new(
            vec![("BH:A".into(), a, line(0.0)), ("BH:B".into(), b, line(0.2))],
            1000,
        );
        let p = [0.05, 0.0, 0.0];
        let q = f.raw_to_placed(p);
        assert!((0..3).all(|i| (q[i] - p[i]).abs() < 1e-6), "{q:?}");
        let p = [0.25, 0.0, 0.0];
        let q = f.raw_to_placed(p);
        let e = b.apply(p);
        assert!((0..3).all(|i| (q[i] - e[i]).abs() < 1e-5), "{q:?} {e:?}");
        // Arada (ağırlık karışık) gidiş-dönüş.
        for x in [0.12, 0.15, 0.18, 0.21] {
            let p = [x, 0.01, 0.0];
            let back = f.placed_to_raw(f.raw_to_placed(p));
            assert!(
                (0..3).all(|i| (back[i] - p[i]).abs() < 1e-5),
                "{x}: {back:?}"
            );
        }
        // Dosyaya yaz-oku aynı sonucu verir.
        let g = Frames::from_file(
            serde_json::from_slice(&serde_json::to_vec(&f.to_file()).unwrap()).unwrap(),
        );
        let p = [0.15, 0.01, 0.0];
        assert_eq!(f.raw_to_placed(p), g.raw_to_placed(p));
    }
}
