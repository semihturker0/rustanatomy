//! Her OBJ dosyasını bir anatomik sisteme atar.
//!
//! Neden ağaçta yürümüyoruz: inclusion_relation tek ebeveynli bir ağaç ve femur orada
//! "skeletal system" altında değil, "right thigh" altında. element_parts ise her kavram için
//! tüm alt OBJ'leri listeliyor; "bu OBJ'yi içeren kök var mı" diye sormak yeterli.
//! Bir OBJ birden çok köke düşebilir (mandibula hem kemik hem sindirim); listedeki ilk kök kazanır.

use crate::bp3d::{Bp3d, Tree};
use anatomy_core::System;
use std::collections::BTreeMap;

/// Bir sistem kökü. `name` yalnızca okunabilirlik içindir; doğrulama testte yapılır.
#[derive(Debug, Clone, Copy)]
pub struct Root {
    pub tree: Tree,
    pub id: &'static str,
    pub name: &'static str,
    pub system: System,
}

const fn r(tree: Tree, id: &'static str, name: &'static str, system: System) -> Root {
    Root {
        tree,
        id,
        name,
        system,
    }
}

use System::*;
use Tree::{Isa, PartOf};

/// Öncelik sırasıyla. Seçim gerekçesi: docs/veri-kaynaklari.md 1.2.
pub const SYSTEM_ROOTS: &[Root] = &[
    // 22 Ara 2026: BodyParts3D'de sternum parçaları ve linea alba hiçbir kökün altında değildi ("Diğer"e düşüyordu):
    // iskelet katmanında sternum yoktu, kas katmanında göğüs-karın ortasında koyu bir şerit kalıyordu.
    r(Isa, "FMA7486", "manubrium", Skeletal),
    r(Isa, "FMA7487", "body of sternum", Skeletal),
    r(Isa, "FMA7488", "xiphoid process", Skeletal),
    r(Isa, "FMA11336", "linea alba", Muscular),
    r(Isa, "FMA5018", "bone organ", Skeletal),
    r(Isa, "FMA55107", "cartilage organ", Skeletal),
    r(Isa, "FMA7591", "costal cartilage", Skeletal),
    r(Isa, "FMA10446", "intervertebral disk", Skeletal),
    r(Isa, "FMA12516", "tooth", Skeletal),
    // FMA'da aşil tendonu "skeletal ligament" alt türü: "ligament organ"dan önce yakalanmazsa iskelete
    // düşüyor ve kas katmanı kapalıyken bileğin arkasında havada asılı kalıyordu (7 Ara 2026).
    r(Isa, "FMA51061", "calcaneal tendon", Muscular),
    r(Isa, "FMA21496", "ligament organ", Skeletal),
    r(Isa, "FMA5022", "muscle organ", Muscular),
    r(Isa, "FMA85453", "head of muscle organ", Muscular),
    r(Isa, "FMA10474", "zone of muscle organ", Muscular),
    r(Isa, "FMA32558", "musculature", Muscular),
    r(PartOf, "FMA7157", "nervous system", Nervous),
    r(Isa, "FMA65132", "nerve", Nervous),
    r(Isa, "FMA5913", "nerve trunk", Nervous),
    r(Isa, "FMA11195", "segment of neural tree organ", Nervous),
    r(Isa, "FMA256237", "segment of neuraxis", Nervous),
    r(Isa, "FMA83840", "nucleus of brain", Nervous),
    r(Isa, "FMA83143", "cell part cluster of neuraxis", Nervous),
    r(Isa, "FMA83929", "white matter of neuraxis", Nervous),
    r(PartOf, "FMA7161", "cardiovascular system", Cardiovascular),
    r(Isa, "FMA50720", "artery", Cardiovascular),
    r(Isa, "FMA50723", "vein", Cardiovascular),
    r(
        Isa,
        "FMA50722",
        "region of vascular tree organ",
        Cardiovascular,
    ),
    r(Isa, "FMA63812", "set of arteries", Cardiovascular),
    r(Isa, "FMA63814", "set of veins", Cardiovascular),
    r(Isa, "FMA3727", "vascular anastomosis", Cardiovascular),
    r(
        Isa,
        "FMA22917",
        "tributary of venous anastomosis",
        Cardiovascular,
    ),
    r(PartOf, "FMA7158", "respiratory system", Respiratory),
    r(PartOf, "FMA7152", "alimentary system", Digestive),
    r(PartOf, "FMA7159", "urinary system", Urinary),
    r(PartOf, "FMA7160", "genital system", Reproductive),
    // partof "genital system" neredeyse boş (1 OBJ); organlar isa'dan.
    r(Isa, "FMA7210", "testis", Reproductive),
    r(Isa, "FMA18255", "epididymis", Reproductive),
    r(Isa, "FMA19234", "deferent duct", Reproductive),
    r(Isa, "FMA19386", "seminal vesicle", Reproductive),
    r(Isa, "FMA9600", "prostate", Reproductive),
    r(Isa, "FMA19618", "corpus cavernosum of penis", Reproductive),
    r(Isa, "FMA19617", "corpus spongiosum of penis", Reproductive),
    // Göz: kaslar, sinirler, damarlar yukarıdaki köklere önce düşer; kalan göz yapıları buraya.
    r(PartOf, "FMA54449", "right eye", Sensory),
    r(PartOf, "FMA54450", "left eye", Sensory),
    r(Isa, "FMA59101", "lacrimal gland", Sensory),
    r(PartOf, "FMA9668", "endocrine system", Endocrine),
    r(Isa, "FMA9604", "adrenal gland", Endocrine),
    r(PartOf, "FMA9607", "thymus", Endocrine),
    r(Isa, "FMA13889", "pituitary gland", Endocrine),
    r(Isa, "FMA7163", "skin", Integumentary),
    // Kulak kepçesi ve dudak kaynakta deriden ayrı parçalar. Duyu ve "Diğer"deyken deri açıkken yüz eksik
    // görünüyordu (29 Ara 2026).
    r(Isa, "FMA52781", "external ear", Integumentary),
    r(Isa, "FMA59816", "lip", Integumentary),
    r(Isa, "FMA70752", "set of hairs", Integumentary),
    r(Isa, "FMA53667", "hair", Integumentary),
    // "Diğer"de kalanlar (7 Ara 2026): her kök yalnız Other'daki OBJ'leri topluyor, başka sistemden almıyor.
    // Tendon ve fasyalar kas, gırtlak zarları solunum, bağ ve zarlar iskelet (bağ dokusu) olarak.
    r(Isa, "FMA9721", "tendon", Muscular),
    r(Isa, "FMA46442", "tendinous arch of levator ani", Muscular),
    r(Isa, "FMA51048", "iliotibial tract", Muscular),
    r(Isa, "FMA57965", "zone of investing fascia", Muscular),
    r(Isa, "FMA49071", "common tendinous ring", Muscular),
    r(Isa, "FMA32555", "ascending part of trapezius", Muscular),
    r(Isa, "FMA32557", "descending part of trapezius", Muscular),
    r(Isa, "FMA55618", "pterygomandibular raphe", Muscular),
    r(Isa, "FMA39988", "flexor retinaculum of wrist", Muscular),
    r(Isa, "FMA55244", "vocal ligament", Respiratory),
    r(Isa, "FMA55250", "conus elasticus", Respiratory),
    r(Isa, "FMA55132", "thyrohyoid membrane", Respiratory),
    r(Isa, "FMA86375", "ligament organ component", Skeletal),
    r(Isa, "FMA54839", "interosseous membrane", Skeletal),
    r(Isa, "FMA49143", "check ligament of lateral rectus", Sensory),
    r(Isa, "FMA49146", "check ligament of medial rectus", Sensory),
    r(
        Isa,
        "FMA225818",
        "region of layer of wall of eyeball",
        Sensory,
    ),
    r(
        Isa,
        "FMA50080",
        "zone of middle cerebral artery",
        Cardiovascular,
    ),
    r(
        Isa,
        "FMA50591",
        "postcommunicating part of posterior cerebral artery",
        Cardiovascular,
    ),
    r(Isa, "FMA50865", "trochlear nerve", Nervous),
    r(Isa, "FMA45638", "subdivision of nervous system", Nervous),
    r(
        Isa,
        "FMA242770",
        "region of wall of ventricular system of neuraxis",
        Nervous,
    ),
];

