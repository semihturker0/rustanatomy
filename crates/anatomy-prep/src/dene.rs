//! Tek kas denemesi: tam hattı çalıştırmadan, son hattın önbelleğinden (`cache.rs`) yalnız istenen kasları yeniden üretir.
//! Aynı fonksiyonlar çağrılır (`add_nlm_muscles`, `pull_muscles_inside_skin`), bu yüzden girdi değişmediyse sonuç hattınkiyle
//! bire bir aynıdır; raporda "hat ile aynı" yazar.
//!
//! Neyi GÖRMEZ: kemik yerleşimi, kol duruşu ve erkekten uyarlama önbellekten gelir. `pose.rs`, `bonehub.rs`, `adapt.rs` ya
//! da `frames.rs`'in **kurulumu** değiştiyse önce tam hat gerekir. Ağlar sistem bütçesiyle sadeleştirilmez, AO pişirilmez.
//!
//! Çıktı: `deneme.json` (ölçüler), `once.glb` ve `sonra.glb` (istenen kaslar + çevresindekiler; düğüm adı = anahtar).

use crate::{cache, frames, glb, hra, nlm_dir, nlm_muscles, obj::ObjPart, overlap, simplify, stl};
use anatomy_core::System;
use anyhow::{bail, Context, Result};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Çizimde gösterilen komşular: kutusu istenen kaslarınkine bu kadar yakın olanlar (metre).
const NEAR: f32 = 0.01;

#[derive(Serialize)]
struct Row {
    fma: String,
    /// Önceki ve yeni kaynak (`NLM` kadının kesitinden, `MALE` erkekten uyarlanmış).
    once_kaynak: String,
    kaynak: String,
    /// Elle tohumlanmış yüzey (`nlm-yuzey/<FMA>.stl`) varsa onun hacmi, BT ölçeğinde.
    stl_cm3: Option<f64>,
    /// Çerçeveye yerleştirildikten sonra, deri içine çekilmeden önce.
    yerlesmis_cm3: f64,
    once_cm3: f64,
    sonra_cm3: f64,
    /// 2 cm'den uzun kenarlı üçgen; erkek şablonu zaten kaba olduğundan yalnız elle tohumlanmış yüzeyde.
    gerilmis: Option<usize>,
    ucgen: usize,
    /// Deri içine çekmenin oynattığı köşe payı.
    itilen_pct: f64,
    once_binme_pct: f64,
    sonra_binme_pct: f64,
    /// En çok binilen komşu ve payı.
    en_cok: Option<(String, f64)>,
    hat_ile_ayni: bool,
}

fn cm3(p: &ObjPart) -> f64 {
    simplify::volume(&p.positions, &p.indices).abs() * 1e6
}

fn part(key: &str, c: &cache::CachedPart) -> ObjPart {
    ObjPart {
        file_id: key.to_owned(),
        concept: Some(key.to_owned()),
        positions: c.positions.clone(),
        indices: c.indices.clone(),
        ..Default::default()
    }
}

fn write_glb(path: &Path, parts: &BTreeMap<String, ObjPart>) -> Result<()> {
    let parts: Vec<ObjPart> = parts
        .values()
        .cloned()
        .map(|mut p| {
            p.normals = simplify::normals(&p.positions, &p.indices);
            p.ao.clear();
            p
        })
        .collect();
    let nodes: Vec<glb::Node> = parts
        .iter()
        .map(|p| {
            let key = p.concept.as_deref().unwrap_or(&p.file_id);
            glb::Node { fma: key, parts: vec![p], material: crate::shade(key) }
        })
        .collect();
    let (bytes, _) = glb::build(&nodes, &crate::materials(System::Muscular), crate::HRA_COPYRIGHT)?;
    std::fs::write(path, bytes).with_context(|| format!("yazılamadı: {}", path.display()))
}

