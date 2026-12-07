//! Andreassen vd. 2022 Visible Human Female alt ekstremite seti (docs/veri-kaynaklari.md 3.4).
//!
//! `data/raw/vhf-legs/final-stl.zip`: `Final 3D STL Models-stl/{Left,Right}/VHF_<Taraf>_<Doku>_<Ad>_smooth.stl`,
//! Doku: Bone, Cartilage, Ligament, Muscle (7 Ara 2026: 131 STL + README.txt). Sakrum ve koksiks yalnız
//! Left klasöründe (orta hat kemikleri). Biçim ve eksenler: `stl.rs`.
//!
//! Kaynak çerçeve HRA'dan farklı: ICP ile VHF pelvisi HRA pelvisinin üstüne oturtulur (aynı kadın).

use crate::icp::{self, IcpOptions, IcpResult, V3};
use crate::obj::ObjPart;
use crate::{simplify, stl};
use anyhow::{bail, Context, Result};
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tissue {
    Bone,
    Cartilage,
    Ligament,
    Muscle,
}

pub struct VhfPart {
    pub side: Side,
    pub tissue: Tissue,
    /// Dosya adındaki yapı adı, ör. `GluteusMaximus` (kaynaktaki yazımıyla).
    pub name: String,
    /// glTF eksenlerinde, weld edilmiş; henüz hizalanmamış.
    pub part: ObjPart,
}

/// `VHF_Left_Muscle_GluteusMaximus_smooth.stl` -> (Left, Muscle, "GluteusMaximus").
fn parse_name(file: &str) -> Option<(Side, Tissue, String)> {
    let stem = file.strip_prefix("VHF_")?.strip_suffix("_smooth.stl")?;
    let mut it = stem.splitn(3, '_');
    let side = match it.next()? {
        "Left" => Side::Left,
        "Right" => Side::Right,
        _ => return None,
    };
    let tissue = match it.next()? {
        "Bone" => Tissue::Bone,
        "Cartilage" => Tissue::Cartilage,
        "Ligament" => Tissue::Ligament,
        "Muscle" => Tissue::Muscle,
        _ => return None,
    };
    let name = canonical(it.next()?).to_owned();
    (!name.is_empty()).then_some((side, tissue, name))
}

/// Kaynakta iki tarafta farklı ya da hatalı yazılmış adlar -> tek yazım (anahtar bunla kurulur).
fn canonical(name: &str) -> &str {
    match name {
        "BicepsFemorisLongHead" => "BicepsFemorisLong",
        "BicepsFemorisShortHead" => "BicepsFemorisShort",
        "QuadratisFemoris" => "QuadratusFemoris",
        "Semitendonosus" => "Semitendinosus",
        "Illiacus" => "Iliacus",
        "Calcaneous" => "Calcaneus",
        other => other,
    }
}

/// parts.json / glb düğüm anahtarı: `VHF:Left_Muscle_GluteusMaximus`.
pub fn key(side: Side, tissue: Tissue, name: &str) -> String {
    format!("VHF:{side:?}_{tissue:?}_{name}")
}

