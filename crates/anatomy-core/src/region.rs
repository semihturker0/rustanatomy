//! Vücut bölgesi ("yalnız kol" gibi çalışma için). Veride bölge bilgisi yok: kemik adından, öteki yapılar en yakın
//! kemiğe göre yerleştirilir; geometrinin şaşırdığı bilinen kümeler (karaciğer kaburgaların altında, trapez kürek
//! kemiğinin üstünde) adla düzeltilir. Çalışma kolaylığıdır, anatomik sınır iddiası değildir.

use crate::System;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Region {
    HeadNeck,
    /// Göğüs ve sırt.
    Chest,
    /// Karın ve leğen.
    Abdomen,
    /// Omuz kuşağı dahil.
    Arm,
    /// Kalça kasları dahil.
    Leg,
}

impl Region {
    pub const ALL: [Region; 5] = [
        Region::HeadNeck,
        Region::Chest,
        Region::Abdomen,
        Region::Arm,
        Region::Leg,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Region::HeadNeck => "head",
            Region::Chest => "chest",
            Region::Abdomen => "abdomen",
            Region::Arm => "arm",
            Region::Leg => "leg",
        }
    }

    pub fn from_code(s: &str) -> Option<Region> {
        Region::ALL.into_iter().find(|r| r.code() == s)
    }
}

/// Bir bedenin bir yapısı. `name` İngilizce; kutu metre, Y yukarı.
#[derive(Debug, Clone, Copy)]
pub struct Shape<'a> {
    pub name: &'a str,
    pub system: System,
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl Shape<'_> {
    fn center(&self) -> [f32; 3] {
        std::array::from_fn(|i| (self.min[i] + self.max[i]) / 2.0)
    }

    /// Noktanın kutuya uzaklığı, milimetreye yuvarlanmış (kutunun içi 0).
    fn distance_mm(&self, p: [f32; 3]) -> u32 {
        let d2: f32 = (0..3)
            .map(|i| {
                (self.min[i] - p[i])
                    .max(p[i] - self.max[i])
                    .max(0.0)
                    .powi(2)
            })
            .sum();
        (d2.sqrt() * 1000.0).round() as u32
    }
}

/// Bundan uzun yapı (beden boyunun payı) hiçbir bölgeye ait değildir: deri gibi.
const WHOLE_BODY: f32 = 0.55;

const LEG_BONES: &[&str] = &[
    "toe",
    "metatarsal",
    "femur",
    "femoral",
    "fibula",
    "tibia",
    "tibial",
    "patella",
    "patellar",
    "talus",
    "calcaneus",
    "cuboid",
    "foot",
    "leg",
    "knee",
    "navicular",
    "cruciate",
    "acetabulum",
    "cuneiform",
    "plantar",
    "epicondylar",
    "perichondular",
];
const ARM_BONES: &[&str] = &[
    "finger",
    "thumb",
    "metacarpal",
    "humerus",
    "radius",
    "ulna",
    "scapula",
    "clavicle",
    "capitate",
    "hamate",
    "lunate",
    "scaphoid",
    "pisiform",
    "trapezium",
    "trapezoid",
    "triquetral",
    "triquetrum",
    "forearm",
];
const ABDOMEN_BONES: &[&str] = &[
    "lumbar", "sacrum", "coccyx", "hip", "ilium", "ischium", "pubis",
];
const CHEST_BONES: &[&str] = &[
    "thoracic",
    "rib",
    "costal",
    "sternum",
    "manubrium",
    "xiphoid",
];

const HEAD_BONES: &[&str] = &[
    "cervical",
    "atlas",
    "axis",
    "mandible",
    "maxilla",
    "cranium",
    "frontal",
    "parietal",
    "occipital",
    "temporal",
    "sphenoid",
    "ethmoid",
    "nasal",
    "vomer",
    "zygomatic",
    "palatine",
    "lacrimal",
    "hyoid",
    "tooth",
];