/// OBJ dosya kimliği (FJ...) -> sistem. Hiçbir köke düşmeyen `Other` olur.
pub fn assign<'a>(
    data: &Bp3d,
    roots: &[Root],
    files: impl IntoIterator<Item = &'a str>,
) -> BTreeMap<String, System> {
    files
        .into_iter()
        .map(|f| {
            let sys = roots
                .iter()
                .find(|root| data.tree(root.tree).contains(root.id, f))
                .map_or(Other, |root| root.system);
            (f.to_owned(), sys)
        })
        .collect()
}

/// Bir köke ait FMA id verideki adla eşleşiyor mu? Eşleşmeyenleri döndürür.
pub fn check_roots(data: &Bp3d, roots: &[Root]) -> Vec<String> {
    roots
        .iter()
        .filter_map(|root| {
            let got = data.tree(root.tree).names.get(root.id);
            (got.map(String::as_str) != Some(root.name)).then(|| {
                format!(
                    "{} {}: beklenen {:?}, bulunan {:?}",
                    root.tree.prefix(),
                    root.id,
                    root.name,
                    got
                )
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> Bp3d {
        let mut d = Bp3d::default();
        let add = |t: &mut crate::bp3d::TreeData, c: &str, n: &str, files: &[&str]| {
            t.names.insert(c.into(), n.into());
            t.elements
                .insert(c.into(), files.iter().map(|s| s.to_string()).collect());
        };
        add(&mut d.isa, "FMA1", "bone", &["FJ1", "FJ2"]);
        add(&mut d.partof, "FMA2", "alimentary", &["FJ2", "FJ3"]);
        d
    }

    const ROOTS: &[Root] = &[
        r(Isa, "FMA1", "bone", Skeletal),
        r(PartOf, "FMA2", "alimentary", Digestive),
    ];

    #[test]
    fn first_root_wins_and_rest_is_other() {
        let a = assign(&data(), ROOTS, ["FJ1", "FJ2", "FJ3", "FJ9"]);
        assert_eq!(a["FJ1"], Skeletal);
        assert_eq!(a["FJ2"], Skeletal); // ikisinde de var; iskelet önce
        assert_eq!(a["FJ3"], Digestive);
        assert_eq!(a["FJ9"], Other);
    }

    #[test]
    fn ear_and_lip_belong_to_skin() {
        for id in ["FMA7163", "FMA52781", "FMA59816"] {
            let of: Vec<_> = SYSTEM_ROOTS.iter().filter(|r| r.id == id).collect();
            assert_eq!(of.len(), 1, "{id}");
            assert_eq!(of[0].system, Integumentary, "{id}");
        }
    }

    #[test]
    fn detects_wrong_root_name() {
        assert!(check_roots(&data(), ROOTS).is_empty());
        let bad = [r(Isa, "FMA1", "muscle", Muscular)];
        assert_eq!(check_roots(&data(), &bad).len(), 1);
    }
}
