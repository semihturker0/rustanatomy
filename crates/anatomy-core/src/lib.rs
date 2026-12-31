//! Uygulama ile veri hazırlama aracının paylaştığı tipler.

use std::collections::HashMap;

pub mod progress;
pub mod quiz;
pub mod region;
pub mod search;

/// FMA (Foundational Model of Anatomy) kimliği, örn. "FMA7088".
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FmaId(pub String);

/// Arayüz ve terim dilleri.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    En,
    Ja,
    Tr,
}

impl Lang {
    pub const ALL: [Lang; 3] = [Lang::En, Lang::Ja, Lang::Tr];

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ja => "ja",
            Lang::Tr => "tr",
        }
    }
}

/// Beden. Kaynakları ayrı, koordinatları ortak değil: birlikte gösterilmez.
/// Erkek: BodyParts3D; kadın: Human Reference Atlas kadın seti (docs/veri-kaynaklari.md 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum Body {
    #[default]
    Male,
    Female,
}

impl Body {
    pub const ALL: [Body; 2] = [Body::Male, Body::Female];

    /// parts.json'daki `body` alanı.
    pub fn code(self) -> &'static str {
        match self {
            Body::Male => "male",
            Body::Female => "female",
        }
    }

    /// `code`un tersi.
    pub fn from_code(s: &str) -> Option<Body> {
        Body::ALL.into_iter().find(|b| b.code() == s)
    }

    /// assets/ altındaki model yolu: erkek `models/<sistem>.glb`, kadın `models/female/<sistem>.glb`.
    pub fn model_path(self, s: System) -> String {
        match self {
            Body::Male => format!("models/{}.glb", s.file_stem()),
            Body::Female => format!("models/female/{}.glb", s.file_stem()),
        }
    }
}

/// Anatomik sistem; bir bedende her biri ayrı bir .glb dosyasına karşılık gelir.
/// Sıralama tanım sırasıdır (= `ALL`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum System {
    Skeletal,
    Muscular,
    Nervous,
    Cardiovascular,
    Respiratory,
    Digestive,
    Urinary,
    Reproductive,
    /// Duyu organları (şimdilik göz ve gözyaşı aygıtı).
    Sensory,
    Endocrine,
    /// Deri ve kıl.
    Integumentary,
    Other,
}

impl System {
    pub const ALL: [System; 12] = [
        System::Skeletal,
        System::Muscular,
        System::Nervous,
        System::Cardiovascular,
        System::Respiratory,
        System::Digestive,
        System::Urinary,
        System::Reproductive,
        System::Sensory,
        System::Endocrine,
        System::Integumentary,
        System::Other,
    ];

    /// assets/models/<file_stem>.glb
    pub fn file_stem(self) -> &'static str {
        match self {
            System::Skeletal => "skeletal",
            System::Muscular => "muscular",
            System::Nervous => "nervous",
            System::Cardiovascular => "cardiovascular",
            System::Respiratory => "respiratory",
            System::Digestive => "digestive",
            System::Urinary => "urinary",
            System::Reproductive => "reproductive",
            System::Sensory => "sensory",
            System::Endocrine => "endocrine",
            System::Integumentary => "integumentary",
            System::Other => "other",
        }
    }

    /// `file_stem`in tersi (parts.json'daki `system` alanı).
    pub fn from_stem(s: &str) -> Option<System> {
        System::ALL.into_iter().find(|x| x.file_stem() == s)
    }
}

/// Tek bir anatomik parça (parts.json satırı).
#[derive(Debug, Clone)]
pub struct Part {
    pub id: FmaId,
    pub system: System,
    pub parent: Option<FmaId>,
    /// BodyParts3D representation / element file id'leri (OBJ dosyaları).
    pub mesh_files: Vec<String>,
}

/// Bir parçanın bir dildeki adı ve eş anlamlıları.
#[derive(Debug, Clone, Default)]
pub struct Term {
    pub name: String,
    pub synonyms: Vec<String>,
}

/// FMA id -> dil -> terim.
#[derive(Debug, Default)]
pub struct TermTable {
    terms: HashMap<(FmaId, Lang), Term>,
}

impl TermTable {
    pub fn insert(&mut self, id: FmaId, lang: Lang, term: Term) {
        self.terms.insert((id, lang), term);
    }

    /// İstenen dilde yoksa İngilizceye düşer. İkinci değer: çeviri eksik mi.
    pub fn name(&self, id: &FmaId, lang: Lang) -> Option<(&str, bool)> {
        if let Some(t) = self.terms.get(&(id.clone(), lang)) {
            return Some((t.name.as_str(), false));
        }
        self.terms
            .get(&(id.clone(), Lang::En))
            .map(|t| (t.name.as_str(), lang != Lang::En))
    }

    /// Tüm kayıtlar (sıra belirsiz).
    pub fn iter(&self) -> impl Iterator<Item = (&FmaId, Lang, &Term)> {
        self.terms.iter().map(|((id, lang), t)| (id, *lang, t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_codes_and_paths() {
        for b in Body::ALL {
            assert_eq!(Body::from_code(b.code()), Some(b));
        }
        assert_eq!(
            Body::Male.model_path(System::Skeletal),
            "models/skeletal.glb"
        );
        assert_eq!(
            Body::Female.model_path(System::Skeletal),
            "models/female/skeletal.glb"
        );
    }

    #[test]
    fn falls_back_to_english() {
        let mut t = TermTable::default();
        let id = FmaId("FMA7088".into());
        t.insert(
            id.clone(),
            Lang::En,
            Term {
                name: "Heart".into(),
                ..Default::default()
            },
        );
        assert_eq!(t.name(&id, Lang::Tr), Some(("Heart", true)));
        t.insert(
            id.clone(),
            Lang::Tr,
            Term {
                name: "Kalp".into(),
                ..Default::default()
            },
        );
        assert_eq!(t.name(&id, Lang::Tr), Some(("Kalp", false)));
    }
}
