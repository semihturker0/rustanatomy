//! Japonca arayüz fontu: Noto Sans JP Regular'ın (SIL OFL 1.1; docs/lisans-atif.md) yalnız kullanılan
//! karakterlerini içeren alt kümesi -> `assets/fonts/ja.otf` + lisans `assets/fonts/OFL.txt`.
//!
//! Kaynak dosyaya bakılarak doğrulanan (13 Ara 2026): OpenType, CID anahtarlı CFF (`Sans2.004`), ad tablosunda
//! "Copyright 2014-2021 Adobe (http://www.adobe.com/). Noto is a trademark of Google Inc."; ayrılmış font adı
//! (Reserved Font Name) yok. Alt küme `skera` ile (cmap korunur; egui karakteri cmap'ten bulur).

use anyhow::{anyhow, ensure, Context, Result};
use read_fonts::{collections::IntSet, types::NameId, FontRef, TableProvider};
use std::path::Path;

/// Kaynak font, `data/raw` altında (scripts/fetch-data.sh).
pub const SOURCE: &str = "noto-sans-jp/NotoSansJP-Regular.otf";
pub const LICENSE: &str = "noto-sans-jp/LICENSE";

/// Her zaman eklenen aralıklar: kana (aramada yazılan okunuşlar), CJK noktalama, tam genişlikli biçimler.
const ALWAYS: [(u32, u32); 4] = [
    (0x3000, 0x303F),
    (0x3040, 0x309F),
    (0x30A0, 0x30FF),
    (0xFF00, 0xFFEF),
];

/// Alt küme: `text` içindeki ASCII dışı karakterler + `ALWAYS`. Fontta olmayan karakterler sayılıp döner.
pub fn subset(font_bytes: &[u8], text: &str) -> Result<(Vec<u8>, usize, Vec<char>)> {
    let font = FontRef::new(font_bytes).map_err(|e| anyhow!("font okunamadı: {e}"))?;
    let cmap = font.cmap().map_err(|e| anyhow!("cmap yok: {e}"))?;
    let mut wanted: IntSet<u32> = IntSet::empty();
    for c in text.chars().filter(|c| !c.is_ascii()) {
        wanted.insert(c as u32);
    }
    for (a, b) in ALWAYS {
        for u in a..=b {
            wanted.insert(u);
        }
    }
    let mut missing: Vec<char> = text
        .chars()
        .filter(|c| !c.is_ascii() && !c.is_whitespace() && cmap.map_codepoint(*c).is_none())
        .collect();
    missing.sort_unstable();
    missing.dedup();
    let plan = skera::Plan::new(
        &IntSet::empty(),
        &wanted,
        &font,
        skera::SubsetFlags::default(),
        &skera::DEFAULT_DROP_TABLES.iter().copied().collect(),
        &IntSet::all(),
        &skera::DEFAULT_LAYOUT_FEATURES.iter().copied().collect(),
        // Ad kayıtları 0-6 (telif notu dahil: OFL şartı 2).
        &(0..=6).map(NameId::from).collect(),
        &[0x0409].into_iter().collect(),
    );
    let out = skera::subset_font(&font, &plan).map_err(|e| anyhow!("alt küme: {e:?}"))?;
    let n = FontRef::new(&out)
        .map_err(|e| anyhow!("alt küme okunamadı: {e}"))?
        .maxp()
        .map_err(|e| anyhow!("maxp: {e}"))?
        .num_glyphs() as usize;
    Ok((out, n, missing))
}

/// `assets/fonts/ja.otf` ve `OFL.txt` yazar; rapor satırı döner.
pub fn write(raw_root: &Path, out: &Path, text: &str) -> Result<String> {
    let src = raw_root.join(SOURCE);
    let bytes = std::fs::read(&src)
        .with_context(|| format!("{} yok (scripts/fetch-data.sh)", src.display()))?;
    let license = std::fs::read_to_string(raw_root.join(LICENSE)).context("font lisansı yok")?;
    ensure!(
        license.contains("SIL Open Font License"),
        "font lisansı beklenmiyor"
    );
    let (font, glyphs, missing) = subset(&bytes, text)?;
    let dir = out.join("fonts");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("ja.otf"), &font)?;
    std::fs::write(
        dir.join("OFL.txt"),
        format!(
            "ja.otf: Noto Sans JP Regular (Sans2.004) karakter alt kümesi / character subset.\n\
             Copyright 2014-2021 Adobe (http://www.adobe.com/). Noto is a trademark of Google Inc.\n\n{license}"
        ),
    )?;
    Ok(format!(
        "font: ja.otf {} KB ({} glif; kaynak {} KB){}",
        font.len() / 1024,
        glyphs,
        bytes.len() / 1024,
        if missing.is_empty() {
            String::new()
        } else {
            format!(
                ", fontta olmayan karakter: {}",
                missing.iter().collect::<String>()
            )
        }
    ))
}

#[cfg(test)]
mod tests {
    /// Gerçek veriyle: `cargo test -p anatomy-prep -- --ignored font`.
    #[test]
    #[ignore]
    fn font_subset_keeps_cmap() {
        let raw = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/raw");
        let bytes = std::fs::read(raw.join(super::SOURCE)).unwrap();
        let (out, glyphs, missing) = super::subset(&bytes, "舌骨 大腿骨 日本語").unwrap();
        use read_fonts::TableProvider;
        let f = read_fonts::FontRef::new(&out).unwrap();
        let cmap = f.cmap().unwrap();
        for c in "舌骨大腿日本語あア".chars() {
            assert!(cmap.map_codepoint(c).is_some(), "{c} yok");
        }
        assert!(cmap.map_codepoint('鬱').is_none());
        assert!(missing.is_empty());
        println!("{} KB, {glyphs} glif", out.len() / 1024);
    }
}
