//! BoneHub Visible Human Female tam iskeleti (docs/veri-kaynaklari.md 3.5).
//!
//! `data/raw/bonehub-female/<BÖLGE>/<KEMİK>.stl`, 143 dosya (7 Ara 2026). Dosyalara bakılarak doğrulanan:
//! - binary STL (Rhino), mm; eksenler **LPS** (3D Slicer): +X kişinin solu, +Y arka, +Z yukarı.
//!   (sağ femur x 76-207, sol 268-402; ayak parmakları kalkaneusun önünde, daha küçük y'de.)
//! - Andreassen VHF bacak setiyle aynı BT'den: z aralıkları birebir aynı, x/y yönü ters + sabit öteleme.
//! - Taraf dosya adının sonunda: `_LEFT` / `_RIGHT`; omurga, sternum, kafatası tek.

use crate::icp::{Similarity, V3};
use crate::obj::ObjPart;
use crate::{simplify, stl};
use anyhow::{bail, Context, Result};
use std::path::Path;

pub struct Bone {
    /// Klasör adı, ör. `THORAX`.
    pub region: String,
    /// Dosya adı (uzantısız), ör. `RIB_7_RIGHT`.
    pub name: String,
    /// glTF eksenlerinde (LPS'ten çevrilmiş), weld edilmiş; henüz hizalanmamış.
    pub part: ObjPart,
}

/// BT'nin kestiği kemiğin kadının renkli kesitlerinden tamamlanmış hali: `<dir>-tam/<KEMİK>.stl`.
pub fn complete_path(dir: &Path, name: &str) -> std::path::PathBuf {
    let mut d = dir.as_os_str().to_owned();
    d.push("-tam");
    Path::new(&d).join(format!("{name}.stl"))
}

/// Tüm bölge klasörlerindeki STL'leri okur (sıralı).
pub fn read_dir(dir: &Path) -> Result<Vec<Bone>> {
    let mut out = Vec::new();
    let mut regions: Vec<_> = std::fs::read_dir(dir)
        .with_context(|| format!("açılamadı: {}", dir.display()))?
        .collect::<std::io::Result<_>>()?;
    regions.sort_by_key(|e| e.file_name());
    for r in regions {
        if !r.file_type()?.is_dir() {
            continue;
        }
        let region = r.file_name().to_string_lossy().into_owned();
        let mut files: Vec<_> = std::fs::read_dir(r.path())?.collect::<std::io::Result<_>>()?;
        files.sort_by_key(|e| e.file_name());
        for f in files {
            let file = f.file_name().to_string_lossy().into_owned();
            let Some(name) = file.strip_suffix(".stl") else {
                bail!("beklenmeyen dosya: {region}/{file}");
            };
            // Tamamlanmış kemik varsa onun yerine geçer (aynı çerçeve, LPS mm; 15 Ara 2026).
            let full = complete_path(dir, name);
            let bytes = std::fs::read(if full.exists() { full } else { f.path() })?;
            let mut part = stl::parse(name, &bytes)?;
            stl::reinterpret_as_lps(&mut part);
            (part.positions, part.indices) = simplify::weld(&part.positions, &part.indices);
            out.push(Bone {
                region: region.clone(),
                name: name.to_owned(),
                part,
            });
        }
    }
    if out.is_empty() {
        bail!("{}: STL yok", dir.display());
    }
    Ok(out)
}

impl Bone {
    pub fn is(&self, name: &str) -> bool {
        self.name == name
    }
}

/// Diskli omur seviyeleri, yukarıdan aşağı: (BoneHub adı, HRA disk adındaki seviye).
/// HRA "intervertebral disk of X" = X omurunun **altındaki** disk (C2-C3 için "axis", L6-S1 için "sixth lumbar").
/// C1'in diski yok. VHF kadınında 6 lomber omur var (BoneHub README ve HRA diskleri doğruluyor).
pub const LEVELS: [(&str, &str); 24] = [
    ("VERTEBRA_C2", "axis"),
    ("VERTEBRA_C3", "third cervical vertebra"),
    ("VERTEBRA_C4", "fourth cervical vertebra"),
    ("VERTEBRA_C5", "fifth cervical vertebra"),
    ("VERTEBRA_C6", "sixth cervical vertebra"),
    ("VERTEBRA_C7", "seventh cervical vertebra"),
    ("VERTEBRA_T1", "first thoracic vertebra"),
    ("VERTEBRA_T2", "second thoracic vertebra"),
    ("VERTEBRA_T3", "third thoracic vertebra"),
    ("VERTEBRA_T4", "fourth thoracic vertebra"),
    ("VERTEBRA_T5", "fifth thoracic vertebra"),
    ("VERTEBRA_T6", "sixth thoracic vertebra"),
    ("VERTEBRA_T7", "seventh thoracic vertebra"),
    ("VERTEBRA_T8", "eighth thoracic vertebra"),
    ("VERTEBRA_T9", "ninth thoracic vertebra"),
    ("VERTEBRA_T10", "tenth thoracic vertebra"),
    ("VERTEBRA_T11", "eleventh thoracic vertebra"),
    ("VERTEBRA_T12", "twelfth thoracic vertebra"),
    ("VERTEBRA_L1", "first lumbar vertebra"),
    ("VERTEBRA_L2", "second lumbar vertebra"),
    ("VERTEBRA_L3", "third lumbar vertebra"),
    ("VERTEBRA_L4", "fourth lumbar vertebra"),
    ("VERTEBRA_L5", "fifth lumbar vertebra"),
    ("VERTEBRA_L6", "sixth lumbar vertebra"),
];

/// Kaynak BT'nin dairesel görüş alanı (LPS mm, eksenel düzlemde). BT görüntüsünün kendisinden ölçüldü
/// (`ct/02_Female.nii.gz`, 1150/1230/1300. kesitlerde dolgu sınırına daire uydurma; üçünde aynı, 12 Ara
/// 2026). Dışı BT'de yok: kolu kesen yüzey budur. Yalnız humerus, radius ve ulna (sağ/sol) bu daireye
/// değer (en uzak köşeleri 239,3-239,5 mm); başka hiçbir kemik 8 mm'den fazla yaklaşmaz.
pub const FOV_CENTER_MM: [f64; 2] = [245.45, 239.7];
pub const FOV_RADIUS_MM: f64 = 239.4;