/// İngilizce görünen ad, ör. "left gluteus maximus", "left ACL", "left femoral head cartilage".
pub fn display_name(side: Side, tissue: Tissue, name: &str) -> String {
    let side = if side == Side::Left { "left" } else { "right" };
    let special = match (tissue, name) {
        (Tissue::Bone, "Phalanges") => Some("metatarsals and phalanges of foot"),
        (Tissue::Bone, "Sacrum") => return "sacrum".into(),
        (Tissue::Bone, "Coccyx") => return "coccyx".into(),
        (Tissue::Ligament, "ACL") => Some("anterior cruciate ligament"),
        (Tissue::Ligament, "PCL") => Some("posterior cruciate ligament"),
        (Tissue::Ligament, "MCL") => Some("medial collateral ligament of knee"),
        (Tissue::Ligament, "LCL") => Some("lateral collateral ligament of knee"),
        (Tissue::Cartilage, "FemurHead") => Some("articular cartilage of femoral head"),
        (Tissue::Cartilage, "FemurDistal") => Some("articular cartilage of distal femur"),
        (Tissue::Cartilage, "Patella") => Some("articular cartilage of patella"),
        (Tissue::Cartilage, "PelvisAcetabulum") => Some("articular cartilage of acetabulum"),
        (Tissue::Cartilage, "Talus") => Some("articular cartilage of talus"),
        (Tissue::Cartilage, "TibiaDistal") => Some("articular cartilage of distal tibia"),
        (Tissue::Cartilage, "TibiaLateral") => {
            Some("articular cartilage of lateral tibial plateau")
        }
        (Tissue::Cartilage, "TibiaMedial") => Some("articular cartilage of medial tibial plateau"),
        (Tissue::Muscle, "GastrocnemiusLateral") => Some("gastrocnemius, lateral head"),
        (Tissue::Muscle, "GastrocnemiusMedial") => Some("gastrocnemius, medial head"),
        (Tissue::Muscle, "BicepsFemorisLong") => Some("biceps femoris, long head"),
        (Tissue::Muscle, "BicepsFemorisShort") => Some("biceps femoris, short head"),
        _ => None,
    };
    let words = special.map(str::to_owned).unwrap_or_else(|| {
        // CamelCase -> küçük harf kelimeler
        let mut s = String::new();
        for (i, c) in name.chars().enumerate() {
            if c.is_uppercase() && i > 0 {
                s.push(' ');
            }
            s.extend(c.to_lowercase());
        }
        s
    });
    format!("{side} {words}")
}

/// Zip'teki tüm STL'leri okur. Beklenmeyen bir dosya adı görürse durur.
pub fn read_zip(path: &Path) -> Result<Vec<VhfPart>> {
    let file =
        std::fs::File::open(path).with_context(|| format!("açılamadı: {}", path.display()))?;
    let mut zip = zip::ZipArchive::new(std::io::BufReader::new(file))?;
    let mut out = Vec::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let full = entry.name()?.into_owned();
        let base = full.rsplit('/').next().unwrap_or(&full).to_owned();
        if base == "README.txt" {
            continue;
        }
        let Some((side, tissue, name)) = parse_name(&base) else {
            bail!("beklenmeyen dosya zip içinde: {full}");
        };
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        let mut part = stl::parse(base.trim_end_matches(".stl"), &bytes)?;
        (part.positions, part.indices) = simplify::weld(&part.positions, &part.indices);
        out.push(VhfPart {
            side,
            tissue,
            name,
            part,
        });
    }
    out.sort_by(|a, b| (a.tissue, a.side, &a.name).cmp(&(b.tissue, b.side, &b.name)));
    Ok(out)
}

/// Bir mesh'in köşelerinden en çok `max` tanesi (eşit adımla).
pub fn sample(parts: &[&ObjPart], max: usize) -> Vec<V3> {
    let total: usize = parts.iter().map(|p| p.positions.len()).sum();
    let step = total.div_ceil(max).max(1);
    parts
        .iter()
        .flat_map(|p| p.positions.iter())
        .step_by(step)
        .map(|p| p.map(f64::from))
        .collect()
}

/// VHF kemiklerini HRA'daki karşılıklarına katı (ölçeksiz) hizalar.
pub fn align(vhf: &[&ObjPart], hra: &[&ObjPart]) -> IcpResult {
    let src = sample(vhf, 30_000);
    let dst = sample(hra, 200_000);
    icp::icp(
        &src,
        dst,
        IcpOptions {
            iterations: 200,
            trim: 0.1,
            with_scale: false,
            max_dist: 0.05,
            cell: 0.004,
        },
    )
}

/// Katı hizalama birimi. HRA bacakları VHF'ye göre eklem başına ~8° farklı duruşta (7 Ara 2026 ölçümü):
/// her segment kendi dönüşümünü alır (kullanıcı kararı: segment başına katı, yumuşak deformasyon yok).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Segment {
    Pelvis,
    Thigh(Side),
    /// Tibia + fibula; ayak kemikleri de buna bağlı (HRA'da ayak yok).
    Shank(Side),
    Patella(Side),
}

