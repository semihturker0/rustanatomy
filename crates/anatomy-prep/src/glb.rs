//! Bir sistemin parçalarından tek .glb (glTF 2.0 ikili) dosyası üretir.
//!
//! Yapı: kavram (FMA id) başına bir düğüm; düğüm adı = FMA id. Kavram birden çok OBJ'den
//! oluşuyorsa (ör. inferior vena cava 2 dosya) her OBJ mesh'te ayrı bir primitive olur.
//! Materyaller az sayıda tutulur (sistem başına birkaç ton): düğüm bir materyal indeksi seçer.
//! Bevy aynı materyali paylaşan parçaları toplu çizebilir; komşu parçalar ton farkıyla ayrılır.
//! gltf-json yalnız JSON'u yazar; GLB kabı (başlık + JSON + BIN parçaları) burada elle yazılır.

use crate::obj::{bounds, ObjPart};
use anyhow::Result;
use gltf_json as json;
use json::validation::{Checked::Valid, USize64};
use json::{accessor, buffer, material, mesh, Index};
use std::collections::BTreeMap;

/// Bir glTF düğümü: FMA id, onu oluşturan OBJ'ler ve `materials` içindeki materyal indeksi.
pub struct Node<'a> {
    pub fma: &'a str,
    pub parts: Vec<&'a ObjPart>,
    pub material: usize,
}

/// Basit PBR materyal: doğrusal RGB renk ve pürüzlülük (0 parlak, 1 mat). Metalik değil.
#[derive(Clone, Copy)]
pub struct MaterialSpec {
    pub color: [f32; 3],
    pub roughness: f32,
}

/// Üretilen dosyanın özeti (boyut raporu için).
pub struct Stats {
    pub nodes: usize,
    pub triangles: usize,
    pub vertices: usize,
    pub bytes: usize,
}

/// `copyright`: glTF asset.copyright alanına yazılan atıf.
pub fn build(
    nodes: &[Node],
    materials: &[MaterialSpec],
    copyright: &str,
) -> Result<(Vec<u8>, Stats)> {
    let mut root = json::Root::default();
    let mut bin: Vec<u8> = Vec::new();
    let buffer = root.push(json::Buffer {
        byte_length: USize64(0), // sonda düzeltilir
        name: None,
        uri: None,
        extensions: None,
        extras: Default::default(),
    });

    let mats: Vec<Index<json::Material>> = materials
        .iter()
        .map(|m| {
            let [r, g, b] = m.color;
            root.push(json::Material {
                pbr_metallic_roughness: material::PbrMetallicRoughness {
                    base_color_factor: material::PbrBaseColorFactor([r, g, b, 1.0]),
                    metallic_factor: material::StrengthFactor(0.0),
                    roughness_factor: material::StrengthFactor(m.roughness),
                    ..Default::default()
                },
                ..Default::default()
            })
        })
        .collect();

    let (mut triangles, mut vertices) = (0, 0);
    let mut scene_nodes = Vec::with_capacity(nodes.len());
    for node in nodes {
        let primitives = node
            .parts
            .iter()
            .map(|part| {
                triangles += part.triangles();
                vertices += part.positions.len();
                primitive(&mut root, &mut bin, buffer, mats[node.material], part)
            })
            .collect();
        let mesh = root.push(json::Mesh {
            extensions: None,
            extras: Default::default(),
            name: Some(node.fma.to_owned()),
            primitives,
            weights: None,
        });
        scene_nodes.push(root.push(json::Node {
            mesh: Some(mesh),
            name: Some(node.fma.to_owned()),
            ..Default::default()
        }));
    }

    root.buffers[0].byte_length = USize64::from(bin.len());
    let scene = root.push(json::Scene {
        extensions: None,
        extras: Default::default(),
        name: None,
        nodes: scene_nodes,
    });
    root.scene = Some(scene);
    root.asset.generator = Some("rustanatomy anatomy-prep".into());
    root.asset.copyright = Some(copyright.into());

    let glb = write_glb(&root.to_vec()?, &bin);
    let stats = Stats {
        nodes: nodes.len(),
        triangles,
        vertices,
        bytes: glb.len(),
    };
    Ok((glb, stats))
}

