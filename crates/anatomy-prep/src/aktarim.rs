//! Anatomi aktarımı için dışa yazma (22 Ara 2026): yalnız `RUSTANATOMY_AKTARIM_DISA=<klasör>` verilince çalışır,
//! hattın çıktısını değiştirmez. Aktarımın kendisi (erkek kas setini tek bir hacim deformasyonuyla kadın iskeleti ve
//! derisine giydirmek; Ali-Hamadi vd. 2013) şimdilik `scripts/aktarim/` altında Python/GPU'da denenir.
//!
//! Yazılanlar (`cache.rs` biçimi, yerleştirilmiş çerçeve, glTF metre):
//! - `kemik-erkek.bin`: çapa başına (anahtar = çapa adı) erkek kemik köşeleri (sadeleştirilmiş, hattın kullandığı).
//! - `kemik-kadin.bin`: çapa başına kadın kemik(ler)i + varsa görüş alanı dışı dolgu.
//! - `benzerlik.tsv`: çapa adı, ölçek, R (satır satır 9 sayı), t (3 sayı); `fit_anchors` sonucu.
//! - `erkek.bin`: erkek kasları (tümü, bacak dahil), iskeleti ve derisi (anahtar = FMA, sistem = dosya kökü).

use crate::adapt::Anchor;
use crate::cache;
use crate::icp::Similarity;
use crate::obj::ObjPart;
use anatomy_core::System;
use anyhow::Result;
use std::collections::BTreeMap;
use std::path::Path;

fn merged(ps: &[&ObjPart]) -> ObjPart {
    let mut m = ObjPart::default();
    for p in ps {
        let base = m.positions.len() as u32;
        m.positions.extend(&p.positions);
        m.indices.extend(p.indices.iter().map(|i| i + base));
    }
    m
}

pub fn write(
    dir: &Path,
    anchors: &[Anchor],
    fitted: &[Similarity],
    groups: &BTreeMap<System, BTreeMap<String, Vec<&ObjPart>>>,
    female: &dyn Fn(&str) -> Option<ObjPart>,
) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let male = |fma: &str| -> Vec<&ObjPart> {
        groups.values().filter_map(|g| g.get(fma)).flat_map(|v| v.iter().copied()).collect()
    };
    let mut km = Vec::new();
    let mut kf = Vec::new();
    let mut tsv = String::from("ad\tolcek\tr00\tr01\tr02\tr10\tr11\tr12\tr20\tr21\tr22\tt0\tt1\tt2\n");
    for (a, s) in anchors.iter().zip(fitted) {
        let mp: Vec<&ObjPart> = a.male.iter().flat_map(|f| male(f)).collect();
        let fp: Vec<ObjPart> = a.female.iter().chain(a.fill.iter()).filter_map(|k| female(k)).collect();
        km.push((a.name.clone(), merged(&mp)));
        kf.push((a.name.clone(), merged(&fp.iter().collect::<Vec<_>>())));
        let r = s.rot;
        let nums: Vec<String> = std::iter::once(s.scale)
            .chain(r.iter().flatten().copied())
            .chain(s.trans)
            .map(|x| format!("{x:.9}"))
            .collect();
        tsv.push_str(&format!("{}\t{}\n", a.name, nums.join("\t")));
    }
    let put = |name: &str, v: &[(String, ObjPart)], sys: &str| -> Result<usize> {
        cache::write_parts(
            &dir.join(name),
            v.iter().map(|(k, p)| (k.as_str(), sys, p.positions.as_slice(), p.indices.as_slice())),
        )
    };
    put("kemik-erkek.bin", &km, "kemik")?;
    put("kemik-kadin.bin", &kf, "kemik")?;
    std::fs::write(dir.join("benzerlik.tsv"), tsv)?;
    let mut all: Vec<(String, String, ObjPart)> = Vec::new();
    for (sys, g) in groups {
        for (fma, ps) in g {
            if matches!(sys, System::Muscular | System::Skeletal) || fma == "FMA7163" {
                all.push((fma.clone(), sys.file_stem().to_owned(), merged(ps)));
            }
        }
    }
    let n = cache::write_parts(
        &dir.join("erkek.bin"),
        all.iter().map(|(k, s, p)| (k.as_str(), s.as_str(), p.positions.as_slice(), p.indices.as_slice())),
    )?;
    println!("aktarım dışa yazıldı: {} çapa, {n} erkek parçası -> {}", anchors.len(), dir.display());
    Ok(())
}

/// Taşma düzeltmesi (22 Ara 2026, `scripts/aktarim/tasma.py`): `RUSTANATOMY_TASMA=<dosya>` (cache biçimi) verilmişse anahtarı
/// eşleşen parçaların köşe konumlarını döndürür. Köşe sayısı tutmazsa hata (dosya başka bir hattan).
pub fn tasma_haritasi(degisken: &str) -> Result<BTreeMap<String, Vec<[f32; 3]>>> {
    match std::env::var_os(degisken) {
        Some(p) if !p.is_empty() => {
            Ok(cache::read_parts(Path::new(&p))?.into_iter().map(|c| (c.key, c.positions)).collect())
        }
        _ => Ok(BTreeMap::new()),
    }
}

/// Birleştirilmiş (FMA başına) düzeltilmiş konumları OBJ parçalarına geri böler (birleştirme sırası `merged` ile aynı).
pub fn bol(ps: &[&ObjPart], pos: &[[f32; 3]], ad: &str) -> Result<Vec<ObjPart>> {
    let n: usize = ps.iter().map(|p| p.positions.len()).sum();
    anyhow::ensure!(n == pos.len(), "taşma düzeltmesi: {ad} köşe sayısı uyuşmuyor ({n} / {})", pos.len());
    let mut o = 0;
    Ok(ps
        .iter()
        .map(|p| {
            let mut q = (*p).clone();
            q.positions = pos[o..o + p.positions.len()].to_vec();
            q.normals = crate::simplify::normals(&q.positions, &q.indices);
            o += p.positions.len();
            q
        })
        .collect())
}