impl Segment {
    fn label(self) -> String {
        match self {
            Segment::Pelvis => "pelvis".into(),
            Segment::Thigh(s) => format!("uyluk {s:?}"),
            Segment::Shank(s) => format!("baldır {s:?}"),
            Segment::Patella(s) => format!("patella {s:?}"),
        }
    }

    /// VHF kemiğinin segmenti (kemiğin kendisi bu segmentle taşınır).
    fn of_bone(p: &VhfPart) -> Segment {
        match p.name.as_str() {
            "Pelvis" | "Sacrum" | "Coccyx" => Segment::Pelvis,
            "Femur" => Segment::Thigh(p.side),
            "Patella" => Segment::Patella(p.side),
            _ => Segment::Shank(p.side), // tibia, fibula, ayak
        }
    }
}

/// Yerine konmuş bir VHF parçası.
pub struct Placed {
    pub side: Side,
    pub tissue: Tissue,
    pub name: String,
    pub part: ObjPart,
}

/// HRA'da hizalama hedefi olan düğümler (anahtar).
fn hra_targets(seg: Segment) -> Vec<String> {
    let s = |side: Side| if side == Side::Left { "L" } else { "R" };
    match seg {
        Segment::Pelvis => {
            let mut v = vec!["HRA:VH_F_sacrum".to_owned(), "HRA:VH_F_coccyx".to_owned()];
            for bone in ["pubis", "ilium", "ischium"] {
                for side in ["L", "R"] {
                    v.push(format!("HRA:VH_F_{bone}_compact_bone_{side}"));
                }
            }
            v
        }
        Segment::Thigh(x) => vec![format!("HRA:VH_F_femur_{}", s(x))],
        Segment::Shank(x) => vec![
            format!("HRA:VH_F_tibia_{}", s(x)),
            format!("HRA:VH_F_fibula_{}", s(x)),
        ],
        Segment::Patella(x) => vec![format!("HRA:VH_F_patella_{}", s(x))],
    }
}

/// VHF'de hizalamada kullanılan kemikler (ayak kemikleri segmente bağlı ama hizalamaya katılmaz).
fn vhf_targets(seg: Segment, p: &VhfPart) -> bool {
    p.tissue == Tissue::Bone
        && Segment::of_bone(p) == seg
        && matches!(
            p.name.as_str(),
            "Pelvis" | "Sacrum" | "Coccyx" | "Femur" | "Tibia" | "Fibula" | "Patella"
        )
}

/// VHF kemikleri yerine konunca HRA'dan çıkarılan düğümler (aynı kemik iki kez çizilmesin).
pub const REPLACED_HRA: [&str; 8] = [
    "HRA:VH_F_femur_L",
    "HRA:VH_F_femur_R",
    "HRA:VH_F_tibia_L",
    "HRA:VH_F_tibia_R",
    "HRA:VH_F_fibula_L",
    "HRA:VH_F_fibula_R",
    "HRA:VH_F_patella_L",
    "HRA:VH_F_patella_R",
];

