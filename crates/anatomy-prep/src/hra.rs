//! Human Reference Atlas (HRA v1.2) kadın organ GLB'lerini okur (docs/veri-kaynaklari.md 3.1).
//!
//! Dosyalara bakılarak doğrulanan biçim (7 Ara 2026, 6 dosya):
//! - metre, Y yukarı, tüm organlar ortak bir pelvis çerçevesinde (birbirine göre hizalı);
//! - düğümlerde dönüşüm yok; her mesh düğümü tek primitive, üçgen, u16 indeks, f32 konum;
//! - gömülü tek BIN tampon; bazı görünümlerde byteStride var (12 / 16);
//! - düğüm `extras`'ında `ontologyid` (FMA ya da UBERON) ve `label`; kimlikler tekil değil
//!   (sol ve sağ kemik dokusu aynı UBERON kodunu taşır), bu yüzden anahtar düğüm adıdır.
//!
//! Beklenmeyen bir şey görülürse (dönüşüm, sparse, başka tür) okuma durur: yanlış geometri üretmeyelim.
//! JSON doğrudan serde_json ile okunur: gltf-json `extras`'ı ancak ek özellikle verir.

use crate::obj::ObjPart;
use anyhow::{bail, ensure, Context, Result};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

/// Anahtar öneki: FMA id'lerle çakışmasın.
pub const KEY_PREFIX: &str = "HRA:";

/// Bir HRA düğümü. Mesh'i olanlar parçadır; olmayanlar (grup düğümleri) yalnız ad ve hiyerarşi verir.
pub struct HraNode {
    /// `HRA:<düğüm adı>`, ör. `HRA:VH_F_cervix`.
    pub key: String,
    /// İngilizce görünen ad.
    pub name: String,
    /// `extras.ontologyid`, ör. `FMA:7214` ya da `UBERON:0000002`.
    pub ontology: Option<String>,
    /// En yakın ata düğümün anahtarı.
    pub parent: Option<String>,
    /// En üstteki atanın anahtarı (ör. `HRA:VH_F_pelvis`): renk/materyal seçimi için.
    pub root: String,
    pub part: Option<ObjPart>,
}

pub fn read(path: &Path) -> Result<Vec<HraNode>> {
    let bytes = std::fs::read(path).with_context(|| format!("okunamadı: {}", path.display()))?;
    let (json, bin) =
        split_glb(&bytes).with_context(|| format!("GLB değil: {}", path.display()))?;
    let doc: Value = serde_json::from_slice(json)?;
    parse(&doc, bin).with_context(|| format!("beklenmeyen biçim: {}", path.display()))
}

fn parse(doc: &Value, bin: &[u8]) -> Result<Vec<HraNode>> {
    let nodes = doc["nodes"].as_array().context("nodes yok")?;
    ensure!(
        doc["buffers"]
            .as_array()
            .is_some_and(|b| b.len() == 1 && b[0].get("uri").is_none()),
        "tek gömülü tampon bekleniyordu"
    );

    // çocuk -> ebeveyn
    let mut parent_of: HashMap<usize, usize> = HashMap::new();
    for (i, n) in nodes.iter().enumerate() {
        for c in n["children"].as_array().into_iter().flatten() {
            parent_of.insert(c.as_u64().context("children")? as usize, i);
        }
    }
    let name_of = |i: usize| nodes[i]["name"].as_str().unwrap_or("node").to_owned();
    let key_of = |i: usize| format!("{KEY_PREFIX}{}", name_of(i));

    let mut out = Vec::with_capacity(nodes.len());
    for (i, n) in nodes.iter().enumerate() {
        for k in ["matrix", "translation", "rotation", "scale"] {
            ensure!(
                n.get(k).is_none(),
                "{}: düğüm dönüşümü ({k}) beklenmiyordu",
                name_of(i)
            );
        }
        let mut root = i;
        while let Some(&p) = parent_of.get(&root) {
            root = p;
        }
        let label = n["extras"]["label"].as_str();
        let part = match n["mesh"].as_u64() {
            Some(m) => Some(read_mesh(doc, bin, m as usize, &name_of(i), &key_of(i))?),
            None => None,
        };
        out.push(HraNode {
            key: key_of(i),
            name: display_name(&name_of(i), label),
            ontology: n["extras"]["ontologyid"].as_str().map(str::to_owned),
            parent: parent_of.get(&i).map(|&p| key_of(p)),
            root: key_of(root),
            part,
        });
    }
    Ok(out)
}

