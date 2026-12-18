//! BodyParts3D 4.0 metin dosyalarını okur.
//!
//! Biçimler docs/veri-kaynaklari.md 1.1'de: sekme ile ayrılmış, ilk satır başlık.
//! Başlık beklenenden farklıysa okuma durur: sürüm değişmiş olabilir, sessizce yanlış veri üretmeyelim.

use anyhow::{bail, Context, Result};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

/// BodyParts3D'nin iki sınıflandırması.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tree {
    /// "bir türüdür": femur bir kemiktir.
    Isa,
    /// "parçasıdır": femur sağ uyluğun parçasıdır.
    PartOf,
}

impl Tree {
    /// Dosya adlarının ön eki: `isa_parts_list_e.txt`, `partof_parts_list_e.txt` ...
    pub fn prefix(self) -> &'static str {
        match self {
            Tree::Isa => "isa",
            Tree::PartOf => "partof",
        }
    }
}

/// Bir sınıflandırmanın okunmuş hâli.
#[derive(Debug, Default)]
pub struct TreeData {
    /// FMA id -> İngilizce ad (parts list).
    pub names: HashMap<String, String>,
    /// FMA id -> o kavramı oluşturan tüm OBJ dosya kimlikleri (FJ...), alt kavramlar dahil.
    pub elements: HashMap<String, HashSet<String>>,
    /// FMA id -> ebeveyn FMA id (inclusion_relation; tek ebeveynli ağaç).
    pub parent: HashMap<String, String>,
}

impl TreeData {
    /// `concept` kavramı `file` OBJ'sini içeriyor mu?
    pub fn contains(&self, concept: &str, file: &str) -> bool {
        self.elements.get(concept).is_some_and(|s| s.contains(file))
    }

    /// Verideki tüm OBJ dosya kimlikleri.
    pub fn all_files(&self) -> HashSet<&str> {
        self.elements
            .values()
            .flatten()
            .map(String::as_str)
            .collect()
    }

    /// `file` OBJ'sini içeren en dar kavram (en az OBJ'li). Eşitlikte küçük FMA id seçilir.
    pub fn narrowest_concept(&self, file: &str) -> Option<&str> {
        self.elements
            .iter()
            .filter(|(_, set)| set.contains(file))
            .min_by(|a, b| a.1.len().cmp(&b.1.len()).then_with(|| a.0.cmp(b.0)))
            .map(|(c, _)| c.as_str())
    }
}

/// İki sınıflandırma birlikte.
#[derive(Debug, Default)]
pub struct Bp3d {
    pub isa: TreeData,
    pub partof: TreeData,
}

impl Bp3d {
    pub fn tree(&self, t: Tree) -> &TreeData {
        match t {
            Tree::Isa => &self.isa,
            Tree::PartOf => &self.partof,
        }
    }

    /// `<dir>/{isa,partof}_{parts_list_e,element_parts}.txt` dosyalarını okur.
    pub fn load(dir: &Path) -> Result<Self> {
        Ok(Bp3d {
            isa: load_tree(dir, Tree::Isa)?,
            partof: load_tree(dir, Tree::PartOf)?,
        })
    }
}

fn load_tree(dir: &Path, tree: Tree) -> Result<TreeData> {
    let p = tree.prefix();
    let mut data = TreeData::default();

    let path = dir.join(format!("{p}_parts_list_e.txt"));
    for row in read_tsv(&path, &["concept id", "representation id", "en"])? {
        data.names.insert(row[0].clone(), row[2].clone());
    }

    let path = dir.join(format!("{p}_element_parts.txt"));
    for row in read_tsv(&path, &["concept id", "name", "element file id"])? {
        data.elements
            .entry(row[0].clone())
            .or_default()
            .insert(row[2].clone());
    }

    for (right, left) in fix_mirrored_sides(&mut data) {
        eprintln!(
            "BodyParts3D {p}: {right} / {left} dosyaları ters eşlenmiş, çevrildi (sağ = M'siz OBJ)"
        );
    }

    let path = dir.join(format!("{p}_inclusion_relation_list.txt"));
    for row in read_tsv(
        &path,
        &["parent id", "parent name", "child id", "child name"],
    )? {
        if let Some(old) = data.parent.insert(row[2].clone(), row[0].clone()) {
            bail!(
                "{}: {} iki ebeveynli ({old}, {})",
                path.display(),
                row[2],
                row[0]
            );
        }
    }
    Ok(data)
}