/// Ham (taşınmamış) BoneHub noktası görüş alanının dışında mı (sınırdan `margin_m` metre içeriden
/// başlayarak)? Ham çerçeve: `read_dir`'in glTF eksenleri, x = LPS x / 1000, z = -LPS y / 1000.
pub fn outside_fov(raw: V3, margin_m: f64) -> bool {
    let x = raw[0] * 1000.0 - FOV_CENTER_MM[0];
    let y = -raw[2] * 1000.0 - FOV_CENTER_MM[1];
    x.hypot(y) > FOV_RADIUS_MM - margin_m * 1000.0
}

/// Kaburga kafesi: kürek kemiğinin kaburgalara işaretli uzaklığı (18 Ara 2026, kurek).
///
/// Omuz kuşağı SK eklemi etrafında katı dönünce (aşağıda 5a) kürek kemiği kaburgalara yaklaşıyordu: kadının
/// BT'sinde kürek-kaburga ortancası sol 24 / sağ 26 mm iken yerleşmişte 8 / 12 mm; arada subscapularis ve serratus
/// anterior sığmıyor, yerleştirmede eziliyordu (sol 45 -> 8 cm³). İşaret: kafesin dışında +, içinde −. İç/dış,
/// en yakın kaburga noktasıyla aynı yükseklikteki kafes merkezine (1 cm'lik dilimlerin ağırlık merkezi, yatay)
/// yatay uzaklıkla karşılaştırılarak bulunur.
pub struct RibCage {
    grid: crate::icp::Grid,
    y0: f64,
    centers: Vec<Option<[f64; 2]>>,
}

const CAGE_BIN_M: f64 = 0.01;
/// Bu uzaklıktan (m) ötesi ölçülmez; `signed` en çok bunu döndürür.
pub const CAGE_REACH_M: f64 = 0.08;

impl RibCage {
    /// `pts`: iki yanın kaburgaları (aynı çerçevede).
    pub fn new(pts: Vec<V3>) -> RibCage {
        let y0 = pts.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
        let y1 = pts.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
        let n = ((y1 - y0) / CAGE_BIN_M) as usize + 1;
        let mut acc = vec![[0.0; 3]; n];
        for p in &pts {
            let k = ((p[1] - y0) / CAGE_BIN_M) as usize;
            acc[k] = [acc[k][0] + p[0], acc[k][1] + p[2], acc[k][2] + 1.0];
        }
        let centers = acc
            .iter()
            .map(|a| (a[2] >= 20.0).then(|| [a[0] / a[2], a[1] / a[2]]))
            .collect();
        RibCage { grid: crate::icp::Grid::new(pts, 0.004), y0, centers }
    }

    fn center(&self, y: f64) -> Option<[f64; 2]> {
        let k = ((y - self.y0) / CAGE_BIN_M).max(0.0) as usize;
        // Boş dilimde en yakın dolu dilim.
        (0..self.centers.len())
            .flat_map(|d| [k.checked_sub(d), Some(k + d)])
            .flatten()
            .find_map(|i| self.centers.get(i).copied().flatten())
    }

    /// İşaretli uzaklık (m): kafesin dışında +, içinde −; `CAGE_REACH_M`'den uzaksa `CAGE_REACH_M`.
    pub fn signed(&self, p: V3) -> f64 {
        let Some((q, d2)) = self.grid.nearest(p, CAGE_REACH_M) else {
            return CAGE_REACH_M;
        };
        let d = d2.sqrt();
        match self.center(q[1]) {
            Some(c) if (p[0] - c[0]).hypot(p[2] - c[1]) < (q[0] - c[0]).hypot(q[2] - c[1]) => -d,
            _ => d,
        }
    }
}

/// Aralık özeti: (ortanca mm, 15 mm'den yakın oranı %).
pub fn gap_summary(gaps: &[f64]) -> (f64, f64) {
    let mut g = gaps.to_vec();
    g.sort_by(f64::total_cmp);
    let med = g.get(g.len() / 2).copied().unwrap_or(0.0) * 1000.0;
    let near = g.iter().filter(|d| **d < 0.015).count() as f64 / g.len().max(1) as f64 * 100.0;
    (med, near)
}

/// Kürek-kaburga aralığını koruyan kısıt (`RUSTANATOMY_KUREK_ARALIK`, 18 Ara 2026). Varsayılan KAPALI (öbür
/// işlerin hatları değişmesin; ORTAK 4. tur). Değer = aralık teriminin ağırlığı (`1` önerilen); yok, boş ya da `0` =
/// kapalı.
pub struct KeepGap {
    pub weight: f64,
}

pub fn keep_gap_from_env() -> Option<KeepGap> {
    let w: f64 = std::env::var("RUSTANATOMY_KUREK_ARALIK").ok()?.trim().parse().ok()?;
    (w > 0.0).then_some(KeepGap { weight: w })
}

/// `RUSTANATOMY_CENE=1`: mandibula HRA alt dişlerine ICP yerine BT'deki eklem yerinden konur (28 Ara 2026). ICP'li
/// yerleşimde kondiller eklemden 36-42 mm uzaktaydı ve çene beyne değiyordu. Varsayılan kapalı.
fn jaw_joint_from_env() -> bool {
    std::env::var("RUSTANATOMY_CENE").is_ok_and(|v| v.trim() == "1")
}

/// BT'de ağız açık. Kapanış: kondil orta noktası çevresinde ~9° dönme ve kondillerin ~2,8 mm geri kayması; dişler
/// kapanacak biçimde `data/raw/agiz-oturtma` denemesinde (28 Ara 2026) bulundu. Dönme vektörü (radyan) ve
/// o noktanın kayması (metre); ikisi de `close_jaw`'ın bulduğu orta noktaya göre, nokta kuralı değişirse yeniden hesaplanmalı.
const JAW_CLOSE_ROT: V3 = [-0.15374, 0.00458, 0.03345];
const JAW_CLOSE_SHIFT: V3 = [0.00003, 0.0028, -0.00286];