fn primitive(
    root: &mut json::Root,
    bin: &mut Vec<u8>,
    buffer: Index<json::Buffer>,
    material: Index<json::Material>,
    part: &ObjPart,
) -> mesh::Primitive {
    let (min, max) = bounds(&part.positions);
    let n = part.positions.len();

    let pos_bytes: Vec<u8> = part
        .positions
        .iter()
        .flatten()
        .flat_map(|f| f.to_le_bytes())
        .collect();
    let pos_view = push_view(root, bin, buffer, &pos_bytes, buffer::Target::ArrayBuffer);
    let positions = push_accessor(
        root,
        pos_view,
        n,
        accessor::ComponentType::F32,
        accessor::Type::Vec3,
        Some((min.to_vec(), max.to_vec())),
    );

    let nrm_bytes: Vec<u8> = part
        .normals
        .iter()
        .flatten()
        .flat_map(|f| f.to_le_bytes())
        .collect();
    let nrm_view = push_view(root, bin, buffer, &nrm_bytes, buffer::Target::ArrayBuffer);
    let normals = push_accessor(
        root,
        nrm_view,
        n,
        accessor::ComponentType::F32,
        accessor::Type::Vec3,
        None,
    );

    // 65535'ten az köşede u16 indeks yarı yer kaplar; en büyük parçalarda u32 gerekir.
    let (idx_bytes, ctype): (Vec<u8>, _) = if n <= u16::MAX as usize {
        (
            part.indices
                .iter()
                .flat_map(|&i| (i as u16).to_le_bytes())
                .collect(),
            accessor::ComponentType::U16,
        )
    } else {
        (
            part.indices.iter().flat_map(|i| i.to_le_bytes()).collect(),
            accessor::ComponentType::U32,
        )
    };
    let idx_view = push_view(
        root,
        bin,
        buffer,
        &idx_bytes,
        buffer::Target::ElementArrayBuffer,
    );
    let indices = push_accessor(
        root,
        idx_view,
        part.indices.len(),
        ctype,
        accessor::Type::Scalar,
        None,
    );

    let mut attributes = BTreeMap::new();
    attributes.insert(Valid(mesh::Semantic::Positions), positions);
    attributes.insert(Valid(mesh::Semantic::Normals), normals);
    if part.ao.len() == n {
        // AO köşe rengi olarak: RGBA u8 normalize (köşe başına 4 bayt). Bevy taban rengiyle çarpar.
        let ao_bytes: Vec<u8> = part
            .ao
            .iter()
            .flat_map(|&a| {
                let g = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
                [g, g, g, 255]
            })
            .collect();
        let ao_view = push_view(root, bin, buffer, &ao_bytes, buffer::Target::ArrayBuffer);
        let colors = push_accessor(
            root,
            ao_view,
            n,
            accessor::ComponentType::U8,
            accessor::Type::Vec4,
            None,
        );
        root.accessors[colors.value()].normalized = true;
        attributes.insert(Valid(mesh::Semantic::Colors(0)), colors);
    }
    mesh::Primitive {
        attributes,
        extensions: None,
        extras: Default::default(),
        indices: Some(indices),
        material: Some(material),
        mode: Valid(mesh::Mode::Triangles),
        targets: None,
    }
}

fn push_view(
    root: &mut json::Root,
    bin: &mut Vec<u8>,
    buffer: Index<json::Buffer>,
    bytes: &[u8],
    target: buffer::Target,
) -> Index<buffer::View> {
    let offset = bin.len();
    bin.extend_from_slice(bytes);
    pad(bin, 0); // sonraki görünüm 4 bayt hizalı başlasın
    root.push(buffer::View {
        buffer,
        byte_length: USize64::from(bytes.len()),
        byte_offset: Some(USize64::from(offset)),
        byte_stride: None,
        name: None,
        target: Some(Valid(target)),
        extensions: None,
        extras: Default::default(),
    })
}