/// BodyParts3D'de sol yapıların OBJ'si sağınkinin aynasıdır ve adı `M` ile biter (`FJ1501` sağ, `FJ1501M` sol):
/// tek dosyalı "right ..." kavramlarından 609'u M'siz, 188 "left ..." M'li. Tek istisna flexor pollicis brevis
/// (FMA37388 sağ -> FJ1469M, FMA37389 sol -> FJ1469): FJ1469 x < 0'da, yani sağ elde (sağ radius FJ3349 da x < 0),
/// aynı elin süperfisyal başı (FMA65198, FJ1514) ve opponens pollicis (FMA37390, FJ1501) M'siz. Bu tür çiftleri çevirir:
/// "right" adlı kavramın tek dosyası `XM` ve "left" adlı kavramınki `X` ise dosyalar yer değiştirir. (sağ, sol) döner.
fn fix_mirrored_sides(data: &mut TreeData) -> Vec<(String, String)> {
    let single = |c: &str| -> Option<String> {
        let s = data.elements.get(c)?;
        (s.len() == 1).then(|| s.iter().next().unwrap().clone())
    };
    let named = |c: &str, side: &str| {
        data.names
            .get(c)
            .is_some_and(|n| n.split(' ').any(|w| w == side))
    };
    let mut by_file: HashMap<String, String> = HashMap::new();
    for c in data.elements.keys() {
        if let Some(f) = single(c) {
            if named(c, "left") {
                by_file.insert(f, c.clone());
            }
        }
    }
    let mut swaps = Vec::new();
    for c in data.elements.keys() {
        let Some(f) = single(c) else { continue };
        let Some(base) = f.strip_suffix('M') else {
            continue;
        };
        if !named(c, "right") {
            continue;
        }
        if let Some(l) = by_file.get(base) {
            swaps.push((c.clone(), l.clone()));
        }
    }
    swaps.sort();
    for (r, l) in &swaps {
        let fr = data.elements.remove(r).unwrap();
        let fl = data.elements.remove(l).unwrap();
        data.elements.insert(r.clone(), fl);
        data.elements.insert(l.clone(), fr);
    }
    swaps
}

/// Dosyayı oku, başlığı doğrula, kalan satırları sütunlara böl.
pub fn read_tsv(path: &Path, header: &[&str]) -> Result<Vec<Vec<String>>> {
    let text =
        fs::read_to_string(path).with_context(|| format!("okunamadı: {}", path.display()))?;
    parse_tsv(&text, header).with_context(|| format!("biçim hatası: {}", path.display()))
}

fn parse_tsv(text: &str, header: &[&str]) -> Result<Vec<Vec<String>>> {
    let mut lines = text.lines().map(|l| l.trim_end_matches('\r'));
    let Some(first) = lines.next() else {
        bail!("dosya boş")
    };
    let got: Vec<&str> = first.split('\t').collect();
    if got != header {
        bail!("başlık beklenen {header:?}, bulunan {got:?}");
    }
    let mut rows = Vec::new();
    for (i, line) in lines.enumerate() {
        if line.is_empty() {
            continue;
        }
        let cols: Vec<String> = line.split('\t').map(str::to_owned).collect();
        if cols.len() != header.len() {
            bail!(
                "satır {}: {} sütun, beklenen {}",
                i + 2,
                cols.len(),
                header.len()
            );
        }
        rows.push(cols);
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: &[&str] = &["concept id", "name", "element file id"];

    #[test]
    fn parses_rows() {
        let rows = parse_tsv("concept id\tname\telement file id\nFMA1\ta\tFJ1\r\n\n", H).unwrap();
        assert_eq!(rows, vec![vec!["FMA1", "a", "FJ1"]]);
    }

    #[test]
    fn swaps_mirrored_sides() {
        let mut d = TreeData::default();
        for (c, n, f) in [
            ("FMA1", "right x", "FJ1M"),
            ("FMA2", "left x", "FJ1"),
            ("FMA3", "right y", "FJ2"),
            ("FMA4", "left y", "FJ2M"),
            ("FMA5", "x", "FJ1"),
        ] {
            d.names.insert(c.into(), n.into());
            d.elements.entry(c.into()).or_default().insert(f.into());
        }
        d.elements.get_mut("FMA5").unwrap().insert("FJ1M".into());
        assert_eq!(
            fix_mirrored_sides(&mut d),
            vec![("FMA1".into(), "FMA2".into())]
        );
        assert!(d.contains("FMA1", "FJ1") && d.contains("FMA2", "FJ1M"));
        assert!(d.contains("FMA3", "FJ2") && d.contains("FMA4", "FJ2M"));
        assert_eq!(d.elements["FMA5"].len(), 2);
    }

    /// Gerçek veriyle: `cargo test --release -p anatomy-prep -- --ignored bp3d_real_fpb`.
    #[test]
    #[ignore]
    fn bp3d_real_fpb() {
        let d =
            Bp3d::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/raw/bodyparts3d"))
                .unwrap();
        assert!(d.isa.contains("FMA37388", "FJ1469") && d.isa.contains("FMA37389", "FJ1469M"));
        assert!(d.isa.contains("FMA65198", "FJ1514") && d.isa.contains("FMA37390", "FJ1501"));
    }

    #[test]
    fn rejects_wrong_header() {
        assert!(parse_tsv("id\tname\tfile\n", H).is_err());
    }

    #[test]
    fn rejects_short_row() {
        let err = parse_tsv("concept id\tname\telement file id\nFMA1\ta\n", H).unwrap_err();
        assert!(err.to_string().contains("satır 2"));
    }
}