/// Yerleştirilmiş (sağ x < 0, yukarı +y, ön +z) mandibula noktalarından kapanış hareketi ve kondil orta noktası.
/// Kondil: her yanda arka yarının en üst 9 mm'si.
fn close_jaw(points: &[V3]) -> Option<(Similarity, V3)> {
    let median = |mut v: Vec<f64>| -> Option<f64> {
        v.sort_by(f64::total_cmp);
        v.get(v.len() / 2).copied()
    };
    let mx = median(points.iter().map(|p| p[0]).collect())?;
    let mut mid = [0.0; 3];
    for sign in [-1.0, 1.0] {
        let side: Vec<&V3> = points.iter().filter(|p| (p[0] - mx) * sign > 0.0).collect();
        let mz = median(side.iter().map(|p| p[2]).collect())?;
        let back: Vec<&V3> = side.into_iter().filter(|p| p[2] < mz).collect();
        let top = back.iter().map(|p| p[1]).fold(f64::MIN, f64::max);
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for p in back.iter().filter(|p| p[1] > top - 0.009) {
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        if lo[0] > hi[0] {
            return None;
        }
        for i in 0..3 {
            mid[i] += (lo[i] + hi[i]) / 4.0;
        }
    }
    let angle = JAW_CLOSE_ROT.iter().map(|x| x * x).sum::<f64>().sqrt();
    let rot = crate::arm::rot_axis(JAW_CLOSE_ROT.map(|x| x / angle), angle);
    let mut close = crate::arm::about(mid, rot);
    for i in 0..3 {
        close.trans[i] += JAW_CLOSE_SHIFT[i];
    }
    Some((close, mid))
}

/// Kürek kemiğinin kaburgaya bakan yüzü: BT'de kafese `COSTAL_M`'den yakın noktalar.
const COSTAL_M: f64 = 0.04;

/// Omuz kuşağının yerleşimi (5a): (clavicula dönüşümü, kürek kemiği + kol tabanı dönüşümü, rapor).
pub struct Girdle {
    pub clavicle: Similarity,
    pub scapula: Similarity,
    /// Kolun tabanı (`pose::solve`): humerus başı glenoidde.
    pub arm: Similarity,
    pub report: String,
}

/// Omuz kuşağının SK eklemi etrafında deri içine dönmesi (5a). `thorax`: T2'nin dönüşümü; `cage_raw` ve
/// `cage`: kaburgalar BT'de ve yerleşmiş.
///
/// `keep` yoksa (varsayılan) eski davranış, bayt bayt aynı: clavicula + kürek + humerus başı tek parça döner.
/// `keep` varsa ikinci adım (18 Ara 2026, kurek): SK dönmesi aynen kalır; sonra kürek kemiği tek başına göğüs
/// kafesi üstünde kayar (aşağıda). Gerçekte kürek kemiği göğüs duvarı üstünde kayar ve AK ekleminde clavicula'ya
/// göre döner; tek katı SK dönmesi onu kaburgalara gömüyordu.
#[allow(clippy::too_many_arguments)]
pub fn girdle_rotation(
    field: &crate::arm::SkinField,
    clavicle: &ObjPart,
    scapula: &ObjPart,
    humerus: &ObjPart,
    ulna: &ObjPart,
    thorax: Similarity,
    cage_raw: &RibCage,
    cage: &RibCage,
    keep: Option<&KeepGap>,
    left: bool,
) -> Girdle {
    use crate::icp;
    use crate::vhf::sample;
    let lat = if left { 1.0 } else { -1.0 };
    let cla: Vec<icp::V3> = sample(&[clavicle], 3_000).into_iter().map(|q| thorax.apply(q)).collect();
    let mut by_lat = cla.clone();
    by_lat.sort_by(|a, b| (a[0] * lat).total_cmp(&(b[0] * lat)));
    let k = (by_lat.len() / 20).max(1);
    let mean = |p: &[icp::V3]| p.iter().fold([0.0; 3], |s, q| [0, 1, 2].map(|i| s[i] + q[i] / p.len() as f64));
    let sc = mean(&by_lat[..k]);
    // AK eklemi: clavicula'nın en dış ucu.
    let ac = mean(&by_lat[by_lat.len() - k..]);
    let mut pts = cla;
    let n_cla = pts.len();
    let sca_raw = sample(&[scapula], 4_000);
    let sca: Vec<icp::V3> = sca_raw.iter().map(|q| thorax.apply(*q)).collect();
    pts.extend(sca.iter().copied());
    // Humerus başı: kuşağa en yakın uç (ön koldan uzak), uzunluğun %15'i.
    let hum: Vec<icp::V3> = sample(&[humerus], 6_000).into_iter().map(|q| thorax.apply(q)).collect();
    let fore: Vec<icp::V3> = sample(&[ulna], 500).into_iter().map(|q| thorax.apply(q)).collect();
    let fc = fore.iter().fold([0.0; 3], |s, p| [0, 1, 2].map(|i| s[i] + p[i] / fore.len() as f64));
    let d = |p: &icp::V3| (0..3).map(|i| (p[i] - fc[i]).powi(2)).sum::<f64>().sqrt();
    let far = hum.iter().map(d).fold(0.0, f64::max);
    let near = hum.iter().map(d).fold(f64::INFINITY, f64::min);
    pts.extend(hum.iter().filter(|p| d(p) > far - 0.15 * (far - near)));
    let before = field.outside(&pts);
    let axes = [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]];
    let (r, _, _, ang) = crate::arm::optimize_rotation(field, &pts, sc, &axes, 30.0, 0.004);
    let adj = crate::arm::about(sc, r);
    let after = field.outside(&pts.iter().map(|p| adj.apply(*p)).collect::<Vec<_>>());

    // Kürek kemiğinin BT'deki aralığı (kadının kendisi) ve kaburgaya bakan yüzü.
    let gap_raw: Vec<f64> = sca_raw.iter().map(|q| cage_raw.signed(*q)).collect();
    let costal: Vec<(icp::V3, f64)> = sca
        .iter()
        .zip(&gap_raw)
        .filter(|(_, g)| **g < COSTAL_M)
        .map(|(p, g)| (adj.apply(*p), *g))
        .collect();
    // `t`: SK dönmesinden sonraki konuma uygulanan ek dönüşüm.
    let summary = |t: &dyn Fn(icp::V3) -> icp::V3| -> String {
        let all: Vec<f64> = sca.iter().map(|p| cage.signed(t(adj.apply(*p)))).collect();
        let cos: Vec<f64> = costal.iter().map(|(p, _)| cage.signed(t(*p))).collect();
        let (ma, na) = gap_summary(&all);
        let (mc, _) = gap_summary(&cos);
        let inside = cos.iter().filter(|g| **g < 0.0).count() as f64 / cos.len().max(1) as f64 * 100.0;
        format!("ortanca {ma:.1} mm (kaburgaya bakan yüz {mc:.1}), 15 mm'den yakın %{na:.0}, kafes içinde %{inside:.0}")
    };
    let (ra, rn) = gap_summary(&gap_raw);
    let (rc, _) = gap_summary(&costal.iter().map(|c| c.1).collect::<Vec<_>>());
    let inv = adj.inverse();
    let mut report = format!(
        "SK eklemi etrafında {:.1}° (dikey {:+.1}°, ön-arka {:+.1}°, yan {:+.1}°), deri dışı %{:.1} -> %{:.1}; \
         kürek-kaburga: BT ortanca {ra:.1} mm (kaburgaya bakan yüz {rc:.1}), 15 mm'den yakın %{rn:.0} | T2 ile katı {} | \
         SK dönmesinden sonra {}",
        adj.angle_deg(),
        ang[0],
        ang[1],
        ang[2],
        before * 100.0,
        after * 100.0,
        summary(&|p| inv.apply(p)),
        summary(&|p| p),
    );
    let girdle = adj.compose(&thorax);
    let Some(kg) = keep else {
        report.push_str(" | kısıt kapalı");
        return Girdle { clavicle: girdle, scapula: girdle, arm: girdle, report };
    };

    // Kürek kemiği göğüs kafesi üstünde kayar: küçük bir katı dönüşüm (glenoid çevresinde 3 dönme + 3 öteleme), en
    // küçük kareler. Hedef: kaburgaya bakan yüzün her noktasında aralık = BT'deki aralık. Yumuşak kısıtlar: glenoid
    // humerus başında kalsın (kol tabanı değişmez, `arm` = eski kuşak), AK eklemi clavicula ucunda kalsın, kürek deri
    // içinde kalsın. Önceki deneme (AK-glenoid ekseni etrafında tek dönme, 4. tur kurek-2) iki eklemi sabit tutuyordu
    // ama yalnız "kanatlanma" yönünde oynayabildiği için alt açı arkaya açılıyordu ve sol aralık 5 mm dar kalıyordu.
    let sca1: Vec<icp::V3> = sca.iter().map(|p| adj.apply(*p)).collect();
    let head = mean(&pts[n_cla + sca.len()..].iter().map(|p| adj.apply(*p)).collect::<Vec<_>>());
    let nearest_mean = |to: icp::V3, frac: usize| {
        let mut by_d: Vec<&icp::V3> = sca1.iter().collect();
        by_d.sort_by(|a, b| icp::dist2(**a, to).total_cmp(&icp::dist2(**b, to)));
        let k = (by_d.len() / frac).max(1);
        mean(&by_d[..k].iter().map(|p| **p).collect::<Vec<_>>())
    };
    let glenoid = nearest_mean(head, 50);
    // Akromiyonun AK eklem yüzü: clavicula dış ucuna en yakın kürek noktaları.
    let ac1 = adj.apply(ac);
    let acro = nearest_mean(ac1, 100);
    // İç kenar ve alt açı: kaburgaya bakan yüzün glenoidden en uzak %35'i.
    let far_cut = {
        let mut d: Vec<f64> = costal.iter().map(|(p, _)| icp::dist2(*p, glenoid)).collect();
        d.sort_by(f64::total_cmp);
        d[d.len() * 65 / 100]
    };
    let w_pt: Vec<f64> = costal
        .iter()
        .map(|(p, _)| if icp::dist2(*p, glenoid) >= far_cut { 3.0 } else { 1.0 })
        .collect();
    let skin_pts: Vec<icp::V3> = sca1.iter().copied().step_by(4).collect();
    let make = |x: &[f64; 6]| -> Similarity {
        let r = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
            .iter()
            .zip(&x[..3])
            .fold(Similarity::IDENTITY.rot, |acc, (a, d)| {
                let ra = crate::arm::rot_axis(*a, d.to_radians());
                std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| ra[i][k] * acc[k][j]).sum()))
            });
        let mut t = crate::arm::about(glenoid, r);
        for i in 0..3 {
            t.trans[i] += x[3 + i] / 1000.0;
        }
        t
    };
    const SIG_GAP: f64 = 0.003;
    const SIG_GLEN: f64 = 0.003;
    const SIG_AC: f64 = 0.005;
    const SIG_SKIN: f64 = 0.002;
    let parts = |t: &Similarity| -> [f64; 4] {
        // İç kenar ve alt açı 3 kat ağır: kanatlanmayı (alt açının kafesten ayrılması) önler.
        let gap = costal
            .iter()
            .zip(&w_pt)
            .map(|((p, g0), w)| w * (cage.signed(t.apply(*p)) - g0).powi(2))
            .sum::<f64>()
            / w_pt.iter().sum::<f64>().max(1e-9)
            / (SIG_GAP * SIG_GAP)
            * kg.weight;
        let glen = icp::dist2(t.apply(glenoid), glenoid) / (SIG_GLEN * SIG_GLEN);
        let acj = icp::dist2(t.apply(acro), acro) / (SIG_AC * SIG_AC);
        let skin = field.cost(&skin_pts.iter().map(|p| t.apply(*p)).collect::<Vec<_>>(), 0.004) / (SIG_SKIN * SIG_SKIN);
        [gap, glen, acj, skin]
    };
    let cost = |x: &[f64; 6]| parts(&make(x)).iter().sum::<f64>();
    // Koordinat iniş (derece / mm), adım küçülerek.
    let mut x = [0.0; 6];
    let mut best = cost(&x);
    let c0 = parts(&make(&x));
    let mut step = 4.0;
    while step >= 0.125 {
        let mut improved = true;
        while improved {
            improved = false;
            for k in 0..6 {
                for dir in [-1.0, 1.0] {
                    let mut c = x;
                    c[k] += dir * step;
                    if c[k].abs() > 25.0 {
                        continue;
                    }
                    let v = cost(&c);
                    if v < best - 1e-12 {
                        best = v;
                        x = c;
                        improved = true;
                    }
                }
            }
        }
        step /= 2.0;
    }
    let t2 = make(&x);
    let c1 = parts(&t2);
    let border = |tt: &Similarity| -> String {
        let g: Vec<f64> = costal
            .iter()
            .filter(|(p, _)| icp::dist2(*p, glenoid) >= far_cut)
            .map(|(p, _)| cage.signed(tt.apply(*p)))
            .collect();
        format!("{:.1}", gap_summary(&g).0)
    };
    let border_raw = {
        let g: Vec<f64> = costal.iter().filter(|(p, _)| icp::dist2(*p, glenoid) >= far_cut).map(|c| c.1).collect();
        gap_summary(&g).0
    };
    let out1 = field.outside(&sca1);
    let out2 = field.outside(&sca1.iter().map(|p| t2.apply(*p)).collect::<Vec<_>>());
    report.push_str(&format!(
        " | kafes üstünde kayma: dönme {:+.1}/{:+.1}/{:+.1}° (x/y/z, glenoid çevresinde), öteleme {:+.1}/{:+.1}/{:+.1} mm; \
         glenoid kayması {:.1} mm, AK kayması {:.1} mm, kürek deri dışı %{:.1} -> %{:.1}; iç kenar + alt açı aralığı BT {border_raw:.1} \
         / önce {} / sonra {} mm; yerleşmiş {} | kısıt açık (ağırlık {}; maliyet aralık/glenoid/AK/deri {:.2}/{:.2}/{:.2}/{:.2} \
         -> {:.2}/{:.2}/{:.2}/{:.2})",
        x[0],
        x[1],
        x[2],
        x[3],
        x[4],
        x[5],
        icp::dist2(t2.apply(glenoid), glenoid).sqrt() * 1000.0,
        icp::dist2(t2.apply(acro), acro).sqrt() * 1000.0,
        out1 * 100.0,
        out2 * 100.0,
        border(&Similarity::IDENTITY),
        border(&t2),
        summary(&|p| t2.apply(p)),
        kg.weight,
        c0[0],
        c0[1],
        c0[2],
        c0[3],
        c1[0],
        c1[1],
        c1[2],
        c1[3],
    ));
    Girdle { clavicle: girdle, scapula: t2.compose(&girdle), arm: girdle, report }
}

