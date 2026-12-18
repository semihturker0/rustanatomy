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
    forearms: Vec<Forearm>,
    /// Gövde kemikleri (kaburga, omur, sternum): ham çerçevede örnekleri ve kemik başına işaret.
    trunk: Option<Grid>,
    is_trunk: Vec<bool>,
    /// Kol dokusunda hacim koruyan ön kaydırma (`volfield.rs`), ilk `raw_to_placed_tissue` çağrısında kurulur.
    tissue: std::sync::OnceLock<Vec<crate::volfield::VolField>>,
    /// Kol kemiklerinin ağları (yerleştirilmiş çerçeve), hacim alanında kemik içini akışa kapatmak için (`set_bone_meshes`).
    bone_meshes: std::sync::OnceLock<Vec<(String, Vec<[f32; 3]>, Vec<u32>)>>,
}

/// Ön kolun burulması: radius ulnaya göre `angle` kadar `dir` ekseni (ham çerçeve) etrafında dönmüş. Yumuşak doku
/// iki kemiğin yanında kemikle, uzağında dirsekten bileğe doğru artan payla burulur (15 Ara 2026; en yakın kemiğe
/// göre ağırlık 80°'lik supinasyonda kasları yırtıyordu).
///
/// Dirsek geçişi ve gövdeden ayırma da burada (15 Ara 2026, ölçü `forearm_stages`):
/// - Kadın BT'de kolu gövdeye yaslı yatıyor: ön kolun iç yüzü kaburgaya kendi kemiğinden yakın kalabiliyor, kas
///   %67'ye varan kaburga ağırlığıyla gövdeye doğru çekiliyordu. Humerusun alt yarısından aşağıda doku ya kolundur ya
///   gövdenin (`side_of_arm`).
/// - Humerus -> ön kol geçişi dar bir banttaydı (dirsek BT'ye göre 38-52° dönüyor); artık eksenden uzaklıkla
///   genişleyen bir bant, kemik yüzeyinin dibinde yine kemiğin kendi dönüşümü (`humerus_share`).
struct Forearm {
    humerus: usize,
    humerus_pts: Grid,
    /// Dirsek eklemi (ulnanın humerusa en yakın örnekleri) ve oradan yukarı, iki kemiğin açıortayı.
    elbow: V3,
    up: V3,
    /// Humerus boyunca omuz ve dirsek ucu: (birim yön, omuz, dirsek).
    shaft: (V3, f64, f64),
    ulna: usize,
    radius: usize,
    ulna_pts: Grid,
    radius_pts: Grid,
    on_axis: V3,
    dir: V3,
    angle: f64,
    /// Eksen boyunca radiusun dirsek ve bilek ucu.
    span: (f64, f64),
}