fn read_mesh(doc: &Value, bin: &[u8], mesh: usize, node: &str, key: &str) -> Result<ObjPart> {
    let prims = doc["meshes"][mesh]["primitives"]
        .as_array()
        .context("primitives yok")?;
    let mut part = ObjPart {
        file_id: node.to_owned(),
        concept: Some(key.to_owned()),
        ..Default::default()
    };
    for p in prims {
        ensure!(
            p["mode"].as_u64().unwrap_or(4) == 4,
            "{node}: yalnız üçgen destekleniyor"
        );
        let pos = read_vec3(
            doc,
            bin,
            p["attributes"]["POSITION"]
                .as_u64()
                .context("POSITION yok")? as usize,
        )?;
        let idx = read_indices(
            doc,
            bin,
            p["indices"].as_u64().context("indeks yok")? as usize,
        )?;
        ensure!(
            idx.len() % 3 == 0 && idx.iter().all(|&i| (i as usize) < pos.len()),
            "{node}: geçersiz indeks"
        );
        let base = part.positions.len() as u32;
        part.positions.extend(pos);
        part.indices.extend(idx.iter().map(|i| i + base));
    }
    // Normaller sonradan (weld + sadeleştirme sonrası) yeniden hesaplanır.
    Ok(part)
}

/// (bayt dilimi, eleman sayısı, adım) — accessor'ın baktığı veri.
fn accessor<'a>(
    doc: &Value,
    bin: &'a [u8],
    i: usize,
    ctype: u64,
    comps: usize,
    size: usize,
) -> Result<(&'a [u8], usize, usize)> {
    let a = &doc["accessors"][i];
    ensure!(a.get("sparse").is_none(), "sparse accessor desteklenmiyor");
    ensure!(
        a["componentType"].as_u64() == Some(ctype),
        "accessor {i}: bileşen türü {:?}",
        a["componentType"]
    );
    let count = a["count"].as_u64().context("count")? as usize;
    let v = &doc["bufferViews"][a["bufferView"].as_u64().context("bufferView")? as usize];
    ensure!(v["buffer"].as_u64() == Some(0), "tek tampon bekleniyordu");
    let stride = v["byteStride"]
        .as_u64()
        .map_or(comps * size, |s| s as usize);
    let start = v["byteOffset"].as_u64().unwrap_or(0) as usize
        + a["byteOffset"].as_u64().unwrap_or(0) as usize;
    let need = if count == 0 {
        0
    } else {
        (count - 1) * stride + comps * size
    };
    let data = bin
        .get(start..start + need)
        .context("accessor tamponun dışında")?;
    Ok((data, count, stride))
}

fn read_vec3(doc: &Value, bin: &[u8], i: usize) -> Result<Vec<[f32; 3]>> {
    ensure!(
        doc["accessors"][i]["type"] == "VEC3",
        "accessor {i}: VEC3 bekleniyordu"
    );
    let (data, count, stride) = accessor(doc, bin, i, 5126, 3, 4)?;
    let f = |o: usize| f32::from_le_bytes(data[o..o + 4].try_into().unwrap());
    Ok((0..count)
        .map(|k| {
            let o = k * stride;
            [f(o), f(o + 4), f(o + 8)]
        })
        .collect())
}

fn read_indices(doc: &Value, bin: &[u8], i: usize) -> Result<Vec<u32>> {
    let (ctype, size) = match doc["accessors"][i]["componentType"].as_u64() {
        Some(5121) => (5121, 1),
        Some(5123) => (5123, 2),
        Some(5125) => (5125, 4),
        other => bail!("accessor {i}: indeks türü {other:?}"),
    };
    let (data, count, stride) = accessor(doc, bin, i, ctype, 1, size)?;
    Ok((0..count)
        .map(|k| {
            let o = k * stride;
            match size {
                1 => data[o] as u32,
                2 => u16::from_le_bytes([data[o], data[o + 1]]) as u32,
                _ => u32::from_le_bytes(data[o..o + 4].try_into().unwrap()),
            }
        })
        .collect())
}