/// Kadın bedenine giren BoneHub kemiği.
pub struct Placed {
    /// `BH:<dosya adı>`
    pub key: String,
    pub name: String,
    /// Üst yapı grubu anahtarı, ör. `BH:SPINAL_COLUMN`.
    pub group: String,
    pub part: ObjPart,
    /// Ham BoneHub çerçevesinden (BT) yerleştirilmiş konuma dönüşüm. BoneHub dışı parçalarda `None`.
    pub from_raw: Option<Similarity>,
}

/// Bacak kemikleri (Andreassen setinden geliyor) ve pelvis/sakrum (HRA'dan) BoneHub'dan alınmaz.
fn skipped(name: &str) -> bool {
    name.starts_with("HIP_")
        || name == "SACRUM"
        || ["FEMUR_", "TIBIA_", "FIBULA_", "PATELLA_"]
            .iter()
            .any(|p| name.starts_with(p))
}

fn ordinal(n: u32) -> &'static str {
    [
        "", "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth",
        "tenth", "eleventh", "twelfth",
    ]
    .get(n as usize)
    .copied()
    .unwrap_or("?")
}

/// İngilizce görünen ad: "left seventh rib", "fifth lumbar vertebra", "phalanges of left thumb"...
pub fn display_name(name: &str) -> String {
    let (base, side) = if let Some(b) = name.strip_suffix("_LEFT") {
        (b, Some("left"))
    } else if let Some(b) = name.strip_suffix("_RIGHT") {
        (b, Some("right"))
    } else {
        (name, None)
    };
    let side_pre = side.map(|s| format!("{s} ")).unwrap_or_default();
    let num = |s: &str| s.parse::<u32>().unwrap_or(0);
    if let Some(v) = base.strip_prefix("VERTEBRA_") {
        let (region, n) = v.split_at(1);
        return match (region, num(n)) {
            ("C", 1) => "atlas".into(),
            ("C", 2) => "axis".into(),
            ("C", k) => format!("{} cervical vertebra", ordinal(k)),
            ("T", k) => format!("{} thoracic vertebra", ordinal(k)),
            ("L", k) => format!("{} lumbar vertebra", ordinal(k)),
            _ => v.to_lowercase(),
        };
    }
    if let Some(k) = base.strip_prefix("RIB_") {
        return format!("{side_pre}{} rib", ordinal(num(k)));
    }
    if let Some(k) = base.strip_prefix("METACARPAL_") {
        return format!("{side_pre}{} metacarpal", ordinal(num(k)));
    }
    if let Some(k) = base.strip_prefix("METATARSAL_") {
        return format!("{side_pre}{} metatarsal", ordinal(num(k)));
    }
    if let Some(k) = base.strip_prefix("PHALANGE_HAND_") {
        let f = [
            "",
            "thumb",
            "index finger",
            "middle finger",
            "ring finger",
            "little finger",
        ];
        return format!(
            "phalanges of {side_pre}{}",
            f.get(num(k) as usize).unwrap_or(&"?")
        );
    }
    if let Some(k) = base.strip_prefix("PHALANGE_FOOT_") {
        let f = [
            "",
            "great toe",
            "second toe",
            "third toe",
            "fourth toe",
            "little toe",
        ];
        return format!(
            "phalanges of {side_pre}{}",
            f.get(num(k) as usize).unwrap_or(&"?")
        );
    }
    match base {
        "SKULL_CRANIAL_MAXILLA" => "cranium and maxilla".into(),
        "SKULL_MANDIBLE" => "mandible".into(),
        "STERNUM" => "sternum (BoneHub)".into(),
        _ => format!("{side_pre}{}", base.to_lowercase().replace('_', " ")),
    }
}