impl Forearm {
    fn new(keys: &[String], bones: &[Similarity], samples: &[(u32, V3)], side: &str) -> Option<Forearm> {
        let find = |n: &str| keys.iter().position(|k| *k == format!("BH:{n}_{side}"));
        let (ulna, radius, hum) = (find("ULNA")?, find("RADIUS")?, find("HUMERUS")?);
        let dot = |a: V3, b: V3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let of = |b: usize| -> Vec<V3> { samples.iter().filter(|s| s.0 as usize == b).map(|s| s.1).collect() };
        let (up, rp, hp) = (of(ulna), of(radius), of(hum));
        if up.is_empty() || rp.is_empty() || hp.is_empty() {
            return None;
        }
        // Ham çerçevede ulnaya göre radius: x -> R x + t.
        let m = bones[ulna].inverse().compose(&bones[radius]);
        let angle = m.angle_deg().to_radians();
        if !(0.05..3.0).contains(&angle) {
            return None;
        }
        let r = &m.rot;
        let k = 1.0 / (2.0 * angle.sin());
        let dir = [(r[2][1] - r[1][2]) * k, (r[0][2] - r[2][0]) * k, (r[1][0] - r[0][1]) * k];
        // Eksen üstündeki nokta: t'nin eksene dik kısmından (t⊥ + cot(a/2) n x t⊥) / 2.
        let along = dot(m.trans, dir);
        let tp = [0, 1, 2].map(|i| m.trans[i] - along * dir[i]);
        let c = 1.0 / (angle / 2.0).tan();
        let nx = [
            dir[1] * tp[2] - dir[2] * tp[1],
            dir[2] * tp[0] - dir[0] * tp[2],
            dir[0] * tp[1] - dir[1] * tp[0],
        ];
        let on_axis = [0, 1, 2].map(|i| 0.5 * (tp[i] + c * nx[i]));
        let pr: Vec<f64> = rp.iter().map(|p| dot(*p, dir)).collect();
        let (lo, hi) = pr.iter().fold((f64::MAX, f64::MIN), |m, v| (m.0.min(*v), m.1.max(*v)));
        let hc = hp.iter().map(|p| dot(*p, dir)).sum::<f64>() / hp.len() as f64;
        let span = if (hc - lo).abs() < (hc - hi).abs() { (lo, hi) } else { (hi, lo) };
        let unit = |a: V3, b: V3| {
            let d = [0, 1, 2].map(|i| a[i] - b[i]);
            let n = dot(d, d).sqrt().max(1e-12);
            d.map(|v| v / n)
        };
        let mean = |p: &[V3]| p.iter().fold([0.0; 3], |s, q| [0, 1, 2].map(|i| s[i] + q[i] / p.len() as f64));
        let humerus_pts = Grid::new(hp.clone(), 0.05);
        let mut near: Vec<(f64, V3)> =
            up.iter().map(|p| (humerus_pts.nearest(*p, 1.0).map_or(1.0, |x| x.1), *p)).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let elbow = mean(&near.iter().take(25).map(|x| x.1).collect::<Vec<_>>());
        let lower: Vec<V3> = up.iter().chain(&rp).copied().collect();
        let (a, b) = (unit(mean(&hp), elbow), unit(elbow, mean(&lower)));
        let up_dir = unit([0, 1, 2].map(|i| a[i] + b[i]), [0.0; 3]);
        let sd = unit(mean(&hp), mean(&up));
        let (lo, hi) = hp.iter().map(|p| dot(*p, sd)).fold((f64::MAX, f64::MIN), |m, v| (m.0.min(v), m.1.max(v)));
        Some(Forearm {
            humerus: hum,
            humerus_pts,
            elbow,
            up: up_dir,
            shaft: (sd, hi, lo),
            ulna,
            radius,
            ulna_pts: Grid::new(up, 0.05),
            radius_pts: Grid::new(rp, 0.05),
            on_axis,
            dir,
            angle,
            span,
        })
    }

    /// Kemiğe yumuşak uzaklık: örnekler ~8 mm aralıklı, en yakın örnek yüzeyde basamak yapıyordu.
    fn soft_dist(g: &Grid, p: V3) -> f64 {
        let s: f64 = g.k_nearest(p, 32, 0.12).iter().map(|x| x.1.sqrt().max(1e-5).powi(-3)).sum();
        if s > 0.0 { (0.1 * s).powf(-1.0 / 3.0) } else { 0.3 }
    }

    /// Ulna dönüşümünden önce uygulanacak kısmi dönme (`du`, `dr`: ulna ve radiusa uzaklık).
    fn twist(&self, p: V3, du: f64, dr: f64, soft: f64) -> Similarity {
        let (wu, wr, w0) = (near_weight(du + soft), near_weight(dr + soft), near_weight(0.005 + soft));
        let t = (0..3).map(|i| p[i] * self.dir[i]).sum::<f64>();
        let s = smoothstep((t - self.span.0) / (self.span.1 - self.span.0));
        let f = (wr + w0 * s) / (wu + wr + w0);
        crate::arm::about(self.on_axis, crate::arm::rot_axis(self.dir, self.angle * f))
    }