/// Geometriden önce bakılan ad parçaları (kemik dışı yapılar); ilk uyan geçerli.
const BY_NAME: &[(Region, &[&str])] = &[
    (
        Region::Leg,
        &[
            "glute",
            "piriformis",
            "gemellus",
            "quadratus femoris",
            "obturator",
            "tensor fasciae",
            "iliotibial",
            "pectineus",
            "calcaneal",
            "femoral",
        ],
    ),
    (
        Region::HeadNeck,
        &[
            "cervicis",
            "longus colli",
            "scalenus",
            "platysma",
            "omohyoid",
            "sternohyoid",
            "sternothyroid",
            "carotid",
        ],
    ),
    (
        Region::Chest,
        &[
            "trapezius",
            "serratus posterior",
            "iliocostalis",
            "brachiocephalic",
            "subclavian",
            "esophagus",
            "esophageal artery",
            "esophageal vein",
        ],
    ),
    (
        Region::Abdomen,
        &[
            "external oblique",
            "iliacus",
            "psoas",
            "abdominal adipose",
            "hepat",
            "liver",
            "biliary",
            "celiac",
            "pancrea",
            "gastr",
            "gastro",
            "cystic",
            "splen",
            "spleen",
            "renal",
            "kidney",
            "adrenal",
            "duoden",
            "colic",
            "jejunal",
            "ileal",
        ],
    ),
];
/// `BY_NAME`deki parçaları taşıyıp başka yerde olanlar: splenius, digastrik, gastrocnemius ve yemek borusu damarları.
const NOT_ABDOMEN: &[&str] = &[
    "splenius",
    "splenial",
    "gastrocnemius",
    "digastric",
    "esophageal artery",
    "esophageal vein",
];

/// `None`: ad yetmiyor ("intervertebral disk"), konuma bakılmalı.
fn bone_region(name: &str) -> Option<Region> {
    let has = |words: &[&str]| {
        name.split(|c: char| !c.is_alphabetic())
            .any(|w| words.contains(&w))
    };
    // "cuneiform cartilage" gırtlaktadır, "cuneiform bone" ayakta.
    if name.ends_with("cuneiform cartilage") {
        return Some(Region::HeadNeck);
    }
    [
        (LEG_BONES, Region::Leg),
        (ARM_BONES, Region::Arm),
        (ABDOMEN_BONES, Region::Abdomen),
        (CHEST_BONES, Region::Chest),
        (HEAD_BONES, Region::HeadNeck),
    ]
    .into_iter()
    .find(|(words, _)| has(words))
    .map(|(_, r)| r)
}