/// Bütün seti HRA bedenine yerleştirir. `hra(key)` HRA parçasını verir.
/// - Kemikler: kendi segmentleri. VHF pelvis/sakrum/koksiks yalnız hizalamada kullanılır, çıktıya girmez
///   (HRA pelvisi kalır: süngerimsi katmanı da var).
/// - Kas, kıkırdak, bağ: köşelerinin çoğunluğu hangi segmentin kemiğine en yakınsa o segment.
pub fn place<'a>(
    parts: Vec<VhfPart>,
    hra: impl Fn(&str) -> Option<&'a ObjPart>,
) -> Result<Vec<Placed>> {
    let segments: Vec<Segment> = std::iter::once(Segment::Pelvis)
        .chain(
            [Side::Left, Side::Right]
                .into_iter()
                .flat_map(|s| [Segment::Thigh(s), Segment::Shank(s), Segment::Patella(s)]),
        )
        .collect();

    // 1. Segment dönüşümleri
    let mut transforms = std::collections::BTreeMap::new();
    for &seg in &segments {
        let src: Vec<&ObjPart> = parts
            .iter()
            .filter(|p| vhf_targets(seg, p))
            .map(|p| &p.part)
            .collect();
        let dst = hra_targets(seg)
            .iter()
            .map(|k| hra(k).with_context(|| format!("HRA'da yok: {k}")))
            .collect::<Result<Vec<_>>>()?;
        if src.is_empty() {
            bail!("VHF'de {} kemiği yok", seg.label());
        }
        let r = align(&src, &dst);
        println!(
            "vhf {:<14} rms {:.2} mm, ortanca {:.2} mm, {} eşleşme, dönme {:.2}°, {} tur",
            seg.label(),
            r.rms * 1000.0,
            r.median * 1000.0,
            r.pairs,
            r.transform.angle_deg(),
            r.iterations
        );
        transforms.insert(seg, r.transform);
    }

    // 2. Tüm kemik noktaları tek ızgarada, her nokta segmentiyle etiketli (yumuşak doku ataması için,
    //    VHF'nin kendi çerçevesinde).
    let (bone_pts, labels): (Vec<V3>, Vec<Segment>) = segments
        .iter()
        .flat_map(|&seg| {
            let bones: Vec<&ObjPart> = parts
                .iter()
                .filter(|p| p.tissue == Tissue::Bone && Segment::of_bone(p) == seg)
                .map(|p| &p.part)
                .collect();
            sample(&bones, 30_000).into_iter().map(move |q| (q, seg))
        })
        .unzip();
    let grid = icp::Grid::new(bone_pts, 0.01);

    // 3. Yerleştir
    let mut out = Vec::new();
    let mut split = Vec::new();
    for p in parts {
        let seg = if p.tissue == Tissue::Bone {
            if Segment::of_bone(&p) == Segment::Pelvis {
                continue;
            }
            Segment::of_bone(&p)
        } else {
            let mut votes: std::collections::BTreeMap<Segment, usize> = Default::default();
            let pts = sample(&[&p.part], 2_000);
            for q in &pts {
                if let Some((i, _)) = grid.nearest_index(*q, 0.3) {
                    *votes.entry(labels[i]).or_default() += 1;
                }
            }
            let (&seg, &n) = votes
                .iter()
                .max_by_key(|(_, n)| **n)
                .with_context(|| format!("{}: hiçbir kemiğe yakın değil", p.part.file_id))?;
            let share = n as f64 / pts.len() as f64;
            if share < 0.7 {
                split.push(format!(
                    "{} {:.0}% {}",
                    p.part.file_id,
                    share * 100.0,
                    seg.label()
                ));
            }
            seg
        };
        let t = transforms[&seg];
        let mut part = p.part;
        for v in &mut part.positions {
            *v = t.apply(v.map(f64::from)).map(|x| x as f32);
        }
        out.push(Placed {
            side: p.side,
            tissue: p.tissue,
            name: p.name,
            part,
        });
    }
    println!(
        "vhf: {} parça yerleşti; iki segmente yayılanlar (çoğunluk < %70, segment sınırında kopma olabilir): {}",
        out.len(),
        if split.is_empty() { "yok".to_owned() } else { split.join(", ") }
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_file_names() {
        assert_eq!(
            parse_name("VHF_Left_Muscle_GluteusMaximus_smooth.stl"),
            Some((Side::Left, Tissue::Muscle, "GluteusMaximus".into()))
        );
        assert_eq!(
            parse_name("VHF_Right_Cartilage_FemurHead_smooth.stl"),
            Some((Side::Right, Tissue::Cartilage, "FemurHead".into()))
        );
        assert_eq!(parse_name("VHF_Left_Skin_X_smooth.stl"), None);
        assert_eq!(parse_name("README.txt"), None);
    }
}
