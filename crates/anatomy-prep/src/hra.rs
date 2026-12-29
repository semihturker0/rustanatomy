//! Human Reference Atlas kadın seti GLB'lerini okur (docs/veri-kaynaklari.md 3).
//!
//! Dosyalara bakılarak doğrulanan biçim (7 Ara 2026, 44 dosya):
//! - metre, Y yukarı, +Z ön; tüm organlar ortak beden çerçevesinde (birbirine göre hizalı);
//! - düğüm dönüşümü yalnız iki dosyada (omentum, epiploik ek: öteleme + tekdüze ölçek). Uygulanınca
//!   organ yerine oturuyor (omentum bağırsakların önüne); uygulanmazsa karaciğerin arkasında kalıyor;
//! - her mesh düğümü tek primitive, üçgen, u16/u32 indeks, f32 konum;
//! - gömülü tek BIN tampon; bazı görünümlerde byteStride var (12 / 16);
//! - düğüm `extras`'ında `ontologyid` (FMA ya da UBERON) ve `label`; kimlikler tekil değil
//!   (sol ve sağ kemik dokusu aynı UBERON kodunu taşır), bu yüzden anahtar düğüm adıdır.
//!
//! Beklenmeyen bir şey görülürse (sparse, başka tür) okuma durur: yanlış geometri üretmeyelim.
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

    let local = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| local_matrix(n).with_context(|| name_of(i)))
        .collect::<Result<Vec<_>>>()?;

    let mut out = Vec::with_capacity(nodes.len());
    for (i, n) in nodes.iter().enumerate() {
        // Dünya matrisi = kökten bu düğüme yerel matrislerin çarpımı.
        let mut world = local[i];
        let mut a = i;
        while let Some(&p) = parent_of.get(&a) {
            world = mul(&local[p], &world);
            a = p;
        }
        let label = n["extras"]["label"].as_str();
        let part = match n["mesh"].as_u64() {
            Some(m) => {
                let mut part = read_mesh(doc, bin, m as usize, &name_of(i), &key_of(i))?;
                if world != IDENTITY {
                    transform(&mut part, &world);
                }
                Some(part)
            }
            None => None,
        };
        let (label, ontology) = fix_label(&name_of(i), label, n["extras"]["ontologyid"].as_str());
        out.push(HraNode {
            key: key_of(i),
            name: display_name(&name_of(i), label),
            ontology,
            parent: parent_of.get(&i).map(|&p| key_of(p)),
            part,
        });
    }
    Ok(out)
}

/// 4x4 matris, satır öncelikli: `m[satır][sütun]`.
type Mat4 = [[f64; 4]; 4];

const IDENTITY: Mat4 = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

fn mul(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut m = [[0.0; 4]; 4];
    for (r, row) in m.iter_mut().enumerate() {
        for (c, x) in row.iter_mut().enumerate() {
            *x = (0..4).map(|k| a[r][k] * b[k][c]).sum();
        }
    }
    m
}

/// glTF düğümünün yerel matrisi: `matrix` (sütun öncelikli) ya da T * R * S.
fn local_matrix(n: &Value) -> Result<Mat4> {
    let nums = |k: &str, len: usize| -> Result<Option<Vec<f64>>> {
        let Some(v) = n.get(k).filter(|v| !v.is_null()) else {
            return Ok(None);
        };
        let a: Vec<f64> = v
            .as_array()
            .with_context(|| format!("{k} dizi değil"))?
            .iter()
            .map(|x| x.as_f64().with_context(|| format!("{k}: sayı değil")))
            .collect::<Result<_>>()?;
        ensure!(a.len() == len, "{k}: {len} sayı bekleniyordu");
        Ok(Some(a))
    };
    if let Some(a) = nums("matrix", 16)? {
        let trs = ["translation", "rotation", "scale"];
        ensure!(
            trs.iter().all(|k| n.get(*k).is_none_or(Value::is_null)),
            "matrix ile TRS birlikte"
        );
        let mut m = [[0.0; 4]; 4];
        for (c, col) in a.chunks(4).enumerate() {
            for (r, x) in col.iter().enumerate() {
                m[r][c] = *x;
            }
        }
        return Ok(m);
    }
    let t = nums("translation", 3)?.unwrap_or(vec![0.0; 3]);
    let q = nums("rotation", 4)?.unwrap_or(vec![0.0, 0.0, 0.0, 1.0]);
    let s = nums("scale", 3)?.unwrap_or(vec![1.0; 3]);
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let r = [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - z * w),
            2.0 * (x * z + y * w),
        ],
        [
            2.0 * (x * y + z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - x * w),
        ],
        [
            2.0 * (x * z - y * w),
            2.0 * (y * z + x * w),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ];
    let mut m = IDENTITY;
    for i in 0..3 {
        for j in 0..3 {
            m[i][j] = r[i][j] * s[j];
        }
        m[i][3] = t[i];
    }
    Ok(m)
}