/// Bir bedenin bütün yapılarının bölgesi, aynı sırayla. `None`: bütün bedeni kaplar ya da kemik yok.
pub fn assign(shapes: &[Shape]) -> Vec<Option<Region>> {
    let low = shapes.iter().map(|s| s.min[1]).fold(f32::MAX, f32::min);
    let high = shapes.iter().map(|s| s.max[1]).fold(f32::MIN, f32::max);
    let bones: Vec<(&Shape, Region)> = shapes
        .iter()
        .filter(|s| s.system == System::Skeletal)
        .filter_map(|s| Some((s, bone_region(&s.name.to_lowercase())?)))
        .collect();
    shapes
        .iter()
        .map(|s| {
            let name = s.name.to_lowercase();
            if s.system == System::Skeletal {
                if let Some(r) = bone_region(&name) {
                    return Some(r);
                }
            }
            if s.max[1] - s.min[1] > WHOLE_BODY * (high - low) {
                return None;
            }
            let has = |parts: &[&str]| parts.iter().any(|p| name.contains(p));
            // Beyinde de "splenium" var; sinir yapılarında ada bakılmaz.
            let named = BY_NAME
                .iter()
                .filter(|_| !matches!(s.system, System::Nervous | System::Skeletal))
                .find(|(r, parts)| has(parts) && !(*r == Region::Abdomen && has(NOT_ABDOMEN)));
            if let Some((r, _)) = named {
                return Some(*r);
            }
            // İç organ kol ya da bacakta olamaz: kürek ve köprücük kemiğinin kutusu akciğer tepesini de içerir.
            let organ = !matches!(
                s.system,
                System::Muscular
                    | System::Cardiovascular
                    | System::Nervous
                    | System::Integumentary
                    | System::Other
            );
            let c = s.center();
            let nearest = bones
                .iter()
                .filter(|(_, r)| !organ || !matches!(r, Region::Arm | Region::Leg))
                .min_by(|(a, _), (b, _)| {
                    let to_center = |x: &Shape| {
                        let m = x.center();
                        (0..3).map(|i| (m[i] - c[i]).powi(2)).sum::<f32>()
                    };
                    a.distance_mm(c)
                        .cmp(&b.distance_mm(c))
                        .then(to_center(a).total_cmp(&to_center(b)))
                })?
                .1;
            // Kaburgaların altında kalan karın organları; memedekiler ve akciğer göğüste kalır.
            let belly = matches!(s.system, System::Digestive | System::Urinary);
            Some(if belly && nearest == Region::Chest {
                Region::Abdomen
            } else {
                nearest
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(name: &str, system: System, c: [f32; 3], half: f32) -> Shape<'_> {
        Shape {
            name,
            system,
            min: c.map(|x| x - half),
            max: c.map(|x| x + half),
        }
    }

    #[test]
    fn bones_are_placed_by_name() {
        for (name, r) in [
            ("left femur", Region::Leg),
            ("distal phalanx of right big toe", Region::Leg),
            ("medial cuneiform bone", Region::Leg),
            ("left cuneiform cartilage", Region::HeadNeck),
            ("right trapezium", Region::Arm),
            ("distal phalanx of left thumb", Region::Arm),
            (
                "intervertebral disk of fifth lumbar vertebra",
                Region::Abdomen,
            ),
            ("left third costal cartilage", Region::Chest),
            ("fifth cervical vertebra", Region::HeadNeck),
            ("mandible", Region::HeadNeck),
            ("left pubis compact bone", Region::Abdomen),
        ] {
            assert_eq!(bone_region(name), Some(r), "{name}");
        }
    }

    #[test]
    fn other_structures_follow_the_nearest_bone_with_known_exceptions() {
        use System::*;
        let s = [
            shape("cranium and maxilla", Skeletal, [0.0, 1.6, 0.0], 0.1),
            shape("fifth thoracic vertebra", Skeletal, [0.0, 1.2, 0.0], 0.1),
            shape("sacrum", Skeletal, [0.0, 0.9, 0.0], 0.1),
            shape("left humerus", Skeletal, [0.3, 1.2, 0.0], 0.1),
            shape("left scapula", Skeletal, [0.15, 1.35, 0.0], 0.1),
            shape("left femur", Skeletal, [0.1, 0.6, 0.0], 0.1),
            shape("left biceps", Muscular, [0.33, 1.2, 0.05], 0.05),
            shape("left gluteus maximus", Muscular, [0.05, 0.9, -0.1], 0.05),
            shape("stomach", Digestive, [0.05, 1.12, 0.05], 0.05),
            shape("lung apex", Respiratory, [0.15, 1.35, 0.0], 0.02),
            shape(
                "left transverse part of trapezius",
                Muscular,
                [0.15, 1.35, 0.0],
                0.02,
            ),
            shape("splenius capitis", Muscular, [0.0, 1.55, 0.0], 0.02),
            shape("skin", Integumentary, [0.0, 0.85, 0.0], 0.85),
        ];
        let got = assign(&s);
        let want = [
            Some(Region::Arm),
            Some(Region::Leg),
            Some(Region::Abdomen),
            Some(Region::Chest),
            Some(Region::Chest),
            Some(Region::HeadNeck),
            None,
        ];
        assert_eq!(got[6..], want);
        // Hangi omura ait olduğu yazmayan disk konumuna göre yerleşir, başa atılmaz.
        let disk = shape("intervertebral disk", Skeletal, [0.0, 0.95, 0.0], 0.01);
        assert_eq!(assign(&[s[0], s[2], disk])[2], Some(Region::Abdomen));
        let named = |name| assign(&[s[1], shape(name, Muscular, [0.0, 1.2, 0.0], 0.01)])[1];
        assert_eq!(named("left digastric"), Some(Region::Chest)); // "gastr" karna atmaz, kemiğe bakılır
        assert_eq!(
            named("esophageal impression of liver"),
            Some(Region::Abdomen)
        );
        assert_eq!(named("left iliacus"), Some(Region::Abdomen));
    }

    #[test]
    fn codes_round_trip() {
        for r in Region::ALL {
            assert_eq!(Region::from_code(r.code()), Some(r));
        }
    }
}
