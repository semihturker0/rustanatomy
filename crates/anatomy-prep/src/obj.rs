//! BodyParts3D OBJ dosyasını okur (biçim: docs/veri-kaynaklari.md 1.1).
//!
//! Her dosya: 14 satırlık `#` başlığı, sonra `v`, `vn`, yalnız üçgen `f a//a b//b c//c`.
//! Kaynak koordinatlar: mm, Z yukarı, ön -Y, vücudun sağı -X.
//! glTF: metre, Y yukarı, ön +Z. Dönüşüm (x, y, z) -> (x, z, -y) / 1000 bir dönmedir (yansıma değil),
//! bu yüzden üçgen sarım yönü ve normaller bozulmaz; sağ taraf yine -X'te kalır.

use anyhow::{bail, Context, Result};

#[derive(Debug, Clone, Default)]
pub struct ObjPart {
    /// Dosya adından: `FJ1423M`.
    pub file_id: String,
    /// Başlıktaki `Concept ID`. 17 dosyada boş; o zaman None.
    pub concept: Option<String>,
    /// glTF koordinatlarında (metre, Y yukarı).
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    /// Köşe başına ortam gölgelemesi çarpanı (0 karanlık .. 1 açık); boşsa yazılmaz. `ao.rs`.
    pub ao: Vec<f32>,
}

impl ObjPart {
    pub fn triangles(&self) -> usize {
        self.indices.len() / 3
    }

    /// (min, max) glTF koordinatlarında.
    pub fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        bounds(&self.positions)
    }
}

pub fn bounds(points: &[[f32; 3]]) -> ([f32; 3], [f32; 3]) {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for p in points {
        for i in 0..3 {
            min[i] = min[i].min(p[i]);
            max[i] = max[i].max(p[i]);
        }
    }
    (min, max)
}

/// mm, Z yukarı -> m, Y yukarı. Bölme: 1000 mm tam 1.0 m olsun (x * 0.001 f32'de tam değil).
fn to_gltf(x: f32, y: f32, z: f32, div: f32) -> [f32; 3] {
    [x / div, z / div, -y / div]
}

pub fn parse(file_id: &str, text: &str) -> Result<ObjPart> {
    let concept = header_value(text, "Concept ID")
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    if let Some(id) = header_value(text, "File ID") {
        if id != file_id {
            bail!("{file_id}: başlıktaki File ID farklı ({id})");
        }
    }

    let (models, _materials) = tobj::load_obj_buf(
        &mut text.as_bytes(),
        &tobj::GPU_LOAD_OPTIONS,
        // Dosyalarda mtllib yok; usemtl tobj'da yalnız uyarı üretir. Bu kapanış hiç çağrılmaz.
        |_| Err(tobj::LoadError::OpenFileFailed),
    )
    .with_context(|| format!("{file_id}: OBJ okunamadı"))?;

    let mut part = ObjPart {
        file_id: file_id.to_owned(),
        concept,
        ..Default::default()
    };
    for m in models {
        let mesh = m.mesh;
        if mesh.normals.len() != mesh.positions.len() {
            bail!("{file_id}: normal sayısı konumla eşleşmiyor");
        }
        let base = part.positions.len() as u32;
        part.positions.extend(
            mesh.positions
                .as_chunks::<3>()
                .0
                .iter()
                .map(|p| to_gltf(p[0], p[1], p[2], 1000.0)),
        );
        part.normals.extend(
            mesh.normals
                .as_chunks::<3>()
                .0
                .iter()
                .map(|n| normalize(to_gltf(n[0], n[1], n[2], 1.0))),
        );
        part.indices.extend(mesh.indices.iter().map(|i| i + base));
    }
    if part.indices.is_empty() {
        bail!("{file_id}: üçgen yok");
    }
    Ok(part)
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 0.0 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0, 1.0, 0.0]
    }
}

/// `# Anahtar : değer` başlık satırını bulur.
fn header_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .take_while(|l| l.starts_with('#'))
        .filter_map(|l| l.trim_start_matches('#').split_once(':'))
        .find(|(k, _)| k.trim() == key)
        .map(|(_, v)| v.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "#\n# File ID : FJ1\n# Concept ID : FMA7\n# English name : x\n#\n\
        v 1000 2000 3000\nv 0 0 0\nv 1000 0 0\nvn 0 0 2\nvn 0 0 1\nvn 0 0 1\n\
        g FJ1\nusemtl bp3d\nf 1//1 2//2 3//3\n";

    #[test]
    fn reads_header_and_converts_axes() {
        let p = parse("FJ1", SAMPLE).unwrap();
        assert_eq!(p.concept.as_deref(), Some("FMA7"));
        assert_eq!(p.triangles(), 1);
        // (1000, 2000, 3000) mm -> (1, 3, -2) m
        assert!(p.positions.contains(&[1.0, 3.0, -2.0]));
        // Z yukarı normal -> Y yukarı, birim uzunluk
        assert!(p.normals.iter().all(|n| *n == [0.0, 1.0, 0.0]));
    }

    #[test]
    fn empty_concept_is_none() {
        let p = parse("FJ1", &SAMPLE.replace("FMA7", "")).unwrap();
        assert_eq!(p.concept, None);
    }

    #[test]
    fn rejects_mismatched_file_id() {
        assert!(parse("FJ2", SAMPLE).is_err());
    }

    #[test]
    fn rotation_keeps_handedness() {
        // Sağ el kuralı: X ekseni x Y ekseni = Z ekseni; dönüşümden sonra da öyle kalmalı.
        let (x, y, z) = (
            to_gltf(1., 0., 0., 1.),
            to_gltf(0., 1., 0., 1.),
            to_gltf(0., 0., 1., 1.),
        );
        let cross = [
            x[1] * y[2] - x[2] * y[1],
            x[2] * y[0] - x[0] * y[2],
            x[0] * y[1] - x[1] * y[0],
        ];
        assert_eq!(cross, z);
    }
}