fn push_accessor(
    root: &mut json::Root,
    view: Index<buffer::View>,
    count: usize,
    ctype: accessor::ComponentType,
    type_: accessor::Type,
    min_max: Option<(Vec<f32>, Vec<f32>)>,
) -> Index<json::Accessor> {
    let (min, max) = match min_max {
        Some((a, b)) => (Some(json::Value::from(a)), Some(json::Value::from(b))),
        None => (None, None),
    };
    root.push(json::Accessor {
        buffer_view: Some(view),
        byte_offset: None,
        count: USize64::from(count),
        component_type: Valid(accessor::GenericComponentType(ctype)),
        extensions: None,
        extras: Default::default(),
        type_: Valid(type_),
        min,
        max,
        name: None,
        normalized: false,
        sparse: None,
    })
}

fn pad(v: &mut Vec<u8>, byte: u8) {
    while !v.len().is_multiple_of(4) {
        v.push(byte);
    }
}

/// glTF 2.0 ikili kap: 12 bayt başlık, JSON parçası (boşlukla doldurulur), BIN parçası (sıfırla).
fn write_glb(json: &[u8], bin: &[u8]) -> Vec<u8> {
    let mut json = json.to_vec();
    pad(&mut json, b' ');
    let mut bin = bin.to_vec();
    pad(&mut bin, 0);

    let total = 12 + 8 + json.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tri(id: &str) -> ObjPart {
        ObjPart {
            file_id: id.into(),
            concept: Some("FMA1".into()),
            positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
            normals: vec![[0., 0., 1.]; 3],
            indices: vec![0, 1, 2],
            ao: vec![],
        }
    }

    #[test]
    fn writes_valid_glb_container() {
        let (mut a, b) = (tri("FJ1"), tri("FJ2"));
        a.ao = vec![1.0, 0.5, 0.0];
        let (glb, stats) = build(
            &[Node {
                fma: "FMA1",
                parts: vec![&a, &b],
                material: 1,
            }],
            &[
                MaterialSpec {
                    color: [1., 1., 1.],
                    roughness: 0.5,
                },
                MaterialSpec {
                    color: [0.5, 0.5, 0.5],
                    roughness: 0.9,
                },
            ],
            "test",
        )
        .unwrap();
        assert_eq!(&glb[0..4], b"glTF");
        assert_eq!(
            u32::from_le_bytes(glb[8..12].try_into().unwrap()) as usize,
            glb.len()
        );
        assert_eq!(glb.len() % 4, 0);
        assert_eq!(&glb[16..20], b"JSON");
        assert_eq!((stats.nodes, stats.triangles, stats.vertices), (1, 2, 6));

        let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        let root: json::Root = json::Root::from_slice(&glb[20..20 + json_len]).unwrap();
        assert_eq!(root.nodes[0].name.as_deref(), Some("FMA1"));
        assert_eq!(root.meshes[0].primitives.len(), 2);
        assert_eq!(root.materials.len(), 2);
        // AO'lu parça COLOR_0 (u8, normalize, VEC4) yazar; AO'suz yazmaz.
        let color = |i: usize| {
            root.meshes[0].primitives[i]
                .attributes
                .get(&Valid(mesh::Semantic::Colors(0)))
                .copied()
        };
        let c = color(0).expect("COLOR_0 yok");
        assert!(root.accessors[c.value()].normalized);
        assert!(color(1).is_none());
        // Düğüm 1 numaralı materyali seçti: iki primitive de onu kullanır.
        assert!(root.meshes[0]
            .primitives
            .iter()
            .all(|p| p.material.map(|m| m.value()) == Some(1)));
        assert_eq!(root.asset.copyright.as_deref(), Some("test"));
        assert_eq!(&glb[20 + json_len + 4..20 + json_len + 8], b"BIN\0");
    }
}