/// GLB kabını JSON ve BIN parçalarına ayırır.
fn split_glb(b: &[u8]) -> Result<(&[u8], &[u8])> {
    ensure!(b.len() >= 20 && &b[0..4] == b"glTF", "glTF imzası yok");
    let u32_at = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) as usize;
    ensure!(u32_at(4) == 2, "glTF 2 bekleniyordu");
    let json_len = u32_at(12);
    ensure!(&b[16..20] == b"JSON", "ilk parça JSON değil");
    let json = b.get(20..20 + json_len).context("kısa dosya")?;
    let o = 20 + json_len;
    ensure!(
        b.len() >= o + 8 && &b[o + 4..o + 8] == b"BIN\0",
        "BIN parçası yok"
    );
    let bin = b.get(o + 8..o + 8 + u32_at(o)).context("kısa BIN")?;
    Ok((json, bin))
}

/// Görünen ad: anlamlı `label` varsa o; doku türü gibi genel etiketlerde düğüm adından türetilir.
/// `VH_F_pubis_compact_bone_L` -> "left pubis compact bone".
fn display_name(node: &str, label: Option<&str>) -> String {
    if let Some(l) = label.filter(|l| !l.contains("tissue") && l.chars().any(char::is_alphabetic)) {
        return l.trim().to_owned();
    }
    let s = node
        .strip_prefix("VH_F_")
        .or_else(|| node.strip_prefix("VH_M_"))
        .unwrap_or(node);
    let mut words: Vec<&str> = s.split('_').filter(|w| !w.is_empty()).collect();
    let side = match words.last() {
        Some(&"L") => Some("left"),
        Some(&"R") => Some("right"),
        _ => None,
    };
    if side.is_some() {
        words.pop();
    }
    side.into_iter().chain(words).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_label_or_node() {
        assert_eq!(
            display_name("VH_F_cervix", Some("uterine cervix")),
            "uterine cervix"
        );
        assert_eq!(
            display_name("VH_F_pubis_compact_bone_L", Some("compact bone tissue")),
            "left pubis compact bone"
        );
        assert_eq!(display_name("VH_F_cornua", None), "cornua");
        assert_eq!(display_name("VH_F_cornua", Some("-")), "cornua"); // kaynakta böyle yazılmış
    }

    /// İki düğümlü (grup + tek üçgenli mesh) küçük bir GLB'yi elle kurup okur.
    #[test]
    fn reads_minimal_glb() {
        let mut bin = Vec::new();
        for f in [0f32, 0., 0., 1., 0., 0., 0., 1., 0.] {
            bin.extend(f.to_le_bytes());
        }
        for i in [0u16, 1, 2, 0] {
            bin.extend(i.to_le_bytes()); // son 0: 4 bayt hizalama dolgusu
        }
        let json = serde_json::json!({
            "asset": {"version": "2.0"},
            "buffers": [{"byteLength": bin.len()}],
            "bufferViews": [
                {"buffer": 0, "byteOffset": 0, "byteLength": 36},
                {"buffer": 0, "byteOffset": 36, "byteLength": 6}
            ],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"},
                {"bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR"}
            ],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}],
            "nodes": [
                {"name": "VH_F_group", "children": [1]},
                {"name": "VH_F_thing_R", "mesh": 0, "extras": {"ontologyid": "FMA:1", "label": "Thing"}}
            ]
        });
        let doc: Value = json;
        let nodes = parse(&doc, &bin).unwrap();
        assert_eq!(nodes.len(), 2);
        let n = &nodes[1];
        assert_eq!(n.key, "HRA:VH_F_thing_R");
        assert_eq!(n.name, "Thing");
        assert_eq!(n.ontology.as_deref(), Some("FMA:1"));
        assert_eq!(n.parent.as_deref(), Some("HRA:VH_F_group"));
        assert_eq!(n.root, "HRA:VH_F_group");
        let p = n.part.as_ref().unwrap();
        assert_eq!(
            (p.positions.len(), p.indices.as_slice()),
            (3, &[0u32, 1, 2][..])
        );
        assert!(nodes[0].part.is_none());
    }

    #[test]
    fn rejects_node_transform() {
        let doc = serde_json::json!({
            "buffers": [{"byteLength": 0}],
            "nodes": [{"name": "x", "scale": [2, 2, 2]}]
        });
        assert!(parse(&doc, &[]).is_err());
    }
}
