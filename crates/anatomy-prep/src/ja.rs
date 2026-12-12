//! BodyParts3D Japonca ad listeleri (`bodyparts3d/{isa,partof}_parts_list.txt`; docs/veri-kaynaklari.md 3.7).
//!
//! Dosyalara bakılarak doğrulanan (13 Ara 2026): UTF-8, sekme ayrımlı, başlık satırı
//! `concept id, representation id, en, kanji, kana`. Eş anlamlılar çoğunlukla `;`, bazen `|` ile ayrılmış.
//! Japoncası olmayan satırlarda kanji/kana sütununa İngilizce ad kopyalanmış: o satırlar atlanır.
//! Kaynakta hatalı eş anlamlı da var (ör. "kidney" için ネフロン): ana ad ilk kanji adıdır, gerisi yalnız
//! arama için eş anlamlı.

use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct JaTerm {
    pub name: String,
    /// Diğer kanji adları, sonra kana okunuşlar (arama için).
    pub synonyms: Vec<String>,
}

/// Bir Japonca adın nereden geldiği (rapor ve inceleme için).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Via {
    /// Aynı FMA kimliği listede.
    Fma,
    /// İngilizce adı listedeki bir kavramın İngilizce adıyla birebir aynı.
    English,
    /// "left/right X": 左/右 + X'in Japoncası (türetildi, kaynakta yok).
    Side,
}

#[derive(Default)]
pub struct Lists {
    by_fma: BTreeMap<String, JaTerm>,
    by_en: BTreeMap<String, JaTerm>,
}

/// Hiragana, katakana ya da CJK ideogramı içeriyor mu (tam genişlikli ASCII ve ayraçlar sayılmaz)?
pub fn has_japanese(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(c as u32,
            0x3040..=0x309F | 0x30A0..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF)
    })
}

fn split(s: &str) -> impl Iterator<Item = &str> {
    s.split([';', '|']).map(str::trim).filter(|x| !x.is_empty())
}

/// Bir satırı terime çevirir; Japoncası yoksa None.
pub fn parse_row(kanji: &str, kana: &str) -> Option<JaTerm> {
    let mut names: Vec<String> = split(kanji)
        .filter(|x| has_japanese(x))
        .map(str::to_owned)
        .collect();
    if names.is_empty() {
        return None;
    }
    let name = names.remove(0);
    for k in split(kana).filter(|x| has_japanese(x)) {
        if k != name && !names.iter().any(|n| n == k) {
            names.push(k.to_owned());
        }
    }
    Some(JaTerm {
        name,
        synonyms: names,
    })
}

impl Lists {
    /// `isa_parts_list.txt` önce, sonra `partof_parts_list.txt` (aynı FMA iki listede: isa kazanır).
    pub fn read(dir: &Path) -> Result<Self> {
        let mut out = Lists::default();
        for f in ["isa_parts_list.txt", "partof_parts_list.txt"] {
            let path = dir.join(f);
            let text = std::fs::read_to_string(&path)
                .with_context(|| format!("okunamadı: {}", path.display()))?;
            out.add(&text)
                .with_context(|| format!("{}: biçim beklenmiyor", path.display()))?;
        }
        Ok(out)
    }

    fn add(&mut self, text: &str) -> Result<()> {
        let mut lines = text.lines();
        let header = lines.next().context("boş")?;
        anyhow::ensure!(
            header.split('\t').collect::<Vec<_>>()
                == ["concept id", "representation id", "en", "kanji", "kana"],
            "başlık: {header}"
        );
        for (n, line) in lines.enumerate() {
            let cols: Vec<&str> = line.split('\t').collect();
            let [fma, _, en, kanji, kana] = cols[..] else {
                anyhow::bail!("satır {}: {} sütun", n + 2, cols.len());
            };
            if let Some(t) = parse_row(kanji, kana) {
                self.by_fma
                    .entry(fma.to_owned())
                    .or_insert_with(|| t.clone());
                self.by_en.entry(en.trim().to_owned()).or_insert(t);
            }
        }
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.by_fma.len()
    }

    /// Önce FMA kimlikleri (sırayla), sonra İngilizce ad, sonra taraf kuralı.
    pub fn resolve(&self, fmas: &[&str], english: Option<&str>) -> Option<(JaTerm, Via)> {
        if let Some(t) = fmas.iter().find_map(|f| self.by_fma.get(*f)) {
            return Some((t.clone(), Via::Fma));
        }
        let en = english?.trim();
        if let Some(t) = self.by_en.get(en) {
            return Some((t.clone(), Via::English));
        }
        for (prefix, side) in [("left ", "左"), ("right ", "右")] {
            if let Some(t) = en.strip_prefix(prefix).and_then(|b| self.by_en.get(b)) {
                return Some((
                    JaTerm {
                        name: format!("{side}{}", t.name),
                        synonyms: vec![],
                    },
                    Via::Side,
                ));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "concept id\trepresentation id\ten\tkanji\tkana\n\
        FMA3710\tBP8338\tvascular tree\tvascular tree\tvascular tree\n\
        FMA9611\tBP1\tfemur\t大腿骨\tだいたいこつ\n\
        FMA7203\tBP2\tkidney\t腎臓;ネフロン\tじんぞう\n\
        FMA23\tBP3\tphalanx of finger\t指骨|手の指節骨\tしこつ\n\
        FMA9611\tBP9\tfemur\t別名\tべつめい\n";

    fn lists() -> Lists {
        let mut l = Lists::default();
        l.add(SAMPLE).unwrap();
        l
    }

    #[test]
    fn english_copies_are_not_japanese() {
        assert!(!has_japanese("vascular tree"));
        assert!(!has_japanese("［T1-T12］"));
        assert!(has_japanese("胸椎［T1-T12］"));
        assert!(parse_row("vascular tree", "vascular tree").is_none());
        assert_eq!(lists().len(), 3);
    }

    #[test]
    fn first_name_wins_rest_are_synonyms() {
        let t = parse_row("指骨|手の指節骨", "しこつ").unwrap();
        assert_eq!(t.name, "指骨");
        assert_eq!(t.synonyms, ["手の指節骨", "しこつ"]);
        // Aynı FMA ikinci kez: ilk kayıt kalır.
        assert_eq!(
            lists().resolve(&["FMA9611"], None).unwrap().0.name,
            "大腿骨"
        );
    }

    #[test]
    fn resolve_order() {
        let l = lists();
        assert_eq!(l.resolve(&["FMA0", "FMA7203"], None).unwrap().1, Via::Fma);
        let (t, via) = l.resolve(&["BH:X"], Some("femur")).unwrap();
        assert_eq!((t.name.as_str(), via), ("大腿骨", Via::English));
        let (t, via) = l.resolve(&[], Some("left femur")).unwrap();
        assert_eq!((t.name.as_str(), via), ("左大腿骨", Via::Side));
        assert_eq!(
            l.resolve(&[], Some("right kidney")).unwrap().0.name,
            "右腎臓"
        );
        assert!(l.resolve(&[], Some("left humerus")).is_none());
    }
}