/// Konumlara dünya matrisini uygular; ayna dönüşümünde (det < 0) üçgen yönünü çevirir.
fn transform(part: &mut ObjPart, m: &Mat4) {
    for p in &mut part.positions {
        let v = [p[0] as f64, p[1] as f64, p[2] as f64];
        *p = [0, 1, 2].map(|r| (m[r][0] * v[0] + m[r][1] * v[1] + m[r][2] * v[2] + m[r][3]) as f32);
    }
    let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    if det < 0.0 {
        for t in part.indices.as_chunks_mut::<3>().0 {
            t.swap(1, 2);
        }
    }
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

/// Kaynakta etiketi ve ontolojisi yanlış olan düğümler: (düğüm, doğru etiket, doğru ontoloji).
/// Alt pulmoner venler: `_R_inf` düğümü kişinin sağında (aynı dosyada üst venler ve öbür `_R` düğümleri de orada), ama
/// etiketi "left inferior pulmonary vein" / FMA:49913; `_L_inf` için tersi. Düğüm adı konumla tutarlı, etiket ters.
/// 28 Ara 2026: iki toplardamarın etiketi atardamarınki (superior rectal / superior mesenteric artery); düğüm adı doğru.
/// FMA kimlikleri FMA 5.1.0 ve BodyParts3D 4.0 listesinden.
const LABEL_FIXES: [(&str, &str, &str); 4] = [
    ("VH_F_superior_rectal_vein", "superior rectal vein", "FMA:15393"),
    (
        "VH_F_inferior_mesenteric_vein",
        "inferior mesenteric vein",
        "FMA:15391",
    ),
    (
        "VH_F_pulmonary_vein_R_inf",
        "right inferior pulmonary vein",
        "FMA:49911",
    ),
    (
        "VH_F_pulmonary_vein_L_inf",
        "left inferior pulmonary vein",
        "FMA:49913",
    ),
];

/// Kaynaktaki bilinen etiket hatalarını düzeltir; ontolojiyi `FMA:<n>` biçimine getirir (menisküste "FMA64019" yazılmış).
fn fix_label<'a>(
    node: &str,
    label: Option<&'a str>,
    ontology: Option<&str>,
) -> (Option<&'a str>, Option<String>) {
    if let Some(&(_, l, o)) = LABEL_FIXES.iter().find(|f| f.0 == node) {
        return (Some(l), Some(o.to_owned()));
    }
    let ontology = ontology.map(|o| match o.strip_prefix("FMA") {
        Some(n) if n.chars().next().is_some_and(|c| c.is_ascii_digit()) => format!("FMA:{n}"),
        _ => o.to_owned(),
    });
    (label, ontology)
}

/// Düğüm adındaki taraf (`_L`/`_R` son eki, ya da `_R_inf` gibi sondan bir önceki).
/// Allen beyni (`Allen_*`) HRA'nın öbür organlarının tersine yazılmış: `_L` düğümleri kişinin sağında (x < 0; öbür
/// HRA organlarında, BodyParts3D'de ve BoneHub'da sağ x < 0), 141 L/R çiftinin hepsinde `_L` daha sağda. Ad konuma uysun
/// diye Allen'da taraf çevrilir. Kaynakta adın mı geometrinin mi ters olduğu doğrulanmadı.
fn node_side(node: &str) -> Option<&'static str> {
    let words: Vec<&str> = node.split('_').collect();
    let n = words.len();
    let raw = match (words.get(n.wrapping_sub(1)), words.get(n.wrapping_sub(2))) {
        (Some(&"L"), _) => "L",
        (Some(&"R"), _) => "R",
        (Some(w), Some(&"L")) if w.chars().all(|c| c.is_ascii_lowercase()) => "L",
        (Some(w), Some(&"R")) if w.chars().all(|c| c.is_ascii_lowercase()) => "R",
        _ => return None,
    };
    let left = (raw == "L") != node.starts_with("Allen_");
    Some(if left { "left" } else { "right" })
}