pub fn run(raw: &Path, assets: &Path, out: &Path, fmas: &[String]) -> Result<()> {
    let t0 = std::time::Instant::now();
    if fmas.is_empty() {
        bail!("en az bir FMA (ör. FMA34682) ya da `hepsi` ver");
    }
    let dbg = assets.join(cache::DIR);
    let dir = nlm_dir(raw);
    let frames = frames::Frames::read(&dbg.join(cache::FRAMES))?;
    let female = cache::read_parts(&dbg.join(cache::PARTS))?;
    // Bitmiş kaslar, FMA'ya göre (anahtar: `NLM:` / `MALE:` / `VHF:`).
    let last: BTreeMap<String, ObjPart> = cache::read_parts(&dbg.join(cache::FINAL))?
        .iter()
        .map(|c| (c.key.clone(), part(&c.key, c)))
        .collect();
    let male: BTreeSet<&str> = female.iter().filter_map(|c| c.key.strip_prefix("MALE:FMA")).collect();
    let want: BTreeSet<String> = if fmas.len() == 1 && fmas[0] == "hepsi" {
        last.keys().filter_map(|k| k.strip_prefix("NLM:")).map(str::to_owned).collect()
    } else {
        fmas.iter()
            .map(|f| {
                let n = f.trim_start_matches("FMA");
                if !male.contains(n) {
                    bail!("{f}: önbellekte böyle bir üst gövde kası yok");
                }
                Ok(format!("FMA{n}"))
            })
            .collect::<Result<_>>()?
    };

    // Yalnız istenen kasların şablonları + deri; düğüm sırası önbellekteki (= hattaki) sıra.
    let mut systems = BTreeMap::new();
    let mut nodes: Vec<hra::HraNode> = Vec::new();
    for c in &female {
        if c.key != "HRA:VH_F_skin" && !c.key.strip_prefix("MALE:").is_some_and(|f| want.contains(f)) {
            continue;
        }
        let sys = System::from_stem(&c.system).with_context(|| format!("sistem: {}", c.system))?;
        systems.insert(c.key.clone(), sys);
        nodes.push(hra::HraNode {
            key: c.key.clone(),
            name: String::new(),
            ontology: None,
            parent: None,
            part: Some(part(&c.key, c)),
        });
    }
    // Hacim alanı kemik içini kol kemiklerinin ağlarından bilir (`volfield.rs`).
    let bones: Vec<hra::HraNode> = female
        .iter()
        .filter(|c| c.key.starts_with("BH:"))
        .map(|c| hra::HraNode { key: c.key.clone(), name: String::new(), ontology: None, parent: None, part: Some(part(&c.key, c)) })
        .collect();
    frames.set_bone_meshes(crate::arm_bone_meshes(&bones));
    drop(bones);
    drop(female);
    crate::add_nlm_muscles(&dir, &frames, &mut nodes, &mut systems, Some(&want))?;
    let placed: BTreeMap<String, ObjPart> = nodes
        .iter()
        .filter(|n| systems.get(&n.key) == Some(&System::Muscular))
        .filter_map(|n| Some((n.key.clone(), n.part.clone()?)))
        .collect();
    crate::deri::apply_to_nodes(&mut nodes, &frames, &dir, raw)?;
    crate::pull_muscles_inside_skin(&mut nodes, &systems);
    let new: BTreeMap<String, ObjPart> = nodes
        .into_iter()
        .filter(|n| systems.get(&n.key) == Some(&System::Muscular))
        .filter_map(|n| Some((n.key, n.part?)))
        .collect();

    // Önce / sonra kas takımları: istenenler dışında ikisi aynı.
    let wanted = |k: &str| want.contains(nlm_muscles::fma_of(k));
    let mut now: BTreeMap<String, ObjPart> =
        last.iter().filter(|(k, _)| !wanted(k)).map(|(k, p)| (k.clone(), p.clone())).collect();
    now.extend(new.iter().map(|(k, p)| (k.clone(), p.clone())));
    let near = |set: &BTreeMap<String, ObjPart>| -> BTreeMap<String, ObjPart> {
        let boxes: Vec<_> = set.iter().filter(|(k, _)| wanted(k)).map(|(_, p)| p.bounds()).collect();
        set.iter()
            .filter(|(_, p)| {
                let (lo, hi) = p.bounds();
                boxes.iter().any(|(a, b)| (0..3).all(|i| lo[i] < b[i] + NEAR && a[i] < hi[i] + NEAR))
            })
            .map(|(k, p)| (k.clone(), p.clone()))
            .collect()
    };
    let (old_set, new_set) = (near(&last), near(&now));
    let voxels = |set: &BTreeMap<String, ObjPart>| {
        let m: Vec<overlap::Mesh> =
            set.iter().map(|(k, p)| (k.clone(), p.positions.as_slice(), p.indices.as_slice())).collect();
        overlap::voxels_all(&m, 4)
    };
    let (vo, vn) = (voxels(&old_set), voxels(&new_set));
    let bind = |v: &[Option<crate::muscle_split::AtlasPart>], key: &str| {
        let all: Vec<_> = v.iter().flatten().collect();
        all.iter().find(|a| a.key == key).map(|a| overlap::overlap(a, &all))
    };
    // Yalnız ölçek gerekli; `NlmToCt::read` uzaklık alanlarını da kurar (saniyeler).
    let align: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("nlm-ince.json"))?)?;
    let scale = align["global"]["scale"].as_f64().context("nlm-ince.json: global.scale")?;

    let mut rows = Vec::new();
    for (key, p) in &new {
        let fma = nlm_muscles::fma_of(key);
        let src = |k: &str| k.split(':').next().unwrap_or("").to_owned();
        let (old_key, old) = last
            .iter()
            .find(|(k, _)| nlm_muscles::fma_of(k) == fma)
            .with_context(|| format!("{fma}: bitmiş kaslar önbelleğinde yok"))?;
        let f = dir.join("nlm-yuzey").join(format!("{fma}.stl"));
        let stl_cm3 = match f.exists() {
            true => Some(cm3(&stl::parse(fma, &std::fs::read(&f)?)?) * scale.powi(3)),
            false => None,
        };
        let pl = &placed[key];
        let moved = pl.positions.iter().zip(&p.positions).filter(|(a, b)| a != b).count();
        let after = bind(&vn, key);
        rows.push(Row {
            fma: fma.to_owned(),
            once_kaynak: src(old_key),
            kaynak: src(key),
            stl_cm3,
            yerlesmis_cm3: cm3(pl),
            once_cm3: cm3(old),
            sonra_cm3: cm3(p),
            gerilmis: (stl_cm3.is_some() && src(key) == "NLM")
                .then(|| nlm_muscles::drop_stretched(&p.positions, &p.indices, 0.02).1),
            ucgen: p.triangles(),
            itilen_pct: 100.0 * moved as f64 / p.positions.len().max(1) as f64,
            once_binme_pct: bind(&vo, old_key).map_or(0.0, |o| o.pct()),
            sonra_binme_pct: after.as_ref().map_or(0.0, |o| o.pct()),
            en_cok: after.and_then(|o| {
                let n = o.voxels.max(1) as f64;
                o.top.map(|(k, c)| (k, 100.0 * c as f64 / n))
            }),
            hat_ile_ayni: old_key == key && old.positions == p.positions && old.indices == p.indices,
        });
    }
    std::fs::create_dir_all(out)?;
    write_glb(&out.join("once.glb"), &old_set)?;
    write_glb(&out.join("sonra.glb"), &new_set)?;
    std::fs::write(out.join("deneme.json"), serde_json::to_vec_pretty(&rows)?)?;

    println!("\nFMA        kaynak       STL  yerleşmiş  önce -> sonra cm³   binme % önce -> sonra  gerilmiş  itilen");
    for r in &rows {
        println!(
            "{:<10} {:>4}->{:<5} {:>5} {:>8.1} {:>8.1} -> {:<8.1} {:>8.1} -> {:<6.1} {:>9} {:>5.0}%{}",
            r.fma,
            r.once_kaynak,
            r.kaynak,
            r.stl_cm3.map_or("-".into(), |v| format!("{v:.1}")),
            r.yerlesmis_cm3,
            r.once_cm3,
            r.sonra_cm3,
            r.once_binme_pct,
            r.sonra_binme_pct,
            r.gerilmis.map_or("-".into(), |g| format!("{g}/{}", r.ucgen)),
            r.itilen_pct,
            if r.hat_ile_ayni { "  (hat ile aynı)" } else { "" }
        );
    }
    println!(
        "deneme: {} kas, {} tanesi hat ile aynı ({:.1} sn) -> {}",
        rows.len(),
        rows.iter().filter(|r| r.hat_ile_ayni).count(),
        t0.elapsed().as_secs_f32(),
        out.display()
    );
    Ok(())
}