/// Kemiklerin HRA kadın bedenine yerleşimi (segment başına katı, kullanıcı kararı 7 Ara 2026).
/// `hra(key)`: HRA parçası; `discs`: seviye adı ("axis", "sixth lumbar vertebra"...) -> HRA disk parçası.
/// Baş çapaları (HRA): beyin parçaları, üst ve alt diş sıraları.
pub struct HeadAnchors<'a> {
    pub brain: Vec<&'a ObjPart>,
    pub upper_teeth: &'a ObjPart,
    pub lower_teeth: &'a ObjPart,
}

pub fn place<'a>(
    bones: Vec<Bone>,
    hra: impl Fn(&str) -> Option<&'a ObjPart>,
    disc: impl Fn(&str) -> Option<&'a ObjPart>,
    head: HeadAnchors<'a>,
) -> Result<Vec<Placed>> {
    use crate::icp::{self, IcpOptions, Similarity};
    use crate::vhf::sample;
    let find = |n: &str| -> Result<&ObjPart> {
        bones
            .iter()
            .find(|b| b.is(n))
            .map(|b| &b.part)
            .with_context(|| format!("BoneHub'da yok: {n}"))
    };
    let need = |k: &str| hra(k).with_context(|| format!("HRA'da yok: {k}"));
    let opts = |trim: f64, max_dist: f64| IcpOptions {
        iterations: 200,
        trim,
        with_scale: false,
        max_dist,
        cell: 0.004,
    };
    let mut transforms: std::collections::BTreeMap<String, Similarity> = Default::default();

    // 1. Pelvis: başlangıç çerçevesi.
    let mut hra_pelvis = vec![need("HRA:VH_F_sacrum")?, need("HRA:VH_F_coccyx")?];
    for b in ["pubis", "ilium", "ischium"] {
        for s in ["L", "R"] {
            hra_pelvis.push(need(&format!("HRA:VH_F_{b}_compact_bone_{s}"))?);
        }
    }
    let pelvis = crate::vhf::align(
        &[find("HIP_LEFT")?, find("HIP_RIGHT")?, find("SACRUM")?],
        &hra_pelvis,
    );
    println!("bonehub pelvis: rms {:.2} mm", pelvis.rms * 1000.0);

    // 2. Omurlar, aşağıdan yukarı: çevredeki 4 disk (HRA) -> komşu omurlar (BoneHub); sonra tersi.
    let mut hra_to_bh = pelvis.transform.inverse();
    let mut report = Vec::new();
    for i in (0..LEVELS.len()).rev() {
        let lo = i.saturating_sub(2);
        let hi = (i + 1).min(LEVELS.len() - 1);
        let discs: Vec<&ObjPart> = (lo..=hi)
            .map(|j| disc(LEVELS[j].1).with_context(|| format!("HRA diski yok: {}", LEVELS[j].1)))
            .collect::<Result<_>>()?;
        let mut verts: Vec<&ObjPart> = (lo..=(hi + 1).min(LEVELS.len() - 1))
            .map(|j| find(LEVELS[j].0))
            .collect::<Result<_>>()?;
        if hi + 1 >= LEVELS.len() {
            verts.push(find("SACRUM")?); // L6-S1 diski sakruma dokunur
        }
        let r = icp::icp_from(
            &sample(&discs, 20_000),
            sample(&verts, 100_000),
            opts(0.3, 0.03),
            hra_to_bh,
        );
        hra_to_bh = r.transform;
        transforms.insert(LEVELS[i].0.to_owned(), r.transform.inverse());
        report.push(format!(
            "{} {:.1}",
            LEVELS[i].0.trim_start_matches("VERTEBRA_"),
            r.rms * 1000.0
        ));
    }
    report.reverse();
    println!("bonehub omurlar (disk rms, mm): {}", report.join(", "));
    let t_of = |n: &str| transforms.get(n).copied();
    let c2 = t_of("VERTEBRA_C2").unwrap();

    // 3. Sternum: kendi HRA karşılığına, T4'ün dönüşümünden başlayarak.
    let st_hra = [need("HRA:VH_F_sternum")?, need("HRA:VH_F_manubrium")?];
    let st = icp::icp_from(
        &sample(&[find("STERNUM")?], 30_000),
        sample(&st_hra, 100_000),
        opts(0.1, 0.05),
        t_of("VERTEBRA_T4").unwrap(),
    );
    println!(
        "bonehub sternum: rms {:.2} mm (T4 dönüşümüne göre {:.1}° fark)",
        st.rms * 1000.0,
        st.transform
            .compose(&t_of("VERTEBRA_T4").unwrap().inverse())
            .angle_deg()
    );

    // 4. Baldır (ayaklar için): BoneHub tibia+fibula -> HRA tibia+fibula.
    let mut shank: std::collections::BTreeMap<&str, Similarity> = Default::default();
    for (side, s) in [("LEFT", "L"), ("RIGHT", "R")] {
        let r = icp::icp_from(
            &sample(
                &[
                    find(&format!("TIBIA_{side}"))?,
                    find(&format!("FIBULA_{side}"))?,
                ],
                30_000,
            ),
            sample(
                &[
                    need(&format!("HRA:VH_F_tibia_{s}"))?,
                    need(&format!("HRA:VH_F_fibula_{s}"))?,
                ],
                200_000,
            ),
            opts(0.1, 0.05),
            pelvis.transform,
        );
        println!("bonehub baldır {side}: rms {:.2} mm", r.rms * 1000.0);
        shank.insert(side, r.transform);
    }

    // 4b. Ayaklar: HRA'da ayak kemiği yok; BT'de ayaklar aşağı bükülü, HRA derisinde düz basıyor.
    //     Ayak bileği (talus merkezi) etrafında deri içinde kalacak şekilde döner (arm.rs).
    let skin = need("HRA:VH_F_skin")?;
    let field = crate::arm::SkinField::new(skin);
    let mut foot: std::collections::BTreeMap<&str, Similarity> = Default::default();
    for side in ["LEFT", "RIGHT"] {
        let t = shank[side];
        let parts: Vec<&ObjPart> = bones
            .iter()
            .filter(|b| b.region == format!("FOOT_{side}"))
            .map(|b| &b.part)
            .collect();
        let pts: Vec<icp::V3> = sample(&parts, 4_000)
            .into_iter()
            .map(|q| t.apply(q))
            .collect();
        let talus: Vec<icp::V3> = sample(&[find(&format!("TALUS_{side}"))?], 2_000)
            .into_iter()
            .map(|q| t.apply(q))
            .collect();
        let pivot = talus.iter().fold([0.0; 3], |s, p| {
            [0, 1, 2].map(|i| s[i] + p[i] / talus.len() as f64)
        });
        let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let before = field.outside(&pts);
        let (r, ..) = crate::arm::optimize_rotation(&field, &pts, pivot, &axes, 40.0, 0.004);
        let adj = crate::arm::about(pivot, r);
        let after = field.outside(&pts.iter().map(|p| adj.apply(*p)).collect::<Vec<_>>());
        println!(
            "bonehub ayak {side}: bilekte {:.0}° dönme, deri dışı % {:.0} -> {:.0}",
            adj.angle_deg(),
            before * 100.0,
            after * 100.0
        );
        foot.insert(side, adj.compose(&t));
    }

    // 4c. Baş: C2 yetmiyor (beyin kafatasından, ağız çeneden taşıyordu). HRA üst dişleri ve beynin dış
    //     kabuğu -> BoneHub kafatası (iç yüzey); mandibula alt dişlere. ICP HRA->BoneHub, sonra tersi.
    let (skull_t, mand_t) = {
        let brain_pts = sample(&head.brain, 60_000);
        let c = brain_pts.iter().fold([0.0; 3], |s, p| {
            [0, 1, 2].map(|i| s[i] + p[i] / brain_pts.len() as f64)
        });
        let r = |p: &icp::V3| (0..3).map(|i| (p[i] - c[i]).powi(2)).sum::<f64>();
        let mut radii: Vec<f64> = brain_pts.iter().map(r).collect();
        radii.sort_by(f64::total_cmp);
        let cut = radii[radii.len() * 8 / 10];
        let shell: Vec<icp::V3> = brain_pts.into_iter().filter(|p| r(p) >= cut).collect();
        let mut src = sample(&[head.upper_teeth], 6_000);
        src.extend(shell);
        let s = icp::icp_from(
            &src,
            sample(&[find("SKULL_CRANIAL_MAXILLA")?], 200_000),
            opts(0.3, 0.04),
            c2.inverse(),
        );
        let skull = s.transform.inverse();
        let m = icp::icp_from(
            &sample(&[head.lower_teeth], 6_000),
            sample(&[find("SKULL_MANDIBLE")?], 100_000),
            opts(0.2, 0.03),
            s.transform,
        );
        let mand = if jaw_joint_from_env() {
            let placed: Vec<icp::V3> = find("SKULL_MANDIBLE")?
                .positions
                .iter()
                .map(|p| skull.apply(p.map(f64::from)))
                .collect();
            let (close, mid) = close_jaw(&placed).context("mandibula: kondil bulunamadı")?;
            println!("bonehub çene: BT'deki eklem yerinden {:.1}° kapatıldı (kondil ortası {mid:.3?})", close.angle_deg());
            close.compose(&skull)
        } else {
            m.transform.inverse()
        };
        println!(
            "bonehub baş: kafatası rms {:.2} mm (C2'ye göre {:.1}° fark), mandibula rms {:.2} mm (kafatasına göre {:.1}°)",
            s.rms * 1000.0,
            skull.compose(&c2.inverse()).angle_deg(),
            m.rms * 1000.0,
            mand.compose(&skull.inverse()).angle_deg()
        );
        (skull, mand)
    };

    // 5. Kollar: HRA'da kol kemiği yok; BT'de kollar karın üstünde kıvrık, HRA derisinde yana açık.
    //    Omuz kemeri T2'den başlar (5a), kol eklem eklem döner (5b).
    let thorax = t_of("VERTEBRA_T2").unwrap();
    // Kaburga kafesi BT'de ve yerleşmiş (her kaburga kendi omuruyla): kürek-kaburga aralığı için.
    let (cage_raw, cage) = {
        let (mut raw, mut placed) = (Vec::new(), Vec::new());
        for b in bones.iter().filter(|b| b.name.starts_with("RIB_")) {
            let level = b.name.trim_start_matches("RIB_").split('_').next().unwrap_or("0");
            let t = t_of(&format!("VERTEBRA_T{level}")).with_context(|| format!("{}: omur yok", b.name))?;
            for p in &b.part.positions {
                let q = p.map(f64::from);
                raw.push(q);
                placed.push(t.apply(q));
            }
        }
        (RibCage::new(raw), RibCage::new(placed))
    };
    let keep_gap = keep_gap_from_env();
    let mut arm_t: std::collections::BTreeMap<String, Similarity> = Default::default();
    // Boğumlarından açılan parmakların köşeleri (yerleştirilmiş).
    let mut bent: std::collections::BTreeMap<String, Vec<icp::V3>> = Default::default();
    for side in ["LEFT", "RIGHT"] {
        let get = |n: &str| find(&format!("{n}_{side}"));
        let hand: Vec<(&str, &ObjPart)> = bones
            .iter()
            .filter(|b| b.region == format!("HAND_{side}"))
            .map(|b| (b.name.as_str(), &b.part))
            .collect();
        // 5a. Omuz kuşağı: BT'de kollar karın üstünde, omuzlar öne alınmış; T2 ile katı gidince akromiyon ve
        //     clavicula dış ucu deriden 2-3 cm yukarı-öne taşıyordu (15 Ara 2026, `shoulder_skin_dir`). Clavicula
        //     + scapula + humerus başı sternoklavikular eklem (clavicula iç ucu) etrafında deri içine döner.
        let girdle = {
            let g = girdle_rotation(
                &field,
                get("CLAVICLE")?,
                get("SCAPULA")?,
                get("HUMERUS")?,
                get("ULNA")?,
                thorax,
                &cage_raw,
                &cage,
                keep_gap.as_ref(),
                side == "LEFT",
            );
            println!("bonehub omuz kuşağı {side}: {}", g.report);
            arm_t.insert(format!("CLAVICLE_{side}"), g.clavicle);
            arm_t.insert(format!("SCAPULA_{side}"), g.scapula);
            g.arm
        };
        // 5b. Kol: gerçek eklemlerle (dirsek menteşesi, radiusun ulna etrafında dönmesi, bilek, boğumlar); hedef
        //     derideki parmak uçları (`pose.rs`, 15 Ara 2026).
        let pose = crate::pose::solve(get("HUMERUS")?, get("ULNA")?, get("RADIUS")?, &hand, skin, &field, girdle, side == "LEFT")?;
        println!("bonehub kol {side}: {}", pose.report);
        for (n, t) in [("HUMERUS", pose.upper), ("ULNA", pose.ulna), ("RADIUS", pose.radius)] {
            arm_t.insert(format!("{n}_{side}"), t);
        }
        for (n, _) in &hand {
            arm_t.insert(n.to_string(), pose.hand);
        }
        arm_t.insert(format!("METACARPAL_1_{side}"), pose.thumb_mc);
        for (k, (t, pos)) in pose.fingers.into_iter().enumerate() {
            let n = format!("PHALANGE_HAND_{}_{side}", k + 1);
            arm_t.insert(n.clone(), t);
            bent.insert(n, pos);
        }
    }

    // 6. Yerleştir.
    let mut out = Vec::new();
    for b in bones {
        if skipped(&b.name) {
            continue;
        }
        let side = if b.name.ends_with("_LEFT") {
            "LEFT"
        } else {
            "RIGHT"
        };
        let t = if let Some(t) = t_of(&b.name) {
            t
        } else if b.name == "VERTEBRA_C1" {
            c2
        } else if b.name == "SKULL_MANDIBLE" {
            mand_t
        } else if b.region == "SKULL" {
            skull_t
        } else if let Some(k) = b.name.strip_prefix("RIB_") {
            let level = k.split('_').next().unwrap_or("0");
            t_of(&format!("VERTEBRA_T{level}")).with_context(|| format!("{}: omur yok", b.name))?
        } else if b.name == "STERNUM" {
            st.transform
        } else if b.region.starts_with("FOOT_") {
            foot[side]
        } else if let Some(t) = arm_t.get(&b.name) {
            *t
        } else if b.region.starts_with("UPPER_EXTREMITY_") {
            thorax // klavikula, skapula
        } else {
            bail!("{}: segment kuralı yok", b.name);
        };
        let mut part = b.part;
        if let Some(pos) = bent.get(&b.name) {
            part.positions = pos.iter().map(|p| p.map(|x| x as f32)).collect();
            part.normals.clear();
        } else {
            for v in &mut part.positions {
                *v = t.apply(v.map(f64::from)).map(|x| x as f32);
            }
        }
        let key = format!("BH:{}", b.name);
        part.file_id = b.name.clone();
        part.concept = Some(key.clone());
        out.push(Placed {
            key,
            name: display_name(&b.name),
            group: format!("BH:{}", b.region),
            part,
            from_raw: Some(t),
        });
    }
    Ok(out)
}