    /// Kol payının humerusa düşen kısmı (kalanı ön kolun). `dh`: humerusa, `df`: ön kol kemiklerine uzaklık.
    fn humerus_share(&self, p: V3, dh: f64, df: f64, soft: f64) -> f64 {
        let d = [0, 1, 2].map(|i| p[i] - self.elbow[i]);
        let x = (0..3).map(|i| d[i] * self.up[i]).sum::<f64>();
        let off = (0..3).map(|i| (d[i] - x * self.up[i]).powi(2)).sum::<f64>().sqrt();
        let half = 0.04 + off;
        let h0 = smoothstep((x + half) / (2.0 * half));
        let (kh, kf, k0) = (near_weight(dh + soft), near_weight(df + soft), near_weight(0.011 + soft));
        (kh + k0 * h0) / (kh + kf + k0)
    }

    /// (kol bölgesinde mi, kol dokusu mu), ikisi de 0-1. Bölge: humerusun üst %45'inde 0, %65'inden sonra 1; omuzda
    /// iki yan eskisi gibi karışır. Kol dokusu: gövde kemiğine uzaklık / kol kemiğine uzaklık; ön kol kaslarında en az
    /// 0,82, aynı kesitlerdeki gövde kaslarında en çok 0,45 ölçüldü.
    fn side_of_arm(&self, p: V3, trunk: &Grid) -> (f64, f64) {
        let (d, a, b) = self.shaft;
        let t = ((0..3).map(|i| p[i] * d[i]).sum::<f64>() - a) / (b - a);
        let g = smoothstep((t - 0.45) / 0.2);
        if g == 0.0 {
            return (0.0, 0.0);
        }
        let near = |g: &Grid, r: f64| g.nearest(p, r).map(|x| x.1.sqrt());
        let arm = |r: f64| {
            [&self.humerus_pts, &self.ulna_pts, &self.radius_pts]
                .into_iter()
                .filter_map(|g| near(g, r))
                .min_by(f64::total_cmp)
        };
        // Aramalar yalnız oranı değiştirebilecek yarıçapta: uzak komşu aramak pahalı, kas köşesi çok.
        let ratio = if let Some(a) = arm(0.03) {
            near(trunk, 0.8 * a).map_or(1.0, |t| t / a.max(1e-6))
        } else {
            let t = near(trunk, RADIUS);
            match (t, arm(t.map_or(RADIUS, |t| (2.0 * t).min(RADIUS)))) {
                (Some(t), Some(a)) => t / a,
                (_, None) => 0.0,
                (None, Some(_)) => 1.0,
            }
        };
        (g, smoothstep((ratio - 0.5) / 0.3))
    }
}

/// Yumuşak doku yerleştirmesinde burulma/dirsek ağırlıklarının kemiğe uzaklık payı (`raw_to_placed_soft`). Deneme:
/// `HACIM_YUMUSAK_MM`.
fn tissue_soft() -> f64 {
    std::env::var("HACIM_YUMUSAK_MM").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0) / 1000.0
}

fn near_weight(d: f64) -> f64 {
    1.0 / (d + 0.001).powi(2)
}

fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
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
        let keys: Vec<String> = f.bones.into_iter().map(|b| b.key).collect();
        let forearms = ["LEFT", "RIGHT"]
            .iter()
            .filter_map(|s| Forearm::new(&keys, &bones, &f.samples, s))
            .collect();
        let is_trunk: Vec<bool> =
            keys.iter().map(|k| ["RIB_", "VERTEBRA_", "STERNUM"].iter().any(|b| k.contains(b))).collect();
        let tp: Vec<V3> = f.samples.iter().filter(|s| is_trunk[s.0 as usize]).map(|s| s.1).collect();
        Frames {
            forearms,
            trunk: (!tp.is_empty()).then(|| Grid::new(tp, 0.04)),
            is_trunk,
            keys,
            bones,
            inverse,
            sample_bone,
            raw: Grid::new(raw_pts, 0.02),
            placed: Grid::new(placed_pts, 0.02),
            tissue: std::sync::OnceLock::new(),
            bone_meshes: std::sync::OnceLock::new(),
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

    /// `weights` (ham çerçeve), ama kolun alt yarısı düzeyinde kol dokusu gövde kemiklerinden, gövde dokusu kol
    /// kemiklerinden ağırlık almaz.
    fn split_weights(&self, p: V3) -> Vec<(usize, f64)> {
        let mut w = self.weights(&self.raw, p);
        let Some(trunk) = &self.trunk else { return w };
        for f in &self.forearms {
            let (g, a) = f.side_of_arm(p, trunk);
            if g == 0.0 {
                continue;
            }
            let own = [(f.humerus, &f.humerus_pts), (f.ulna, &f.ulna_pts), (f.radius, &f.radius_pts)];
            let side = if self.keys[f.ulna].ends_with("_LEFT") { "_LEFT" } else { "_RIGHT" };
            for x in &mut w {
                if self.is_trunk[x.0] {
                    x.1 *= 1.0 - g * a;
                } else if own.iter().any(|o| o.0 == x.0) || (self.is_hand(x.0) && self.keys[x.0].ends_with(side)) {
                    x.1 *= 1.0 - g * (1.0 - a);
                }
            }
            // En yakın 48 örneğin hepsi kaburgaysa kolun kemikleri listede yoktur.
            if a > 0.0 && !w.iter().any(|x| own.iter().any(|o| o.0 == x.0)) && w.iter().any(|x| self.is_trunk[x.0]) {
                // `weights` toplamı 1'e indirir: yeni ağırlık, listedeki en yakın gövde kemiğine göre.
                let dt = trunk.nearest(p, RADIUS).map_or(RADIUS, |x| x.1.sqrt()) + EPS;
                for (b, grid) in own {
                    if let Some((_, d2)) = grid.nearest(p, RADIUS) {
                        w.push((b, g * a * (dt / (d2.sqrt() + EPS)).powi(POW)));
                    }
                }
            }
            let s: f64 = w.iter().map(|x| x.1).sum();
            if s <= 0.0 {
                return self.weights(&self.raw, p);
            }
            for x in &mut w {
                x.1 /= s;
            }
        }
        w.retain(|x| x.1 > 0.0);
        w
    }

    fn is_hand(&self, b: usize) -> bool {
        ["METACARPAL", "PHALANGE_HAND", "CAPITATE", "HAMATE", "LUNATE", "PISIFORM", "SCAPHOID", "TRAPEZ", "TRIQUETRUM"]
            .iter()
            .any(|k| self.keys[b].contains(k))
    }

    /// Ham çerçevedeki bir noktanın kemik ağırlıkları (kemik anahtarı, ağırlık), büyükten küçüğe (teşhis için).
    pub fn raw_weights(&self, p: V3) -> Vec<(&str, f64)> {
        let mut w: Vec<(&str, f64)> =
            self.split_weights(p).into_iter().map(|(b, w)| (self.keys[b].as_str(), w)).collect();
        w.sort_by(|a, b| b.1.total_cmp(&a.1));
        w
    }

    /// Ham BT çerçevesi (glTF eksenleri, metre) -> yerleştirilmiş.
    pub fn raw_to_placed(&self, p: V3) -> V3 {
        self.raw_to_placed_soft(p, 0.0)
    }

    /// `raw_to_placed`, burulma ve dirsek geçişinde kemiğe uzaklıklar `soft` kadar büyütülmüş: kemiğe yakın dokuda geçiş
    /// birkaç mm'lik katmanda değil daha geniş bir bantta olur (yumuşak doku için, `raw_to_placed_tissue`; 18 Ara).
    fn raw_to_placed_soft(&self, p: V3, soft: f64) -> V3 {
        // Çift kuaterniyon: radius ulnaya göre ~80° dönüyor (supinasyon), doğrusal karışım arada hacmi çökertirdi.
        let w = self.split_weights(p);
        for f in &self.forearms {
            let arm = |b: usize| b == f.humerus || b == f.ulna || b == f.radius;
            let wa: f64 = w.iter().filter(|x| arm(x.0)).map(|x| x.1).sum();
            if wa > 0.0 {
                // Ön kol tek kemik gibi: ulna dönüşümü, önünde kısmi burulma.
                let [dh, du, dr] =
                    [&f.humerus_pts, &f.ulna_pts, &f.radius_pts].map(|g| Forearm::soft_dist(g, p));
                let h = f.humerus_share(p, dh, du.min(dr), soft);
                let mut ts = vec![self.bones[f.ulna].compose(&f.twist(p, du, dr, soft)), self.bones[f.humerus]];
                let mut ws = vec![(0, wa * (1.0 - h)), (1, wa * h)];
                for (b, v) in w.iter().filter(|x| !arm(x.0)) {
                    ws.push((ts.len(), *v));
                    ts.push(self.bones[*b]);
                }
                return crate::adapt::dq_blend(&ts, &ws, p);
            }
        }
        crate::adapt::dq_blend(&self.bones, &w, p)
    }

    /// Bir noktadaki kemik ölçeği (ağırlıklı ortalama); hacim koruma (`relax.rs`) hedefi için.
    pub fn scale_at(&self, p: V3) -> f64 {
        self.split_weights(p).iter().map(|(b, w)| w * self.bones[*b].scale).sum()
    }

    /// Kol bölgesi hacim alanları (iki kol). Varsayılan kapalı; `RUSTANATOMY_HACIM_ALANI=1` ile açılır.
    fn tissue_fields(&self) -> &[crate::volfield::VolField] {
        self.tissue.get_or_init(|| {
            // Varsayılan kapalı (18 Ara, koordinatör kararı): `RUSTANATOMY_HACIM_ALANI=1` (ya da `omuz`) ile açılır.
            let mode = std::env::var("RUSTANATOMY_HACIM_ALANI").unwrap_or_default();
            if mode.is_empty() || mode == "0" {
                return Vec::new();
            }
            // Deneme: `omuz` kürek ve köprücük kemiğini de katar.
            let names: &[&str] =
                if mode == "omuz" { &["HUMERUS", "ULNA", "RADIUS", "SCAPULA", "CLAVICLE"] } else { &["HUMERUS", "ULNA", "RADIUS"] };
            let t0 = std::time::Instant::now();
            ["LEFT", "RIGHT"]
                .iter()
                .map(|side| {
                    let bones: Vec<usize> = (0..self.keys.len())
                        .filter(|b| {
                            names
                                .iter()
                                .any(|k| self.keys[*b] == format!("BH:{k}_{side}"))
                        })
                        .collect();
                    let pts: Vec<V3> = (0..self.sample_bone.len())
                        .filter(|i| bones.contains(&(self.sample_bone[*i] as usize)))
                        .map(|i| self.raw.point(i))
                        .collect();
                    let elbow = self.forearms.iter().find(|f| self.keys[f.ulna].ends_with(side)).map(|f| f.elbow);
                    // Kemik ağları ham çerçeveye (kendi ters dönüşümüyle).
                    let meshes: Vec<(Vec<V3>, Vec<u32>)> = self
                        .bone_meshes
                        .get()
                        .into_iter()
                        .flatten()
                        .filter_map(|(k, p, i)| {
                            let b = self.keys.iter().position(|x| x == k)?;
                            // Dirsekte akışa kapatılan: ulna ve humerus (olecranon, epikondiller). Radius kapatılınca çevresini
                            // saran supinator gerilip reddediliyordu (18 Ara); radiusta teğet kısıt yeter.
                            (bones.contains(&b) && !k.starts_with("BH:RADIUS")).then(|| {
                                (p.iter().map(|q| self.inverse[b].apply(q.map(f64::from))).collect(), i.clone())
                            })
                        })
                        .collect();
                    let (f, r) =
                        crate::volfield::VolField::build(&pts, &meshes, elbow, &|p| self.raw_to_placed_soft(p, tissue_soft()), &|p| self.scale_at(p));
                    println!(
                        "hacim alanı {side} ({} kemik ağı): {} düğüm, |ln hacim oranı| ortanca {:.3} %95 {:.3} -> {:.3} / {:.3}, en büyük kayma {:.1} mm ({:.1} sn)",
                        meshes.len(),
                        r.nodes,
                        r.before.0,
                        r.before.1,
                        r.after.0,
                        r.after.1,
                        r.max_shift_mm,
                        t0.elapsed().as_secs_f32()
                    );
                    f
                })
                .collect()
        })
    }

    /// Hacim alanının kemik içini bilmesi için kol kemiklerinin ağları (yerleştirilmiş). Alan kurulmadan önce çağrılmalı;
    /// ikinci çağrı yok sayılır.
    pub fn set_bone_meshes(&self, meshes: Vec<(String, Vec<[f32; 3]>, Vec<u32>)>) {
        let _ = self.bone_meshes.set(meshes);
    }

    /// Yumuşak doku (kas) için `raw_to_placed`: kol bölgesinde önce hacim koruyan ön kaydırma (`volfield.rs`).
    pub fn raw_to_placed_tissue(&self, p: V3) -> V3 {
        let d = self.tissue_fields().iter().find(|f| f.contains(p)).map_or([0.0; 3], |f| f.shift(p));
        self.raw_to_placed_soft([0, 1, 2].map(|a| p[a] + d[a]), tissue_soft())
    }

    /// BT LPS mm -> yerleştirilmiş, yumuşak doku (`raw_to_placed_tissue`).
    pub fn ct_to_placed_tissue(&self, lps_mm: V3) -> V3 {
        self.raw_to_placed_tissue(lps_mm_to_raw(lps_mm).map(f64::from))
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

    /// Dirsek teşhisi (15 Ara 2026): doğrudan kas yüzeyleri (`RUSTANATOMY_NLM_DIR`/nlm-yuzey) üç aşamada: BT uzayı
    /// (NLM hizalaması), yerleştirilmiş (`ct_to_placed`), deri içine çekilmiş. Üçü de `cache::write_parts` biçiminde
    /// `DIRSEK_CIKTI` klasörüne (bt.bin, yer.bin, cek.bin) yazılır; ölçü ve çizim oradan.
    /// `cargo test --release -p anatomy-prep -- --ignored forearm_stages --nocapture`.
    #[test]
    #[ignore]
    fn forearm_stages() {
        let d = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/debug");
        let nlm = std::path::PathBuf::from(std::env::var("RUSTANATOMY_NLM_DIR").unwrap());
        let out = std::path::PathBuf::from(std::env::var("DIRSEK_CIKTI").unwrap());
        let f = Frames::read(&d.join(crate::cache::FRAMES)).unwrap();
        let map = crate::nlm::NlmToCt::read(&nlm.join("nlm-ince.json")).unwrap();
        let parts = crate::cache::read_parts(&d.join(crate::cache::PARTS)).unwrap();
        let skin = parts.iter().find(|p| p.key == "HRA:VH_F_skin").unwrap();
        let field = crate::arm::SkinField::new(&crate::obj::ObjPart {
            positions: skin.positions.clone(),
            indices: skin.indices.clone(),
            ..Default::default()
        });
        // `DIRSEK_ALAN=1`: yumuşak doku hacim alanıyla (`raw_to_placed_tissue`, 18 Ara).
        let tissue = std::env::var("DIRSEK_ALAN").is_ok();
        if tissue {
            f.set_bone_meshes(
                parts
                    .iter()
                    .filter(|p| ["HUMERUS", "ULNA", "RADIUS"].iter().any(|b| p.key.starts_with(&format!("BH:{b}_"))))
                    .map(|p| (p.key.clone(), p.positions.clone(), p.indices.clone()))
                    .collect(),
            );
        }
        let mut files: Vec<_> = std::fs::read_dir(nlm.join("nlm-yuzey")).unwrap().map(|e| e.unwrap().path()).collect();
        files.sort();
        type M = (String, Vec<[f32; 3]>, Vec<u32>);
        let mut st: [Vec<M>; 3] = Default::default();
        // Kemikler: BT'de kendi ters dönüşümüyle, yerleştirilmişte önbellekten.
        for (b, key) in f.keys.iter().enumerate() {
            if !["HUMERUS", "ULNA", "RADIUS"].iter().any(|k| key.starts_with(&format!("BH:{k}_"))) {
                continue;
            }
            let Some(p) = parts.iter().find(|p| p.key == *key) else { continue };
            let bt = p.positions.iter().map(|v| f.inverse[b].apply(v.map(f64::from)).map(|x| x as f32)).collect();
            st[0].push((key.clone(), bt, p.indices.clone()));
            for s in &mut st[1..] {
                s.push((key.clone(), p.positions.clone(), p.indices.clone()));
            }
        }
        let jobs = std::sync::Mutex::new(files.into_iter());
        let res = std::sync::Mutex::new(Vec::new());
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| loop {
                    let Some(p) = jobs.lock().unwrap().next() else { return };
                    let name = p.file_stem().unwrap().to_string_lossy().into_owned();
                    let raw = crate::stl::parse(&name, &std::fs::read(&p).unwrap()).unwrap();
                    let (pos, idx) = crate::simplify::weld(&raw.positions, &raw.indices);
                    let (pos, idx) =
                        if idx.len() / 3 > 20_000 { crate::simplify::simplify(&pos, &idx, 20_000) } else { (pos, idx) };
                    let bt: Vec<[f32; 3]> = pos
                        .iter()
                        .map(|p| {
                            let q = [-p[0], p[2], p[1]].map(|v| f64::from(v) * 1000.0);
                            lps_mm_to_raw(map.nlm_to_ct(q))
                        })
                        .collect();
                    let yer: Vec<[f32; 3]> = bt
                        .iter()
                        .map(|p| {
                            let p = p.map(f64::from);
                            if tissue { f.raw_to_placed_tissue(p) } else { f.raw_to_placed(p) }.map(|x| x as f32)
                        })
                        .collect();
                    let mut cek = yer.clone();
                    field.pull_inside(&mut cek, &idx, 0.001, 0.05, 15);
                    res.lock().unwrap().push((name, [bt, yer, cek], idx));
                });
            }
        });
        let mut res = res.into_inner().unwrap();
        res.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, ps, idx) in res {
            for (s, p) in st.iter_mut().zip(ps) {
                s.push((name.clone(), p, idx.clone()));
            }
        }
        std::fs::create_dir_all(&out).unwrap();
        for (s, n) in st.iter().zip(["bt.bin", "yer.bin", "cek.bin"]) {
            crate::cache::write_parts(
                &out.join(n),
                s.iter().map(|(k, p, i)| (k.as_str(), "", p.as_slice(), i.as_slice())),
            )
            .unwrap();
        }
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

    /// Radius 80° dönmüş ön kol: kemik noktaları kendi dönüşümünde, aradaki doku sürekli (yırtılma yok).
    #[test]
    fn forearm_twist_is_gradual() {
        let line = |x: f64, z: f64| -> Vec<V3> { (0..120).map(|i| [x, -0.002 * i as f64, z]).collect() };
        let turn = crate::arm::about([0.0; 3], crate::arm::rot_axis([0.0, 1.0, 0.0], 80f64.to_radians()));
        let hum: Vec<V3> = (0..100).map(|i| [0.0, 0.02 + 0.002 * i as f64, 0.0]).collect();
        let (u, r) = (line(-0.015, 0.0), line(0.015, 0.0));
        let f = Frames::new(
            vec![
                ("BH:HUMERUS_LEFT".into(), Similarity::IDENTITY, hum),
                ("BH:ULNA_LEFT".into(), Similarity::IDENTITY, u.clone()),
                ("BH:RADIUS_LEFT".into(), turn, r.clone()),
            ],
            1000,
        );
        let dist = |a: V3, b: V3| crate::icp::dist2(a, b).sqrt();
        for i in [40, 80, 110] {
            assert!(dist(f.raw_to_placed(u[i]), u[i]) < 0.002);
            assert!(dist(f.raw_to_placed(r[i]), turn.apply(r[i])) < 0.002);
        }
        // 1 mm'lik adımlar: yan yana noktalar en çok 5 kat açılır.
        for (y, z) in [(-0.06, 0.02), (-0.12, 0.02), (-0.2, 0.03)] {
            let p: Vec<V3> = (-40..=40).map(|i| f.raw_to_placed([i as f64 * 0.001, y, z])).collect();
            let m = p.windows(2).map(|w| dist(w[0], w[1])).fold(0.0, f64::max);
            assert!(m < 0.005, "y {y}: {:.1} mm", m * 1000.0);
        }
    }
}
