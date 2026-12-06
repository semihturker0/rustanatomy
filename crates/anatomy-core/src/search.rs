//! Terim araması: tüm dillerdeki adlar ve eş anlamlılar üzerinde, normalize edilmiş metinle.
//!
//! Normalleştirme öğrencinin klavyesini düşünür: büyük/küçük harf ve Türkçe karakterler fark
//! etmez ("kalca" -> "Kalça", "ILIAK" -> "iliak"). Japonca olduğu gibi kalır.

use crate::{FmaId, TermTable};
use std::collections::HashMap;

/// Aramada karşılaştırılacak biçim: küçük harf, Türkçe harfler ASCII'ye katlanmış,
/// noktalama boşluğa çevrilmiş, boşluklar tekleştirilmiş.
pub fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        // Rust'ın to_lowercase'i 'İ'yi "i" + birleşik nokta yapar; önce elle katla.
        let folded = match c {
            'İ' | 'I' | 'ı' | 'î' | 'Î' => 'i',
            'Ç' | 'ç' => 'c',
            'Ğ' | 'ğ' => 'g',
            'Ö' | 'ö' => 'o',
            'Ş' | 'ş' => 's',
            'Ü' | 'ü' | 'û' | 'Û' => 'u',
            'â' | 'Â' => 'a',
            '\u{0307}' => continue, // birleşik üst nokta
            c if c.is_alphanumeric() => {
                out.extend(c.to_lowercase());
                continue;
            }
            _ => ' ',
        };
        out.push(folded);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

struct Entry {
    id: FmaId,
    /// Normalize edilmiş adlar ve eş anlamlılar (tüm diller, tekil).
    keys: Vec<String>,
}

/// Önceden normalize edilmiş arama dizini.
#[derive(Default)]
pub struct SearchIndex {
    entries: Vec<Entry>,
}

impl SearchIndex {
    pub fn build(table: &TermTable) -> Self {
        let mut by_id: HashMap<&FmaId, Vec<String>> = HashMap::new();
        for (id, _lang, term) in table.iter() {
            let keys = by_id.entry(id).or_default();
            for s in std::iter::once(&term.name).chain(&term.synonyms) {
                let k = normalize(s);
                if !k.is_empty() && !keys.contains(&k) {
                    keys.push(k);
                }
            }
        }
        let mut entries: Vec<Entry> = by_id
            .into_iter()
            .map(|(id, keys)| Entry {
                id: id.clone(),
                keys,
            })
            .collect();
        entries.sort_by(|a, b| a.id.cmp(&b.id)); // sonuç sırası belirli olsun
        SearchIndex { entries }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// En iyi `limit` sonuç. Sıra: tam eşleşme, baştan eşleşme, kelime başı, içinde geçen;
    /// eşitlikte kısa ad önce. Çok kelimeli sorguda her kelime aynı adda geçmeli.
    pub fn query(&self, q: &str, limit: usize) -> Vec<&FmaId> {
        let q = normalize(q);
        if q.is_empty() {
            return Vec::new();
        }
        let tokens: Vec<&str> = q.split(' ').collect();
        let mut hits: Vec<((u8, usize), &FmaId)> = self
            .entries
            .iter()
            .filter_map(|e| {
                e.keys
                    .iter()
                    .filter_map(|k| score(k, &q, &tokens))
                    .min()
                    .map(|s| (s, &e.id))
            })
            .collect();
        hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(b.1)));
        hits.into_iter().take(limit).map(|(_, id)| id).collect()
    }
}

/// Küçük daha iyi: (eşleşme türü, ad uzunluğu).
fn score(key: &str, q: &str, tokens: &[&str]) -> Option<(u8, usize)> {
    if !tokens.iter().all(|t| key.contains(t)) {
        return None;
    }
    let kind = if key == q {
        0
    } else if key.starts_with(q) {
        1
    } else if key.split(' ').any(|w| w.starts_with(tokens[0])) {
        2
    } else {
        3
    };
    Some((kind, key.chars().count()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Lang, Term};

    fn table(rows: &[(&str, Lang, &str, &[&str])]) -> TermTable {
        let mut t = TermTable::default();
        for (id, lang, name, syn) in rows {
            t.insert(
                FmaId((*id).into()),
                *lang,
                Term {
                    name: (*name).into(),
                    synonyms: syn.iter().map(|s| s.to_string()).collect(),
                },
            );
        }
        t
    }

    fn ids(v: Vec<&FmaId>) -> Vec<&str> {
        v.into_iter().map(|i| i.0.as_str()).collect()
    }

    #[test]
    fn normalizes_turkish_and_case() {
        assert_eq!(normalize("Kalça Kemiği"), "kalca kemigi");
        assert_eq!(normalize("İLİAK  kemik"), "iliak kemik");
        assert_eq!(normalize("IŞIK"), "isik");
        assert_eq!(normalize("right-femur (bone)"), "right femur bone");
        assert_eq!(normalize("大腿骨"), "大腿骨");
    }

    #[test]
    fn ranks_exact_prefix_word_contains() {
        let t = table(&[
            ("FMA1", Lang::En, "femur", &[]),
            ("FMA2", Lang::En, "femoral artery", &[]),
            ("FMA3", Lang::En, "right femur", &[]),
            ("FMA4", Lang::En, "head of femur", &[]),
            ("FMA5", Lang::En, "humerus", &[]),
        ]);
        let idx = SearchIndex::build(&t);
        assert_eq!(ids(idx.query("femur", 10)), ["FMA1", "FMA3", "FMA4"]);
        assert_eq!(ids(idx.query("fem", 10)), ["FMA1", "FMA2", "FMA3", "FMA4"]);
        assert_eq!(ids(idx.query("fem", 2)).len(), 2);
        assert!(idx.query("   ", 10).is_empty());
    }

    #[test]
    fn searches_all_languages_and_synonyms() {
        let t = table(&[
            ("FMA1", Lang::En, "hip bone", &[]),
            ("FMA1", Lang::Tr, "kalça kemiği", &["os coxae"]),
            ("FMA2", Lang::En, "heart", &[]),
        ]);
        let idx = SearchIndex::build(&t);
        assert_eq!(idx.len(), 2);
        assert_eq!(ids(idx.query("kalca", 10)), ["FMA1"]);
        assert_eq!(ids(idx.query("coxae", 10)), ["FMA1"]);
        assert_eq!(ids(idx.query("bone hip", 10)), ["FMA1"]); // kelime sırası önemsiz
        assert!(idx.query("liver", 10).is_empty());
    }
}