/// Grup düğümünün görünen adı.
pub fn group_name(region: &str) -> String {
    match region {
        "SPINAL_COLUMN" => "vertebral column".into(),
        "THORAX" => "bones of thorax".into(),
        "SKULL" => "skull".into(),
        r => r.to_lowercase().replace('_', " "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kapanış katı bir harekettir (~9°), çene ucunu (önde, altta) yukarı kaldırır, kondili birkaç mm oynatır.
    #[test]
    fn jaw_closes_about_condyles() {
        let mut p: Vec<V3> = Vec::new();
        for x in [-0.05, 0.05] {
            for i in 0..=20 {
                let t = i as f64 / 20.0;
                p.push([x, 0.73 - 0.06 * t, -0.05 + 0.01 * t]); // ramus, tepesi kondil
                p.push([x * (1.0 - 0.8 * t), 0.67 - 0.01 * t, -0.04 + 0.08 * t]); // gövde
            }
        }
        let (c, mid) = close_jaw(&p).unwrap();
        assert!((c.angle_deg() - 9.02).abs() < 0.05, "{}", c.angle_deg());
        assert!(mid[0].abs() < 1e-9 && mid[1] > 0.72);
        let chin = [0.0, 0.66, 0.04];
        assert!(c.apply(chin)[1] > chin[1] + 0.01);
        let moved: f64 = (0..3).map(|i| (c.apply(mid)[i] - mid[i]).powi(2)).sum::<f64>().sqrt();
        assert!(moved < 0.005);
    }

    use std::path::Path;

    #[test]
    fn names() {
        assert_eq!(display_name("VERTEBRA_L6"), "sixth lumbar vertebra");
        assert_eq!(display_name("VERTEBRA_C1"), "atlas");
        assert_eq!(display_name("RIB_7_RIGHT"), "right seventh rib");
        assert_eq!(
            display_name("PHALANGE_HAND_1_LEFT"),
            "phalanges of left thumb"
        );
        assert_eq!(display_name("METATARSAL_5_RIGHT"), "right fifth metatarsal");
        assert_eq!(display_name("CLAVICLE_LEFT"), "left clavicle");
        assert!(skipped("FEMUR_LEFT") && skipped("SACRUM") && !skipped("TALUS_LEFT"));
    }

    /// Kürek-kaburga aralığı, gerçek veriyle (18 Ara 2026): omurlar son hattın `frames.json`'ından, deri önbellekten.
    /// Kısıt kapalı ve açık (`RUSTANATOMY_KUREK_ARALIK`, yoksa 1) karşılaştırılır.
    /// `cargo test --release -p anatomy-prep -- --ignored girdle_gap_real --nocapture`
    #[test]
    #[ignore]
    fn girdle_gap_real() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let bones = read_dir(&root.join("data/raw/bonehub-female")).unwrap();
        let parts = crate::cache::read_parts(&root.join("assets/debug/female-parts.bin")).unwrap();
        let s = parts.iter().find(|p| p.key == "HRA:VH_F_skin").unwrap();
        let skin = ObjPart { positions: s.positions.clone(), indices: s.indices.clone(), ..Default::default() };
        let field = crate::arm::SkinField::new(&skin);
        let fr: crate::frames::FramesFile =
            serde_json::from_slice(&std::fs::read(root.join("assets/debug/frames.json")).unwrap()).unwrap();
        let tf = |k: &str| {
            let g = fr.bones.iter().find(|b| b.key == format!("BH:{k}")).unwrap();
            Similarity { scale: g.scale, rot: g.rot, trans: g.trans }
        };
        let (mut raw, mut placed) = (Vec::new(), Vec::new());
        for b in bones.iter().filter(|b| b.name.starts_with("RIB_")) {
            let t = tf(&b.name);
            for p in &b.part.positions {
                raw.push(p.map(f64::from));
                placed.push(t.apply(p.map(f64::from)));
            }
        }
        let (cage_raw, cage) = (RibCage::new(raw), RibCage::new(placed));
        let thorax = tf("VERTEBRA_T2");
        let w: f64 = std::env::var("RUSTANATOMY_KUREK_ARALIK").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
        for side in ["LEFT", "RIGHT"] {
            let get = |n: &str| &bones.iter().find(|b| b.name == format!("{n}_{side}")).unwrap().part;
            let hat = tf(&format!("SCAPULA_{side}"));
            for keep in [None, Some(KeepGap { weight: w })] {
                let g = girdle_rotation(
                    &field, get("CLAVICLE"), get("SCAPULA"), get("HUMERUS"), get("ULNA"),
                    thorax, &cage_raw, &cage, keep.as_ref(), side == "LEFT",
                );
                println!(
                    "{side}: {}; hattaki kuşağa göre clavicula {:.2}°, kürek {:.2}°",
                    g.report,
                    g.clavicle.compose(&hat.inverse()).angle_deg(),
                    g.scapula.compose(&hat.inverse()).angle_deg()
                );
            }
        }
    }

    /// Ham çerçeve: x = LPS x / 1000, z = -LPS y / 1000. Daire merkezi içeride, R + 1 mm dışarıda.
    #[test]
    fn fov_circle_in_raw_frame() {
        let raw = |x_mm: f64, y_mm: f64| [x_mm / 1000.0, 1.2, -y_mm / 1000.0];
        let [cx, cy] = FOV_CENTER_MM;
        assert!(!outside_fov(raw(cx, cy), 0.0));
        assert!(outside_fov(raw(cx + FOV_RADIUS_MM + 1.0, cy), 0.0));
        assert!(outside_fov(raw(cx, cy - FOV_RADIUS_MM - 1.0), 0.0));
        // Sınırın 0,5 mm içi: payla dışarıda, paysız içeride.
        assert!(!outside_fov(raw(cx - FOV_RADIUS_MM + 0.5, cy), 0.0));
        assert!(outside_fov(raw(cx - FOV_RADIUS_MM + 0.5, cy), 0.001));
    }
}