/// `left`/`right` sözcüğünü öbürüyle değiştirir (büyük harf korunur).
fn swap_side_words(s: &str) -> String {
    s.split(' ')
        .map(|w| match w {
            "left" => "right",
            "right" => "left",
            "Left" => "Right",
            "Right" => "Left",
            _ => w,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn has_side_word(s: &str) -> bool {
    s.split(' ')
        .any(|w| matches!(w.to_ascii_lowercase().as_str(), "left" | "right"))
}

/// Görünen ad: anlamlı `label` varsa o; doku türü gibi genel etiketlerde düğüm adından türetilir.
/// `VH_F_pubis_compact_bone_L` -> "left pubis compact bone". Etikette taraf yoksa düğümün tarafı başa eklenir
/// (`VH_F_meniscus_L`, "Articular disk of knee joint" -> "left Articular disk of knee joint"); Allen'da taraf çevrilir.
fn display_name(node: &str, label: Option<&str>) -> String {
    let side = node_side(node);
    if let Some(l) = label.filter(|l| !l.contains("tissue") && l.chars().any(char::is_alphabetic)) {
        let l = l.trim();
        return match side {
            Some(_) if has_side_word(l) && node.starts_with("Allen_") => swap_side_words(l),
            Some(_) if has_side_word(l) => l.to_owned(),
            Some(s) => format!("{s} {l}"),
            None => l.to_owned(),
        };
    }
    let s = node
        .strip_prefix("VH_F_")
        .or_else(|| node.strip_prefix("VH_M_"))
        .unwrap_or(node);
    let mut words: Vec<&str> = s.split('_').filter(|w| !w.is_empty()).collect();
    if matches!(words.last(), Some(&"L") | Some(&"R")) {
        words.pop();
        side.into_iter().chain(words).collect::<Vec<_>>().join(" ")
    } else {
        words.join(" ")
    }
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

    /// Taraf: etikette yoksa düğümden eklenir; Allen beyninde çevrilir (kaynakta `_L` kişinin sağında).
    #[test]
    fn side_from_node_and_allen_flip() {
        assert_eq!(
            display_name("VH_F_meniscus_R", Some("Articular disk of knee joint")),
            "right Articular disk of knee joint"
        );
        assert_eq!(
            display_name("VH_F_hilum_L", Some("left lung hilus")),
            "left lung hilus"
        );
        assert_eq!(
            display_name("Allen_putamen_L", Some("left putamen")),
            "right putamen"
        );
        assert_eq!(
            display_name("Allen_pineal_body_R", Some("pineal body")),
            "left pineal body"
        );
        assert_eq!(
            display_name("Allen_head_of_caudate_L", Some("-")),
            "right Allen head of caudate"
        );
        assert_eq!(display_name("Allen_brain", None), "Allen brain");
        assert_eq!(
            display_name("VH_F_renal_papilla_L_a", Some("renal papilla")),
            "left renal papilla"
        );
    }

    /// Gerçek veriyle (git dışı `data/raw/hra-female`): `cargo test --release -p anatomy-prep -- --ignored hra_real_sides`.
    /// Tarafı düğüm adında olan her parçanın görünen adı konumuyla uyuşmalı (sağ x < 0), orta hattan 1 cm uzaktakiler.
    #[test]
    #[ignore]
    fn hra_real_sides() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/raw/hra-female");
        let (mut checked, mut bad) = (0, Vec::new());
        for e in std::fs::read_dir(&dir).unwrap() {
            for n in read(&e.unwrap().path()).unwrap() {
                let Some(p) = &n.part else { continue };
                let xs: Vec<f32> = p.positions.iter().map(|v| v[0]).collect();
                let lo = xs.iter().cloned().fold(f32::MAX, f32::min);
                let hi = xs.iter().cloned().fold(f32::MIN, f32::max);
                let cx = (lo + hi) / 2.0;
                let words: Vec<String> = n.name.split(' ').map(|w| w.to_lowercase()).collect();
                let right = words.iter().any(|w| w == "right");
                let left = words.iter().any(|w| w == "left");
                // Yalnız tarafı düğüm adında (son ekte) olanlar: "right ventricle" gibi orta hattı geçen yapılar dışarıda.
                let suffixed = node_side(n.key.strip_prefix(KEY_PREFIX).unwrap()).is_some();
                if cx.abs() < 0.01 || right == left || !suffixed {
                    continue;
                }
                checked += 1;
                if right != (cx < 0.0) {
                    bad.push(format!("{} {} {cx:.3}", n.key, n.name));
                }
            }
        }
        println!("taraf denetimi: {checked} düğüm");
        assert!(checked > 300, "{checked}");
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn label_fixes() {
        let (l, o) = fix_label(
            "VH_F_pulmonary_vein_R_inf",
            Some("left inferior pulmonary vein"),
            Some("FMA:49913"),
        );
        assert_eq!(
            display_name("VH_F_pulmonary_vein_R_inf", l),
            "right inferior pulmonary vein"
        );
        assert_eq!(o.as_deref(), Some("FMA:49911"));
        let (_, o) = fix_label("VH_F_meniscus_L", None, Some("FMA64019"));
        assert_eq!(o.as_deref(), Some("FMA:64019"));
        let (_, o) = fix_label("VH_F_x", None, Some("UBERON:1"));
        assert_eq!(o.as_deref(), Some("UBERON:1"));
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
        assert_eq!(n.name, "right Thing"); // etikette taraf yok, düğümden eklenir
        assert_eq!(n.ontology.as_deref(), Some("FMA:1"));
        assert_eq!(n.parent.as_deref(), Some("HRA:VH_F_group"));
        let p = n.part.as_ref().unwrap();
        assert_eq!(
            (p.positions.len(), p.indices.as_slice()),
            (3, &[0u32, 1, 2][..])
        );
        assert!(nodes[0].part.is_none());
    }

    /// Ebeveyn (öteleme + ölçek) ve çocuk (Z etrafında 90°) dönüşümleri sırayla uygulanır.
    #[test]
    fn applies_node_transforms() {
        let s = std::f64::consts::FRAC_1_SQRT_2;
        let parent = serde_json::json!({"translation": [1, 2, 3], "scale": [2, 2, 2]});
        let child = serde_json::json!({"rotation": [0, 0, s, s]});
        let m = mul(
            &local_matrix(&parent).unwrap(),
            &local_matrix(&child).unwrap(),
        );
        let mut p = ObjPart {
            positions: vec![[1.0, 0.0, 0.0]],
            ..Default::default()
        };
        transform(&mut p, &m);
        // (1,0,0) -> döndür (0,1,0) -> ölçekle (0,2,0) -> ötele (1,4,3)
        let got = p.positions[0];
        for (g, w) in got.iter().zip([1.0, 4.0, 3.0]) {
            assert!((g - w).abs() < 1e-6, "{got:?}");
        }
        // Sütun öncelikli `matrix` aynı sonucu vermeli.
        let cols: Vec<f64> = (0..16).map(|i| m[i % 4][i / 4]).collect();
        let as_matrix = local_matrix(&serde_json::json!({ "matrix": cols })).unwrap();
        assert_eq!(as_matrix, m);
    }

    #[test]
    fn mirror_flips_winding() {
        let mut p = ObjPart {
            positions: vec![[0.0; 3]; 3],
            indices: vec![0, 1, 2],
            ..Default::default()
        };
        let m = local_matrix(&serde_json::json!({"scale": [-1, 1, 1]})).unwrap();
        transform(&mut p, &m);
        assert_eq!(p.indices, vec![0, 2, 1]);
    }
}
