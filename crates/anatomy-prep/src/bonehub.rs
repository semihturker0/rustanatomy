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
        let mand = m.transform.inverse();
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
    //    Omuz kemeri göğüsle (T2) gider; humerus / ön kol / el deri eksenlerine döndürülür (arm.rs).
    let thorax = t_of("VERTEBRA_T2").unwrap();
    let mut arm_t: std::collections::BTreeMap<String, Similarity> = Default::default();
    for side in ["LEFT", "RIGHT"] {
        let get = |n: &str| find(&format!("{n}_{side}"));
        let hand: Vec<&ObjPart> = bones
            .iter()
            .filter(|b| b.region == format!("HAND_{side}"))
            .map(|b| &b.part)
            .collect();
        // 5a. Omuz kuşağı: BT'de kollar karın üstünde, omuzlar öne alınmış; T2 ile katı gidince akromiyon ve
        //     clavicula dış ucu deriden 2-3 cm yukarı-öne taşıyordu (15 Ara 2026, `shoulder_skin_dir`). Clavicula
        //     + scapula + humerus başı sternoklavikular eklem (clavicula iç ucu) etrafında deri içine döner.
        let girdle = {
            let lat = if side == "LEFT" { 1.0 } else { -1.0 };
            let cla: Vec<icp::V3> =
                sample(&[get("CLAVICLE")?], 3_000).into_iter().map(|q| thorax.apply(q)).collect();
            let mut by_lat = cla.clone();
            by_lat.sort_by(|a, b| (a[0] * lat).total_cmp(&(b[0] * lat)));
            let k = (by_lat.len() / 20).max(1);
            let sc = by_lat[..k]
                .iter()
                .fold([0.0; 3], |s, p| [0, 1, 2].map(|i| s[i] + p[i] / k as f64));
            let mut pts = cla;
            pts.extend(sample(&[get("SCAPULA")?], 4_000).into_iter().map(|q| thorax.apply(q)));
            // Humerus başı: kuşağa en yakın uç (ön koldan uzak), uzunluğun %15'i.
            let hum: Vec<icp::V3> =
                sample(&[get("HUMERUS")?], 6_000).into_iter().map(|q| thorax.apply(q)).collect();
            let fore: Vec<icp::V3> = sample(&[get("ULNA")?], 500).into_iter().map(|q| thorax.apply(q)).collect();
            let fc = fore.iter().fold([0.0; 3], |s, p| [0, 1, 2].map(|i| s[i] + p[i] / fore.len() as f64));
            let d = |p: &icp::V3| (0..3).map(|i| (p[i] - fc[i]).powi(2)).sum::<f64>().sqrt();
            let far = hum.iter().map(d).fold(0.0, f64::max);
            let near = hum.iter().map(d).fold(f64::INFINITY, f64::min);
            pts.extend(hum.iter().filter(|p| d(p) > far - 0.15 * (far - near)));
            let before = field.outside(&pts);
            let axes = [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]];
            let (r, _, _, ang) = crate::arm::optimize_rotation(&field, &pts, sc, &axes, 30.0, 0.004);
            let adj = crate::arm::about(sc, r);
            let after = field.outside(&pts.iter().map(|p| adj.apply(*p)).collect::<Vec<_>>());
            println!(
                "bonehub omuz kuşağı {side}: SK eklemi etrafında {:.1}° (dikey {:+.1}°, ön-arka {:+.1}°, yan {:+.1}°), \
                 deri dışı %{:.1} -> %{:.1}",
                adj.angle_deg(),
                ang[0],
                ang[1],
                ang[2],
                before * 100.0,
                after * 100.0
            );
            adj.compose(&thorax)
        };
        for n in ["CLAVICLE", "SCAPULA"] {
            arm_t.insert(format!("{n}_{side}"), girdle);
        }
        let fit = crate::arm::fit(
            &[get("HUMERUS")?],
            &[get("RADIUS")?, get("ULNA")?],
            &hand,
            skin,
            girdle,
            side == "LEFT",
        )?;
        println!("bonehub kol {side}: {}", fit.report);
        arm_t.insert(format!("HUMERUS_{side}"), fit.upper);
        for n in ["RADIUS", "ULNA"] {
            arm_t.insert(format!("{n}_{side}"), fit.forearm);
        }
        for b in bones.iter().filter(|b| b.region == format!("HAND_{side}")) {
            arm_t.insert(b.name.clone(), fit.hand);
        }
        // Parmaklar: BT'de kıvrık, HRA derisinde açık; katı el dönmesi bunu çözemez (el %37 deri dışı).
        // Her parmağın falanksları kendi metakarp başı (bilekten en uzak ucu) etrafında deri içine döner.
        let wrist: Vec<icp::V3> = ["CAPITATE", "LUNATE", "SCAPHOID"]
            .iter()
            .filter_map(|n| find(&format!("{n}_{side}")).ok())
            .flat_map(|p| sample(&[p], 500))
            .map(|q| fit.hand.apply(q))
            .collect();
        let wc = wrist.iter().fold([0.0; 3], |s, p| {
            [0, 1, 2].map(|i| s[i] + p[i] / wrist.len() as f64)
        });
        let mut moved = Vec::new();
        for k in 1..=5 {
            let mc: Vec<icp::V3> = sample(&[find(&format!("METACARPAL_{k}_{side}"))?], 3_000)
                .into_iter()
                .map(|q| fit.hand.apply(q))
                .collect();
            let d2 = |p: &icp::V3| (0..3).map(|i| (p[i] - wc[i]).powi(2)).sum::<f64>();
            let head = *mc.iter().max_by(|a, b| d2(a).total_cmp(&d2(b))).unwrap();
            let name = format!("PHALANGE_HAND_{k}_{side}");
            let pts: Vec<icp::V3> = sample(&[find(&name)?], 2_000)
                .into_iter()
                .map(|q| fit.hand.apply(q))
                .collect();
            let before = field.outside(&pts);
            let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
            let (r, ..) = crate::arm::optimize_rotation(&field, &pts, head, &axes, 70.0, 0.002);
            let adj = crate::arm::about(head, r);
            let after = field.outside(&pts.iter().map(|p| adj.apply(*p)).collect::<Vec<_>>());
            moved.push(format!(
                "{k}: {:.0}° %{:.0}->{:.0}",
                adj.angle_deg(),
                before * 100.0,
                after * 100.0
            ));
            arm_t.insert(name, adj.compose(&fit.hand));
        }
        println!("bonehub parmaklar {side}: {}", moved.join(", "));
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
        for v in &mut part.positions {
            *v = t.apply(v.map(f64::from)).map(|x| x as f32);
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
