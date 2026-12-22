//! Kullanım: cargo run --release -p anatomy-prep -- <raw_dir> <assets_dir>
//! Tek kas denemesi (önbellekten, saniyeler): ... -- dene <raw_dir> <assets_dir> <çıktı_dir> FMA... | hepsi (`dene.rs`)
//!
//! Adımlar (Faz 1):
//! 1. <raw_dir>/bodyparts3d/{isa,partof}_*.txt          -> adlar, kavram -> OBJ, ebeveyn
//! 2. SYSTEM_ROOTS sırasıyla: bir OBJ'yi içeren ilk kök    -> System (çoklu ebeveyn olduğu için sıra önemli)
//! 3. isa_BP3D_4.0_obj_99.zip içindeki FJ<n>[M].obj      -> kavram (başlıktaki Concept ID, boşsa en dar kavram)
//! 4. sistem başına assets/models/<sistem>.glb            (düğüm adı = FMA id)
//! 5. assets/parts.json, assets/terms.json (+ <raw_dir>/../terms/*.tsv), boyut raporu
//!
//! Dosya biçimleri: docs/veri-kaynaklari.md 1.1 ve 1.2 (6 Ara 2026'da doğrulandı).
//! inclusion_relation tek ebeveynli bir ağaç; sistem ataması için değil, yalnız `parent` için kullanılır.

mod adapt;
mod aktarim;
mod ao;
mod arm;
mod bonehub;
mod bp3d;
mod cache;
mod dene;
mod deri;
mod costal;
mod ct;
mod fit_template;
mod font;
mod frames;
mod glb;
mod hra;
mod icp;
mod ja;
mod mm_aktar;
mod muscle_split;
mod nlm;
mod nlm_muscles;
mod nlm_tissue;
mod overlap;
mod par;
mod pose;
mod volfield;
mod obj;
mod simplify;
mod stl;
mod systems;
mod vhf;

use anatomy_core::{Body, Lang, System};
use anyhow::{bail, Context, Result};
use bp3d::{read_tsv, Bp3d};
use icp::Similarity;
use obj::ObjPart;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const ZIP: &str = "isa_BP3D_4.0_obj_99.zip";

/// Dirsek doldurma için seçilen Utah kadın humerusu (docs/veri-kaynaklari.md 3.7): 57 y, 168 cm, 85,5 kg,
/// patoloji kaydı yok, kadavra; sağ ve sol aynı kişiden. Dosyalar `utah-shoulder/stl/<ad>_{L,R}.stl`.
const UTAH_HUMERUS: &str = "paired_humerus_026_F_57";
/// Kadının tam BT'si (BoneHub; `ct.rs`), `bonehub-female`'in yanında.
const FEMALE_CT: &str = "bonehub-female-ct/02_Female.nii.gz";

/// Sistem (= bir .glb) başına üçgen bütçesi. Eski telefonda tek sistem akıcı dönebilsin diye.
/// Görüntüleyicide (Faz 2) göz kararı ve kare hızıyla ayarlanacak.
const TRI_BUDGET: usize = 500_000;
/// Bu kadar ya da daha az üçgenli parça sadeleştirilmez (küçük sinirler, kemikçikler yok olmasın).
const MIN_TRIS: usize = 64;

/// Bir sistemin parçalarını weld eder; toplam bütçeyi aşıyorsa hepsini **aynı hata eşiğiyle**
/// sadeleştirir (ince damarlar az, düz büyük yüzeyler çok kırpılır). Normalleri yeniden hesaplar.
/// Dönen: (eşik, metre; sadeleştirme yoksa 0) ve sadeleştirilen her OBJ'nin hacim değişimi.
fn reduce_system(parts: &mut [&mut ObjPart], budget: usize) -> (f64, Vec<(f64, String)>) {
    for p in parts.iter_mut() {
        (p.positions, p.indices) = simplify::weld(&p.positions, &p.indices);
    }
    let total: usize = parts.iter().map(|p| p.triangles()).sum();
    let mut changes = Vec::new();
    let mut threshold = 0.0;
    if total > budget {
        let curves: Vec<simplify::ErrorCurve> = parts
            .iter()
            .map(|p| simplify::error_curve(&p.positions, &p.indices, MIN_TRIS.min(p.triangles())))
            .collect();
        let sum_at = |t: f64| -> usize {
            parts
                .iter()
                .zip(&curves)
                .map(|(p, c)| simplify::tris_at(c, p.triangles(), t))
                .sum()
        };
        // En küçük eşik, toplam <= bütçe olacak şekilde (ikili arama).
        let (mut lo, mut hi) = (
            0.0f64,
            curves
                .iter()
                .filter_map(|c| c.last())
                .map(|x| x.0)
                .fold(0.0, f64::max),
        );
        for _ in 0..64 {
            let mid = (lo + hi) / 2.0;
            if sum_at(mid) > budget {
                lo = mid
            } else {
                hi = mid
            }
        }
        threshold = hi;
        for (p, c) in parts.iter_mut().zip(&curves) {
            let target = simplify::tris_at(c, p.triangles(), threshold);
            if target == p.triangles() {
                continue;
            }
            let v0 = simplify::volume(&p.positions, &p.indices);
            (p.positions, p.indices) = simplify::simplify(&p.positions, &p.indices, target);
            let v1 = simplify::volume(&p.positions, &p.indices);
            changes.push((
                if v0.abs() > 0.0 {
                    (v1 - v0) / v0.abs()
                } else {
                    0.0
                },
                p.file_id.clone(),
            ));
        }
    }
    // Ters sarımlı (içi dışına) parçalar: normaller içe döner, ışık arkadan gelir, yüzey gri görünür.
    // İşaretli hacim negatifse sarım çevrilir. (Kapalı olmayan ince yüzeylerde hacim anlamsız: yalnız
    // belirgin negatif hacim çevrilir.)
    let mut flipped = Vec::new();
    for p in parts.iter_mut() {
        if !is_closed(&p.indices) {
            continue;
        }
        let v = simplify::volume(&p.positions, &p.indices);
        let (min, max) = p.bounds();
        let bbox: f64 = (0..3).map(|i| (max[i] - min[i]) as f64).product();
        if v < -0.05 * bbox {
            for t in p.indices.as_chunks_mut::<3>().0 {
                t.swap(1, 2);
            }
            flipped.push(p.file_id.clone());
        }
    }
    if !flipped.is_empty() {
        println!(
            "  ters sarım düzeltildi ({}): {}",
            flipped.len(),
            flipped
                .iter()
                .take(12)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
                + if flipped.len() > 12 { ", …" } else { "" }
        );
    }
    for p in parts.iter_mut() {
        p.normals = simplify::normals(&p.positions, &p.indices);
    }
    bake_ao(parts);
    (threshold, changes)
}

/// Her kenarı tam iki üçgen paylaşıyor mu (kapalı yüzey; weld edilmiş indekslerle)?
fn is_closed(indices: &[u32]) -> bool {
    let mut edges: std::collections::HashMap<(u32, u32), u32> = Default::default();
    for t in indices.as_chunks::<3>().0 {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            *edges.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    !edges.is_empty() && edges.values().all(|&n| n == 2)
}

/// AO: yarım küreye atılan ışın sayısı ve en uzun ışın (metre). 4 cm kemik çukurlarını ve kas
/// aralarını yakalar; kol-gövde gibi büyük gölgeler yönlü ışığın işi.
const AO_SAMPLES: usize = 32;
const AO_DIST: f32 = 0.04;
/// Tamamen kapalı bir köşe taban renginin bu kadarına iner (1 - güç). 0,7 kemikleri gri gösteriyordu
/// (iskelette ortalama çarpan 0,66-0,72; kullanıcı geri bildirimi 7 Ara 2026), 0,35 girintileri okutur, beyazı korur.
const AO_STRENGTH: f32 = 0.35;

/// Sistemin kendi geometrisine göre köşe başına AO pişirir.
fn bake_ao(parts: &mut [&mut ObjPart]) {
    let start = std::time::Instant::now();
    let vis = {
        let refs: Vec<&ObjPart> = parts.iter().map(|p| &**p).collect();
        ao::bake(&refs, AO_SAMPLES, AO_DIST)
    };
    let verts: usize = vis.iter().map(Vec::len).sum();
    for (p, v) in parts.iter_mut().zip(vis) {
        p.ao = v
            .into_iter()
            .map(|x| 1.0 - AO_STRENGTH * (1.0 - x))
            .collect();
    }
    let all: Vec<f32> = parts.iter().flat_map(|p| p.ao.iter().copied()).collect();
    let mean = all.iter().sum::<f32>() / all.len().max(1) as f32;
    let dark = all.iter().filter(|x| **x < 0.6).count() as f32 / all.len().max(1) as f32;
    eprintln!(
        "  ao: {verts} köşe, ortalama çarpan {mean:.2}, < 0,6 olan %{:.0}, {:.1} sn",
        dark * 100.0,
        start.elapsed().as_secs_f32()
    );
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [cmd, raw, assets, out, fmas @ ..] = args.as_slice() {
        if cmd == "dene" {
            return dene::run(Path::new(raw), Path::new(assets), Path::new(out), fmas);
        }
    }
    let [raw, out] = args.as_slice() else {
        eprintln!("kullanım: anatomy-prep <raw_dir> <assets_dir>");
        eprintln!("          anatomy-prep dene <raw_dir> <assets_dir> <çıktı_dir> FMA... | hepsi");
        std::process::exit(2);
    };
    let raw_root = PathBuf::from(raw);
    let raw = raw_root.join("bodyparts3d");
    let out = PathBuf::from(out);
    if !raw.join(ZIP).exists() {
        bail!(
            "bulunamadı: {} (önce scripts/fetch-data.sh)",
            raw.join(ZIP).display()
        );
    }

    // 1-2: metin dosyaları ve sistem kökleri
    let data = Bp3d::load(&raw)?;
    let wrong = systems::check_roots(&data, systems::SYSTEM_ROOTS);
    if !wrong.is_empty() {
        bail!(
            "SYSTEM_ROOTS verideki adlarla uyuşmuyor:\n  {}",
            wrong.join("\n  ")
        );
    }

    // 3: OBJ'ler
    let mut parts = read_zip(&raw.join(ZIP))?;
    // OBJ başlığındaki kavram isa eşlemesine uymuyorsa eşlemeye uyulur. Kaynakta hepsi uyuyor; yalnız
    // `bp3d::fix_mirrored_sides`'ın çevirdiği dosyalarda (FPB, FJ1469/FJ1469M) başlık da ters yazılmış.
    for p in &mut parts {
        let Some(c) = p.concept.clone() else { continue };
        if !data.isa.contains(&c, &p.file_id) {
            let Some(n) = data.isa.narrowest_concept(&p.file_id) else {
                continue; // zipte fazla dosya: aşağıdaki denetim durdurur
            };
            println!(
                "OBJ {}: başlıktaki {c} yerine {n} (isa eşlemesi)",
                p.file_id
            );
            p.concept = Some(n.to_owned());
        }
    }
    let expected: BTreeSet<&str> = data.isa.all_files().into_iter().collect();
    let got: BTreeSet<&str> = parts.iter().map(|p| p.file_id.as_str()).collect();
    if expected != got {
        bail!(
            "zip ile isa_element_parts eşleşmiyor: zipte fazla {:?}, zipte eksik {:?}",
            got.difference(&expected).take(5).collect::<Vec<_>>(),
            expected.difference(&got).take(5).collect::<Vec<_>>()
        );
    }
    let systems = systems::assign(&data, systems::SYSTEM_ROOTS, got.iter().copied());

    // 3b: weld + sadeleştirme (bütçe sistem başına, sistem içinde tek hata eşiği).
    let mut before: BTreeMap<System, usize> = BTreeMap::new();
    for p in &parts {
        *before.entry(systems[&p.file_id]).or_default() += p.triangles();
    }
    let mut by_system: BTreeMap<System, Vec<&mut ObjPart>> = BTreeMap::new();
    for p in &mut parts {
        by_system.entry(systems[&p.file_id]).or_default().push(p);
    }
    let mut vol_change: Vec<(f64, String)> = Vec::new();
    let mut thresholds: BTreeMap<System, f64> = BTreeMap::new();
    for (sys, ps) in &mut by_system {
        let (t, ch) = reduce_system(ps, TRI_BUDGET);
        thresholds.insert(*sys, t);
        vol_change.extend(ch);
    }
    drop(by_system);
    println!(
        "hata eşiği (ortalama sapma, mm): {}",
        thresholds
            .iter()
            .filter(|(_, t)| **t > 0.0)
            .map(|(s, t)| format!("{} {:.3}", s.file_stem(), t * 1000.0))
            .collect::<Vec<_>>()
            .join(", ")
    );
    vol_change.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
    let pct = |q: f64| {
        let mut v: Vec<f64> = vol_change.iter().map(|x| x.0.abs()).collect();
        v.sort_by(f64::total_cmp);
        v.get(((v.len() as f64 - 1.0) * q) as usize)
            .copied()
            .unwrap_or(0.0)
            * 100.0
    };
    println!(
        "sadeleştirilen {} OBJ, hacim değişimi |%|: ortanca {:.2}, %95 {:.2}, en kötü 8: {}",
        vol_change.len(),
        pct(0.5),
        pct(0.95),
        vol_change
            .iter()
            .take(8)
            .map(|(d, f)| format!("{f} {:+.1}", d * 100.0))
            .collect::<Vec<_>>()
            .join(", ")
    );

    let mut fallback = Vec::new();
    let concept_of = |p: &ObjPart| -> Result<String> {
        match &p.concept {
            Some(c) => Ok(c.clone()),
            None => data
                .isa
                .narrowest_concept(&p.file_id)
                .map(str::to_owned)
                .with_context(|| format!("{}: kavram bulunamadı", p.file_id)),
        }
    };

    // sistem -> FMA id -> OBJ'ler
    let mut groups: BTreeMap<System, BTreeMap<String, Vec<&ObjPart>>> = BTreeMap::new();
    for p in &parts {
        let c = concept_of(p)?;
        if p.concept.is_none() {
            fallback.push(format!("{} -> {c}", p.file_id));
        }
        groups
            .entry(systems[&p.file_id])
            .or_default()
            .entry(c)
            .or_default()
            .push(p);
    }

    // 4: .glb
    let models = out.join("models");
    fs::create_dir_all(&models).with_context(|| format!("oluşturulamadı: {}", models.display()))?;
    let mut table = Vec::new();
    // Erkek taşma düzeltmesi (`RUSTANATOMY_TASMA_ERKEK`, anahtar = FMA): yalnız erkek modelin çıktısına girer.
    let tasma_erkek = aktarim::tasma_haritasi("RUSTANATOMY_TASMA_ERKEK")?;
    let mut duzeltilen: BTreeMap<String, Vec<ObjPart>> = BTreeMap::new();
    for concepts in groups.values() {
        for (fma, ps) in concepts {
            if let Some(pos) = tasma_erkek.get(fma) {
                duzeltilen.insert(fma.clone(), aktarim::bol(ps, pos, fma)?);
            }
        }
    }
    if !tasma_erkek.is_empty() {
        println!("taşma düzeltmesi (erkek): {} FMA", duzeltilen.len());
    }
    for (sys, concepts) in &groups {
        let nodes: Vec<glb::Node> = concepts
            .iter()
            .map(|(fma, ps)| glb::Node {
                fma,
                parts: match duzeltilen.get(fma) {
                    Some(v) => v.iter().collect(),
                    None => ps.clone(),
                },
                material: shade(fma),
            })
            .collect();
        let (bytes, stats) = glb::build(&nodes, &materials(*sys), BP3D_COPYRIGHT)?;
        let path = models.join(format!("{}.glb", sys.file_stem()));
        fs::write(&path, bytes).with_context(|| format!("yazılamadı: {}", path.display()))?;
        table.push((sys.file_stem().to_owned(), before[sys], stats));
    }

    // 4b: kadın beden (Human Reference Atlas kadın seti): sistem başına models/female/<sistem>.glb
    let mut parts_json = parts_json(&data, &groups);
    let mut extra_names: Vec<(String, String)> = Vec::new();
    let hra_dir = raw_root.join("hra-female");
    if hra_dir.exists() {
        let female_models = models.join("female");
        fs::create_dir_all(&female_models)
            .with_context(|| format!("oluşturulamadı: {}", female_models.display()))?;
        let (mut nodes, mut systems_of) = read_hra_female(&hra_dir)?;
        // BoneHub önce: ayaklar için HRA tibia/fibula'ya hizalanır (VHF adımı onları HRA'dan çıkarır).
        let bh_dir = raw_root.join("bonehub-female");
        let with_bonehub = bh_dir.exists();
        let mut ct_fmas = BTreeSet::new();
        let mut female_frames = None;
        if with_bonehub {
            let male_bone = |fma: &str| -> Option<&ObjPart> {
                groups
                    .get(&System::Skeletal)
                    .and_then(|g| g.get(fma))
                    .and_then(|v| v.first().copied())
            };
            let frames;
            (ct_fmas, frames) = add_bonehub(&bh_dir, &mut nodes, &mut systems_of, &male_bone)?;
            frames.write(&out.join(cache::DIR).join(cache::FRAMES))?;
            female_frames = Some(frames);
        } else {
            eprintln!(
                "uyarı: {} yok, kadın üst gövde iskeleti atlandı (scripts/fetch-data.sh)",
                bh_dir.display()
            );
        }
        let vhf_zip = raw_root.join("vhf-legs/final-stl.zip");
        if vhf_zip.exists() {
            add_vhf_legs(&vhf_zip, &mut nodes, &mut systems_of, with_bonehub)?;
        } else {
            eprintln!(
                "uyarı: {} yok, kadın bacak kas/kemikleri atlandı (docs/yol-haritasi.md)",
                vhf_zip.display()
            );
        }
        if with_bonehub {
            let name_of = |fma: &str| {
                data.isa
                    .names
                    .get(fma)
                    .or_else(|| data.partof.names.get(fma))
                    .cloned()
            };
            // BT'den çıkarılanlar (hyoid, kostal kıkırdaklar) erkekten alınmaz. Kaslar önce erkekten uyarlanır; NLM'de
            // karşılığı olan kasın erkek hali şablon olup kadının kesit yüzeyine uydurulur (`fit_template.rs`).
            // Eklem çakışması düzeltmesi (22 Ara 2026, `scripts/aktarim/eklem_ac.py`): `RUSTANATOMY_KEMIK_DUZELT=<tsv>`
            // satır başına "anahtar dx dy dz" (m); kadın kemiği uyarlamadan önce ötelenir (kaslar ve deri ona göre kurulur).
            if let Some(p) = std::env::var_os("RUSTANATOMY_KEMIK_DUZELT").filter(|p| !p.is_empty()) {
                let metin = fs::read_to_string(&p).with_context(|| format!("okunamadı: {}", Path::new(&p).display()))?;
                let mut k = 0;
                for satir in metin.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
                    let a: Vec<&str> = satir.split('\t').collect();
                    anyhow::ensure!(a.len() == 4, "kemik düzeltmesi: bozuk satır {satir:?}");
                    let d: Vec<f32> = a[1..].iter().map(|x| x.parse::<f32>()).collect::<Result<_, _>>()?;
                    let n = nodes.iter_mut().find(|n| n.key == a[0]).with_context(|| format!("kemik düzeltmesi: düğüm yok {}", a[0]))?;
                    if let Some(part) = n.part.as_mut() {
                        for q in &mut part.positions {
                            for i in 0..3 {
                                q[i] += d[i];
                            }
                        }
                        k += 1;
                    }
                }
                println!("kemik düzeltmesi: {k} kemik ötelendi");
            }
            add_male_adapted(&groups, &name_of, &ct_fmas, &mut nodes, &mut systems_of)?;
        }
        // Önbellek: sadeleştirilmemiş kadın parçaları (cache.rs; NLM kas segmentasyonu gibi işler için). NLM uydurmasından
        // ÖNCE: kaslar saf erkek şablonu olarak kalsın (`nlm_fit_real` testi ve sonraki işler onları kullanır).
        let n = cache::write_parts(
            &out.join(cache::DIR).join(cache::PARTS),
            nodes.iter().filter_map(|n| {
                let p = n.part.as_ref()?;
                Some((
                    n.key.as_str(),
                    systems_of[&n.key].file_stem(),
                    &p.positions[..],
                    &p.indices[..],
                ))
            }),
        )?;
        println!(
            "önbellek: {n} kadın parçası -> {}",
            out.join(cache::DIR).display()
        );
        if let (true, Some(frames)) = (with_bonehub, &female_frames) {
            add_nlm_muscles(&nlm_dir(&raw_root), frames, &mut nodes, &mut systems_of, None)?;
        }
        if let (true, Some(frames)) = (with_bonehub, &female_frames) {
            deri::apply_to_nodes(&mut nodes, frames, &nlm_dir(&raw_root), &raw_root)?;
        }
        skin_outside_report(&nodes, &systems_of, "önce");
        pull_muscles_inside_skin(&mut nodes, &systems_of);
        skin_outside_report(&nodes, &systems_of, "sonra");
        // Taşma düzeltmesi için kadının son hâli (kas, kemik, son deri): `RUSTANATOMY_TASMA_DISA=<dosya>`.
        if let Some(p) = std::env::var_os("RUSTANATOMY_TASMA_DISA") {
            let keep = [System::Muscular, System::Skeletal, System::Integumentary];
            let n = cache::write_parts(
                Path::new(&p),
                nodes.iter().filter(|n| systems_of.get(&n.key).is_some_and(|s| keep.contains(s))).filter_map(|n| {
                    let p = n.part.as_ref()?;
                    Some((n.key.as_str(), systems_of[&n.key].file_stem(), &p.positions[..], &p.indices[..]))
                }),
            )?;
            println!("taşma dışa yazma: {n} kadın parçası -> {}", Path::new(&p).display());
        }
        // Kadın taşma düzeltmesi (`RUSTANATOMY_TASMA`, anahtar = düğüm anahtarı): kasların son konumu.
        let tasma = aktarim::tasma_haritasi("RUSTANATOMY_TASMA")?;
        if !tasma.is_empty() {
            let mut k = 0;
            for n in nodes.iter_mut() {
                if let (Some(pos), Some(p)) = (tasma.get(&n.key), n.part.as_mut()) {
                    anyhow::ensure!(pos.len() == p.positions.len(), "taşma düzeltmesi: {} köşe sayısı uyuşmuyor", n.key);
                    p.positions = pos.clone();
                    k += 1;
                }
            }
            println!("taşma düzeltmesi (kadın): {k} parça");
        }
        // Bitmiş kaslar: tek kas denemesinin (`dene.rs`) komşuları ve "önce" hali.
        cache::write_parts(
            &out.join(cache::DIR).join(cache::FINAL),
            nodes
                .iter()
                .filter(|n| systems_of.get(&n.key) == Some(&System::Muscular))
                .filter_map(|n| {
                    let p = n.part.as_ref()?;
                    Some((n.key.as_str(), System::Muscular.file_stem(), &p.positions[..], &p.indices[..]))
                }),
        )?;
        let info: BTreeMap<&str, &hra::HraNode> =
            nodes.iter().map(|n| (n.key.as_str(), n)).collect();

        let mut by_system: BTreeMap<System, Vec<ObjPart>> = BTreeMap::new();
        for n in &nodes {
            if let Some(p) = &n.part {
                by_system
                    .entry(systems_of[&n.key])
                    .or_default()
                    .push(p.clone());
            }
        }
        for (sys, ps) in &mut by_system {
            let tris_before = ps.iter().map(|p| p.triangles()).sum();
            let (t, _) = reduce_system(&mut ps.iter_mut().collect::<Vec<_>>(), TRI_BUDGET);
            if t > 0.0 {
                println!(
                    "female/{}: hata eşiği {:.3} mm",
                    sys.file_stem(),
                    t * 1000.0
                );
            }
            let glb_nodes: Vec<glb::Node> = ps
                .iter()
                .map(|p| glb::Node {
                    fma: p.concept.as_deref().unwrap_or(&p.file_id),
                    parts: vec![p],
                    material: shade(p.concept.as_deref().unwrap_or(&p.file_id)),
                })
                .collect();
            let (bytes, stats) = glb::build(&glb_nodes, &materials(*sys), HRA_COPYRIGHT)?;
            let path = female_models.join(format!("{}.glb", sys.file_stem()));
            fs::write(&path, bytes).with_context(|| format!("yazılamadı: {}", path.display()))?;
            table.push((format!("female/{}", sys.file_stem()), tris_before, stats));

            for p in ps.iter() {
                let key = p.concept.clone().unwrap_or_else(|| p.file_id.clone());
                let (min, max) = p.bounds();
                let n = info[key.as_str()];
                parts_json.push(PartJson {
                    fma: key.clone(),
                    name: Some(n.name.clone()),
                    system: *sys,
                    body: Body::Female,
                    parent: n.parent.clone(),
                    files: vec![p.file_id.clone()],
                    min,
                    max,
                    ontology: n.ontology.clone(),
                    approx: key.starts_with("MALE:") || key.starts_with("DONOR:"),
                });
            }
        }
        // Grup düğümlerinin adları (üst yapı olarak gösterilir).
        extra_names.extend(
            nodes
                .iter()
                .filter(|n| n.part.is_none())
                .map(|n| (n.key.clone(), n.name.clone())),
        );
    } else {
        eprintln!(
            "uyarı: {} yok, kadın beden atlandı (scripts/fetch-data.sh)",
            hra_dir.display()
        );
    }

    // 5: parts.json, terms.json
    let split: Vec<&str> = {
        let mut seen: BTreeMap<&str, BTreeSet<System>> = BTreeMap::new();
        for p in &parts_json {
            seen.entry(&p.fma).or_default().insert(p.system);
        }
        seen.into_iter()
            .filter(|(_, s)| s.len() > 1)
            .map(|(f, _)| f)
            .collect()
    };
    write_json(&out.join("parts.json"), &parts_json)?;
    // Japonca adlar: BodyParts3D listeleri (ja.rs); yoksa yalnız elle yazılanlar.
    let ja_dir = raw_root.join("bodyparts3d");
    let ja_lists = if ja_dir.join("isa_parts_list.txt").exists() {
        let l = ja::Lists::read(&ja_dir)?;
        println!("Japonca liste: {} kavram", l.len());
        Some(l)
    } else {
        eprintln!(
            "uyarı: {} yok, Japonca adlar yalnız data/terms/ja.tsv'den (scripts/fetch-data.sh)",
            ja_dir.join("isa_parts_list.txt").display()
        );
        None
    };
    let terms = terms_json(
        &parts_json,
        &extra_names,
        &raw_root.join("../terms"),
        ja_lists.as_ref(),
    )?;
    write_json(&out.join("terms.json"), &terms.table)?;

    // Japonca font: terimlerdeki ve arayüzdeki (`rustanatomy` dil düğmesi "日本語") karakterler.
    if raw_root.join(font::SOURCE).exists() {
        let mut text = String::from("日本語");
        for t in terms.table.values().filter_map(|m| m.get(Lang::Ja.code())) {
            text.push_str(&t.name);
            for s in &t.synonyms {
                text.push_str(s);
            }
        }
        println!("{}", font::write(&raw_root, &out, &text)?);
    } else {
        eprintln!(
            "uyarı: {} yok, Japonca font yazılmadı (scripts/fetch-data.sh)",
            raw_root.join(font::SOURCE).display()
        );
    }

    report(&table, &fallback, &split, &terms.missing);
    Ok(())
}

/// VHF bacak setini (Andreassen vd.) kadın bedenine ekler: segment başına HRA'ya hizalanır (`vhf.rs`),
/// HRA'nın diz dosyasındaki femur/tibia/fibula/patella VHF'ninkilerle değiştirilir.
/// Kas -> kas sistemi; kemik, kıkırdak, bağ -> iskelet.
/// BoneHub kadın iskeletini (omurga, kaburgalar, sternum, kafatası, kollar, eller, ayaklar) ekler
/// (`bonehub.rs`). Denetim: HRA beyninin kafatasına uzaklığı.
fn add_bonehub<'m>(
    dir: &Path,
    nodes: &mut Vec<hra::HraNode>,
    systems: &mut BTreeMap<String, System>,
    male: &dyn Fn(&str) -> Option<&'m ObjPart>,
) -> Result<(BTreeSet<String>, frames::Frames)> {
    let start = std::time::Instant::now();
    let bones = bonehub::read_dir(dir)?;
    let placed = {
        let by_key: BTreeMap<&str, &ObjPart> = nodes
            .iter()
            .filter_map(|n| n.part.as_ref().map(|p| (n.key.as_str(), p)))
            .collect();
        let by_name: BTreeMap<&str, &ObjPart> = nodes
            .iter()
            .filter_map(|n| n.part.as_ref().map(|p| (n.name.as_str(), p)))
            .collect();
        let need = |k: &str| {
            by_key
                .get(k)
                .copied()
                .with_context(|| format!("HRA'da yok: {k}"))
        };
        let head = bonehub::HeadAnchors {
            brain: by_key
                .iter()
                .filter(|(k, _)| k.starts_with("HRA:Allen_"))
                .map(|(_, p)| *p)
                .collect(),
            upper_teeth: need("HRA:VH_F_set_of_upper_jaw_teeth")?,
            lower_teeth: need("HRA:VH_F_set_of_lower_jaw_teeth")?,
        };
        bonehub::place(
            bones,
            |k| by_key.get(k).copied(),
            |level| {
                by_name
                    .get(format!("intervertebral disk of {level}").as_str())
                    .copied()
            },
            head,
        )?
    };
    // HRA sternum + manubrium yalnız BoneHub sternumunu hizalamak içindi; BoneHub sternumu manubriumu da
    // içeriyor (z 1244-1421 mm). İkisi birden kalınca üst üste biniyordu (13 Ara 2026 ekran görüntüsü).
    for key in ["HRA:VH_F_sternum", "HRA:VH_F_manubrium"] {
        nodes.retain(|n| n.key != key);
        systems.remove(key);
    }
    // Denetim: beyin (sinir sistemi, Y > 0,65 m) kafatasının içinde mi? Ortanca uzaklık iç yüzeye.
    {
        let skull: Vec<&ObjPart> = placed
            .iter()
            .filter(|p| p.key == "BH:SKULL_CRANIAL_MAXILLA")
            .map(|p| &p.part)
            .collect();
        let brain: Vec<&ObjPart> = nodes
            .iter()
            .filter(|n| systems.get(&n.key) == Some(&System::Nervous))
            .filter_map(|n| n.part.as_ref())
            .filter(|p| p.bounds().0[1] > 0.65)
            .collect();
        let grid = icp::Grid::new(vhf::sample(&skull, 300_000), 0.004);
        let mut d: Vec<f64> = vhf::sample(&brain, 20_000)
            .into_iter()
            .map(|q| grid.nearest(q, 0.1).map_or(0.1, |x| x.1.sqrt()) * 1000.0)
            .collect();
        d.sort_by(f64::total_cmp);
        let (smin, smax) = obj::bounds(
            &skull
                .iter()
                .flat_map(|p| <[_; 2]>::from(p.bounds()))
                .collect::<Vec<_>>(),
        );
        let (bmin, bmax) = obj::bounds(
            &brain
                .iter()
                .flat_map(|p| <[_; 2]>::from(p.bounds()))
                .collect::<Vec<_>>(),
        );
        let inside = (0..3).all(|i| bmin[i] >= smin[i] && bmax[i] <= smax[i]);
        println!(
            "bonehub denetim: beyin -> kafatası ortanca {:.1} mm, %10 {:.1} mm; beyin kutusu kafatası kutusunun içinde: {inside}",
            d[d.len() / 2],
            d[d.len() / 10]
        );
    }
    // Dirsek: BT'nin dairesel görüş alanı humerus, radius ve ulnayı yandan kesiyor (`bonehub::FOV_*`).
    // Görüş alanı dışında kalan dilim bir bağışçıdan doldurulur (`arm::fill_outside`); kadının düz kesik
    // yüzü bağışçının içinde kalır. Humerus: başka bir kadının tam humerusu (Utah, `DONOR:`); radius/ulna: açık
    // kadın kaynağı yok, erkek model (`MALE:`). İkisi de yaklaşık.
    let utah = dir.join("../utah-shoulder/stl");
    let mut placed = placed;
    for (side, s, side_word, u) in [
        ("LEFT", "left", "Left", "L"),
        ("RIGHT", "right", "Right", "R"),
    ] {
        let donor_humerus = {
            let f = utah.join(format!("{UTAH_HUMERUS}_{u}.stl"));
            let bytes = fs::read(&f)
                .with_context(|| format!("{} yok (scripts/fetch-data.sh)", f.display()))?;
            let mut part = stl::parse(&format!("{UTAH_HUMERUS}_{u}"), &bytes)?;
            (part.positions, part.indices) = simplify::weld(&part.positions, &part.indices);
            part
        };
        for (bone, what) in [
            ("HUMERUS", "humerus"),
            ("RADIUS", "radius"),
            ("ULNA", "ulna"),
        ] {
            if bonehub::complete_path(dir, &format!("{bone}_{side}")).exists() {
                println!("dirsek {side_word} {what}: kadının kendi kesitlerinden tam, dolgu yok");
                continue;
            }
            let i = placed
                .iter()
                .position(|p| p.key == format!("BH:{bone}_{side}"))
                .with_context(|| format!("BoneHub'da yok: {bone}_{side}"))?;
            let to_raw = placed[i]
                .from_raw
                .context("BoneHub dönüşümü yok")?
                .inverse();
            let outside = |p: icp::V3, margin: f64| bonehub::outside_fov(to_raw.apply(p), margin);
            let (prefix, donor, missing_distal, with_scale, origin) = match bone {
                "HUMERUS" => ("DONOR", &donor_humerus, true, true, "another woman's scan"),
                _ => {
                    let fma = match (bone, s) {
                        ("RADIUS", "left") => "FMA23465",
                        ("RADIUS", _) => "FMA23464",
                        (_, "left") => "FMA23468",
                        _ => "FMA23467",
                    };
                    let m = male(fma).with_context(|| format!("erkek modelde yok: {fma}"))?;
                    // Kısmi kemikte ölçek çöküyor (radius 0,77-0,91, 7 Ara 2026): ölçeksiz.
                    ("MALE", m, false, false, "male model")
                }
            };
            let (mut part, rep) =
                arm::fill_outside(donor, &placed[i].part, missing_distal, with_scale, &outside);
            println!("dirsek {side_word} {what}: {rep}");
            if part.indices.is_empty() {
                continue;
            }
            let key = format!("{prefix}:{what}_outside_ct_{side}");
            part.file_id = key.split_once(':').unwrap().1.to_owned();
            part.concept = Some(key.clone());
            placed.push(bonehub::Placed {
                key,
                name: format!(
                    "{s} {what}, part outside the CT field (approximate, adapted from {origin})"
                ),
                group: format!("BH:UPPER_EXTREMITY_{side}"),
                part,
                from_raw: None,
            });
        }
    }
    // Hyoid: BoneHub'da yok; aynı kadının BT'sinden segmente edilir (`ct.rs`). Boyun yapısı olduğu için
    // C3'ün dönüşümüyle taşınır (hyoid C3 hizasında).
    let ct_path = dir.join("..").join(FEMALE_CT);
    let with_hyoid = ct_path.exists();
    if with_hyoid {
        let (pos, idx, vol) = ct::hyoid(&ct_path)?;
        let c3 = placed
            .iter()
            .find(|p| p.key == "BH:VERTEBRA_C3")
            .and_then(|p| p.from_raw)
            .context("C3 dönüşümü yok")?;
        let key = "CT:FMA52749".to_owned();
        let mut part = ct::to_part("FMA52749", &pos, idx);
        for v in &mut part.positions {
            *v = c3.apply(v.map(f64::from)).map(|x| x as f32);
        }
        (part.positions, part.indices) = simplify::weld(&part.positions, &part.indices);
        part.concept = Some(key.clone());
        println!(
            "hyoid (BT): {vol:.0} mm³ voksel hacmi, yüzey hacmi {:.0} mm³, {} üçgen",
            simplify::volume(&part.positions, &part.indices) * 1e9,
            part.triangles()
        );
        placed.push(bonehub::Placed {
            key,
            name: "hyoid bone".into(),
            group: "BH:SKULL".into(),
            part,
            from_raw: None,
        });
    } else {
        eprintln!("uyarı: {} yok, hyoid erkekten uyarlanır", ct_path.display());
    }
    // Kostal kıkırdaklar 1-10: aynı kadının BT'sinden (`costal.rs`). Köşe başına karışık dönüşüm: kaburga ucunda
    // kaburganın dönüşümü, hedefte sternumun (1-7) ya da bir üstteki kıkırdağın (8-10) taşınması; arada yumuşak geçiş.
    let mut ct_fmas: BTreeSet<String> = BTreeSet::new();
    if with_hyoid {
        ct_fmas.insert("FMA52749".into());
    }
    if ct_path.exists() {
        let raw_of = |key: &str| -> Result<(costal::Mesh, Similarity)> {
            let p = placed
                .iter()
                .find(|p| p.key == key)
                .with_context(|| format!("BoneHub'da yok: {key}"))?;
            let t = p.from_raw.context("BoneHub dönüşümü yok")?;
            let inv = t.inverse();
            let pos = p
                .part
                .positions
                .iter()
                .map(|v| ct::raw_to_lps_mm(inv.apply(v.map(f64::from))))
                .collect();
            Ok((
                costal::Mesh {
                    pos,
                    idx: p.part.indices.clone(),
                },
                t,
            ))
        };
        let mut ribs = Vec::new();
        let mut rib_t: BTreeMap<(u32, bool), Similarity> = BTreeMap::new();
        let mut others = Vec::new();
        for k in 1..=12 {
            for left in [false, true] {
                let side = if left { "LEFT" } else { "RIGHT" };
                let (mesh, t) = raw_of(&format!("BH:RIB_{k}_{side}"))?;
                if k <= 10 {
                    rib_t.insert((k, left), t);
                    ribs.push(costal::Rib { k, left, mesh });
                } else {
                    others.push(mesh); // 11-12: yalnız kemik maskesi
                }
            }
        }
        for side in ["LEFT", "RIGHT"] {
            others.push(raw_of(&format!("BH:CLAVICLE_{side}"))?.0);
        }
        let (sternum, st_t) = raw_of("BH:STERNUM")?;
        let cartilages = costal::segment_all(&ct_path, &ribs, &sternum, &others)?;
        // Yerleştirme: kıkırdak k'nin p noktası. t = p'nin uç->hedef parçasındaki oranı (yumuşatılmış).
        let info: BTreeMap<(u32, bool), (costal::V3, costal::V3)> = cartilages
            .iter()
            .map(|c| ((c.k, c.left), (c.tip, c.target)))
            .collect();
        fn place_at(
            k: u32,
            left: bool,
            p: costal::V3,
            info: &BTreeMap<(u32, bool), (costal::V3, costal::V3)>,
            rib_t: &BTreeMap<(u32, bool), Similarity>,
            st_t: &Similarity,
        ) -> icp::V3 {
            let raw = ct::lps_mm_to_raw(p).map(f64::from);
            let a = rib_t[&(k, left)].apply(raw);
            let b = if k <= 7 || !info.contains_key(&(k - 1, left)) {
                st_t.apply(raw)
            } else {
                place_at(k - 1, left, p, info, rib_t, st_t)
            };
            let (tip, target) = info[&(k, left)];
            let t = costal::segment(p, tip, target).0;
            let w = t * t * (3.0 - 2.0 * t);
            [0, 1, 2].map(|i| a[i] + w * (b[i] - a[i]))
        }
        let mut report = Vec::new();
        for c in &cartilages {
            let Some(fma) = costal::fma(c.k, c.left) else {
                continue;
            };
            if !c.reached || c.mesh.idx.is_empty() {
                eprintln!(
                    "uyarı: {} BT'den çıkarılamadı (orta hat hedefe varmadı), erkekten uyarlanır",
                    costal::name(c.k, c.left)
                );
                continue;
            }
            // Uyum farkı: hedefte kaburga dönüşümü ile hedef dönüşümünün ayrıldığı mesafe.
            let raw_target = ct::lps_mm_to_raw(c.target).map(f64::from);
            let gap = {
                let a = rib_t[&(c.k, c.left)].apply(raw_target);
                let b = place_at(c.k, c.left, c.target, &info, &rib_t, &st_t);
                (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt() * 1000.0
            };
            let key = format!("CT:{fma}");
            let mut part = ObjPart {
                file_id: fma.to_owned(),
                positions: c
                    .mesh
                    .pos
                    .iter()
                    .map(|p| place_at(c.k, c.left, *p, &info, &rib_t, &st_t).map(|x| x as f32))
                    .collect(),
                indices: c.mesh.idx.clone(),
                ..Default::default()
            };
            (part.positions, part.indices) = simplify::weld(&part.positions, &part.indices);
            part.concept = Some(key.clone());
            report.push(format!(
                "{}{} {:.1} cm³ (fark {gap:.0} mm)",
                c.k,
                if c.left { "L" } else { "R" },
                c.volume_mm3 / 1000.0
            ));
            ct_fmas.insert(fma.to_owned());
            placed.push(bonehub::Placed {
                key,
                name: costal::name(c.k, c.left),
                group: "BH:THORAX".into(),
                part,
                from_raw: None,
            });
        }
        println!("kostal kıkırdak (BT): {}", report.join(", "));
    }
    // BT <-> yerleştirilmiş dönüşüm (frames.rs): her BoneHub kemiğinin dönüşümü + ham çerçevede yüzey örnekleri.
    // Görüş alanı dışı dolgular da ait oldukları kemiğin dönüşümüyle ayrı girdi olarak (14 Ara 2026): yoksa dirseğin
    // altındaki doku humerusla taşınıp deriden taşıyordu (sağ brachioradialis yüzeyinin %43'ü dışarıda; dışarıdaki
    // köşelerin %75'inde humerus baskın).
    let fill_bone = |key: &str| -> Option<String> {
        let (_, rest) = key.split_once(':')?;
        let (what, side) = rest.split_once("_outside_ct_")?;
        Some(format!("BH:{}_{side}", what.to_uppercase()))
    };
    let frames = frames::Frames::new(
        placed
            .iter()
            .filter_map(|p| {
                let t = match p.from_raw {
                    Some(t) => t,
                    None => {
                        let bone = fill_bone(&p.key)?;
                        placed.iter().find(|b| b.key == bone)?.from_raw?
                    }
                };
                let inv = t.inverse();
                let pts = p
                    .part
                    .positions
                    .iter()
                    .map(|v| inv.apply(v.map(f64::from)))
                    .collect();
                Some((p.key.clone(), t, pts))
            })
            .collect(),
        400,
    );
    let mut groups = BTreeSet::new();
    for p in placed {
        if groups.insert(p.group.clone()) {
            nodes.push(hra::HraNode {
                key: p.group.clone(),
                name: bonehub::group_name(p.group.trim_start_matches("BH:")),
                ontology: None,
                parent: None,
                part: None,
            });
        }
        systems.insert(p.key.clone(), System::Skeletal);
        nodes.push(hra::HraNode {
            ontology: p.key.strip_prefix("CT:").map(str::to_owned),
            key: p.key,
            name: p.name,
            parent: Some(p.group),
            part: Some(p.part),
        });
    }
    println!("bonehub: bitti ({:.1} sn)", start.elapsed().as_secs_f32());
    Ok((ct_fmas, frames))
}

/// Adım 3b: erkek üst gövde kasları + kostal kıkırdaklar + hyoid, kadın iskeletine uyarlanır (`adapt.rs`).
// Kadının kendi BT'sinden çıkarılan yapılar (`own_fmas`: hyoid, kostal kıkırdaklar) erkekten alınmaz. NLM kasları
/// burada erkekten alınır, sonra `add_nlm_muscles` onları şablon olarak kullanır.
/// Anahtar `MALE:<FMA>`, parts.json'da `approx: true`, panelde "yaklaşık".
fn add_male_adapted(
    groups: &BTreeMap<System, BTreeMap<String, Vec<&ObjPart>>>,
    name_of: &dyn Fn(&str) -> Option<String>,
    own_fmas: &BTreeSet<String>,
    nodes: &mut Vec<hra::HraNode>,
    systems: &mut BTreeMap<String, System>,
) -> Result<()> {
    let start = std::time::Instant::now();
    // Erkek kemik adı -> FMA (iskelet ve "diğer": sternum gövdesi orada).
    let mut by_name: BTreeMap<String, String> = BTreeMap::new();
    for sys in [System::Skeletal, System::Other] {
        for fma in groups.get(&sys).into_iter().flat_map(|g| g.keys()) {
            if let Some(n) = name_of(fma) {
                by_name.entry(n).or_insert_with(|| fma.clone());
            }
        }
    }
    let male_fma = |n: &str| by_name.get(n).cloned();
    let male = |fma: &str| -> Vec<&ObjPart> {
        groups
            .values()
            .filter_map(|g| g.get(fma))
            .flat_map(|v| v.iter().copied())
            .collect()
    };
    let anchors = adapt::anchors(&male_fma)?;
    let fitted: Vec<Similarity> = {
        let female: BTreeMap<&str, &ObjPart> = nodes
            .iter()
            .filter_map(|n| n.part.as_ref().map(|p| (n.key.as_str(), p)))
            .collect();
        adapt::fit_anchors(&anchors, &male, &|k| female.get(k).copied())?
            .iter()
            .map(|x| x.0)
            .collect()
    };
    if let Some(d) = std::env::var_os("RUSTANATOMY_AKTARIM_DISA") {
        let female = |k: &str| nodes.iter().find(|n| n.key == k).and_then(|n| n.part.clone());
        aktarim::write(Path::new(&d), &anchors, &fitted, groups, &female)?;
    }
    let skin = adapt::Skin::new(&anchors, &male, fitted.clone());
    // Komşu kemiklerin dönme farkı (büyükse doğrusal harmanlama orada kası çökertir).
    let idx = |n: &str| anchors.iter().position(|a| a.name == n);
    let pairs: Vec<String> = ["right", "left"]
        .iter()
        .flat_map(|s| {
            [("radius", "ulna"), ("humerus", "radius"), ("humerus", "ulna"), ("scapula", "humerus")]
                .map(|(a, b)| (format!("{s} {a}"), format!("{s} {b}")))
        })
        .filter_map(|(a, b)| Some(format!("{a}/{b} {:.0}°", skin.relative_angle(idx(&a)?, idx(&b)?))))
        .collect();
    println!("uyarlama: komşu kemik dönme farkları: {}", pairs.join(", "));

    // Taşınacaklar: üst gövde kasları (bacak/kalça VHF'de gerçek) + kostal kıkırdak + hyoid.
    let mut items: Vec<(String, String, System)> = Vec::new();
    let mut skipped = 0;
    for (sys, g) in groups {
        for fma in g.keys() {
            let Some(name) = name_of(fma) else { continue };
            let take = match sys {
                System::Muscular => {
                    if adapt::is_lower_limb(&name) && !adapt::vhf_eksik(&name) && adapt::kiris_vhf(&name).is_none() {
                        skipped += 1;
                        false
                    } else {
                        !own_fmas.contains(fma)
                    }
                }
                System::Skeletal => {
                    // Sternum (22 Ara 2026, kullanıcı kararı): BoneHub BT bölütlemesinin sternumu pürüzlü ve parçalı; erkeğin
                    // sternumu taşınır, `BH:STERNUM` aşağıda çıkarılır.
                    // Kostal kıkırdaklar da (22 Ara 2026, kullanıcı kararı) erkekten: BT'den çıkanların sternal uçları pürüzlü;
                    // kadının `CT:` kıkırdakları aşağıda çıkarılır. Hyoid kadının BT'sinden kalır.
                    name.contains("costal cartilage")
                        || matches!(name.as_str(), "manubrium" | "body of sternum" | "xiphoid process")
                        || (name == "hyoid bone" && !own_fmas.contains(fma))
                }
                _ => false,
            };
            if take {
                items.push((fma.clone(), name, *sys));
            }
        }
    }
    let group = "MALE:adapted".to_owned();
    let mut new_nodes = vec![hra::HraNode {
        key: group.clone(),
        name: "structures adapted from male model (approximate)".into(),
        ontology: None,
        parent: None,
        part: None,
    }];
    let (mut muscles, mut other) = (0, 0);
    let iters = adapt::smooth_iters();
    let mut reps: Vec<(String, adapt::TransferReport)> = Vec::new();
    let mut raw_kept = 0;
    // Binme karşılaştırması için özgün erkek kasları (yalnız kas).
    let mut originals: Vec<(String, ObjPart)> = Vec::new();
    let aktarilmis: BTreeMap<String, Vec<[f32; 3]>> = match std::env::var_os("RUSTANATOMY_AKTARIM") {
        Some(p) if !p.is_empty() => cache::read_parts(Path::new(&p))?.into_iter().map(|c| (c.key, c.positions)).collect(),
        _ => BTreeMap::new(),
    };
    let mut aktarim_n = 0;
    let mut kiris_n = 0;
    for (fma, name, sys) in items {
        // Kiriş: VHF kasının alt ucunun 1 cm üstünden kesim yüksekliği (glTF Y yukarı). VHF kası yoksa kas hiç alınmaz.
        let kesim: Option<f32> = match adapt::kiris_vhf(&name) {
            Some(v) => {
                let yan = if name.starts_with("left ") { "Left" } else { "Right" };
                let key = format!("VHF:{yan}_Muscle_{v}");
                match nodes.iter().find(|n| n.key == key).and_then(|n| n.part.as_ref()) {
                    Some(p) => Some(p.positions.iter().map(|q| q[1]).fold(f32::INFINITY, f32::min) + 0.01),
                    None => {
                        println!("uyarı: kiriş için {key} yok, {name} alınmadı");
                        continue;
                    }
                }
            }
            None => None,
        };
        let name = if kesim.is_some() { format!("tendon of {name}") } else { name };
        let ps = male(&fma);
        let mut merged = ObjPart::default();
        for p in ps {
            let base = merged.positions.len() as u32;
            merged.positions.extend(&p.positions);
            merged.indices.extend(p.indices.iter().map(|i| i + base));
        }
        // Anatomi aktarımı (`aktarim.rs`, `scripts/aktarim/`): bütün beden tek hacim alanıyla taşınmış hâl varsa o alınır.
        if let Some(pos) = aktarilmis.get(&format!("MALE:{fma}")) {
            anyhow::ensure!(pos.len() == merged.positions.len(), "aktarım: {fma} köşe sayısı uyuşmuyor");
            let mut part = ObjPart { positions: pos.clone(), indices: merged.indices.clone(), ..Default::default() };
            aktarim_n += 1;
            if let Some(c) = kesim {
                part = adapt::alttan_kes(&part, c);
                kiris_n += 1;
                muscles += 1;
            } else if sys == System::Muscular {
                originals.push((fma.clone(), merged.clone()));
                muscles += 1;
            } else {
                other += 1;
            }
            let key = format!("MALE:{fma}");
            part.file_id = fma.clone();
            part.concept = Some(key.clone());
            systems.insert(key.clone(), sys);
            new_nodes.push(hra::HraNode { key, name, ontology: Some(fma), parent: Some(group.clone()), part: Some(part) });
            continue;
        }
        // Yumuşatılmış hâl ham hâlden bozuksa (el içi kaslarında oluyor: parmak kemikleri farklı dönüyor) ham kalır.
        let (mut part, rep) = {
            let s = adapt::transfer_smoothed(&skin, &merged, iters);
            let r = adapt::transfer_smoothed(&skin, &merged, 0);
            let bad = |x: &adapt::TransferReport| x.flipped_pct + x.stretched_pct;
            if iters > 0 && bad(&s.1) > bad(&r.1) {
                raw_kept += 1;
                r
            } else {
                s
            }
        };
        if let Some(c) = kesim {
            part = adapt::alttan_kes(&part, c);
            kiris_n += 1;
        } else if sys == System::Muscular {
            reps.push((fma.clone(), rep));
            originals.push((fma.clone(), merged.clone()));
        }
        let key = format!("MALE:{fma}");
        part.file_id = key.trim_start_matches("MALE:").to_owned();
        part.concept = Some(key.clone());
        if sys == System::Muscular {
            muscles += 1;
        } else {
            other += 1;
        }
        systems.insert(key.clone(), sys);
        new_nodes.push(hra::HraNode {
            key,
            name,
            ontology: Some(fma),
            parent: Some(group.clone()),
            part: Some(part),
        });
    }
    if !aktarilmis.is_empty() {
        println!("uyarlama: {aktarim_n} parça anatomi aktarımından (RUSTANATOMY_AKTARIM)");
    }
    println!("uyarlama: {kiris_n} kiriş erkekten (VHF uzun bacak kaslarının ayak bileği altı)");
    male_overlap_report(&originals, &new_nodes);
    // Teşhis dökümü (`ADAPT_DUMP=<dosya>`): özgün erkek kasları (`ORIG:<FMA>`) ve kemikleri (`ORIGBONE:<FMA>`),
    // önbellek biçiminde (`cache.rs`); `forearm_view` testi okur.
    if let Some(path) = std::env::var_os("ADAPT_DUMP") {
        let mut entries: Vec<(String, String, ObjPart)> = originals
            .iter()
            .map(|(f, p)| (format!("ORIG:{f}"), "muscular".to_owned(), p.clone()))
            .collect();
        // Oturtulmuş erkek kemikleri (`FITBONE:<çapa adı>`): çapanın erkek kemikleri kendi dönüşümüyle taşınmış.
        for (a, t) in anchors.iter().zip(&fitted) {
            let mut merged = ObjPart::default();
            for p in a.male.iter().flat_map(|f| male(f)) {
                let base = merged.positions.len() as u32;
                merged
                    .positions
                    .extend(p.positions.iter().map(|q| t.apply(q.map(f64::from)).map(|v| v as f32)));
                merged.indices.extend(p.indices.iter().map(|i| i + base));
            }
            entries.push((format!("FITBONE:{}", a.name), "skeletal".to_owned(), merged));
        }
        if let Some(g) = groups.get(&System::Skeletal) {
            for (fma, ps) in g {
                let mut merged = ObjPart::default();
                for p in ps {
                    let base = merged.positions.len() as u32;
                    merged.positions.extend(&p.positions);
                    merged.indices.extend(p.indices.iter().map(|i| i + base));
                }
                entries.push((format!("ORIGBONE:{fma}"), "skeletal".to_owned(), merged));
            }
        }
        let n = cache::write_parts(
            Path::new(&path),
            entries
                .iter()
                .map(|(k, s, p)| (k.as_str(), s.as_str(), p.positions.as_slice(), p.indices.as_slice())),
        )?;
        println!("uyarlama dökümü: {n} parça -> {}", Path::new(&path).display());
    }
    let kikirdak: BTreeSet<String> = new_nodes
        .iter()
        .filter(|n| n.name.contains("costal cartilage"))
        .filter_map(|n| n.ontology.clone())
        .collect();
    let sternum_erkekten = new_nodes.iter().filter(|n| matches!(n.name.as_str(), "manubrium" | "body of sternum" | "xiphoid process")).count();
    nodes.extend(new_nodes);
    let once = nodes.len();
    nodes.retain(|n| !n.key.strip_prefix("CT:").is_some_and(|f| kikirdak.contains(f)));
    println!("uyarlama: kostal kıkırdaklar erkekten ({}), kadının BT kıkırdağı çıkarıldı: {}", kikirdak.len(), once - nodes.len());
    if sternum_erkekten == 3 {
        nodes.retain(|n| n.key != "BH:STERNUM");
        systems.remove("BH:STERNUM");
        println!("uyarlama: sternum erkekten (3 parça), BH:STERNUM çıkarıldı");
    }
    // Taşımanın bozduğu üçgenler (özgün erkek ağına göre): ortanca, %90'lık, en kötü 5.
    let mut f: Vec<f64> = reps.iter().map(|r| r.1.flipped_pct).collect();
    let mut g: Vec<f64> = reps.iter().map(|r| r.1.stretched_pct).collect();
    f.sort_by(f64::total_cmp);
    g.sort_by(f64::total_cmp);
    let q = |v: &[f64], x: f64| v.get(((v.len() as f64 - 1.0) * x) as usize).copied().unwrap_or(0.0);
    reps.sort_by(|a, b| (b.1.flipped_pct + b.1.stretched_pct).total_cmp(&(a.1.flipped_pct + a.1.stretched_pct)));
    println!(
        "uyarlama kalitesi (yumuşatma {iters} tur, {raw_kept} parça ham kaldı): ters ortanca {:.2}% %90 {:.2}%, gerilmiş ortanca {:.2}% %90 {:.2}%; en kötü: {}",
        q(&f, 0.5),
        q(&f, 0.9),
        q(&g, 0.5),
        q(&g, 0.9),
        reps.iter()
            .take(5)
            .map(|(k, r)| format!("{k} ters {:.1}% gerilmiş {:.1}%", r.flipped_pct, r.stretched_pct))
            .collect::<Vec<_>>()
            .join(", ")
    );
    if let Some((_, r)) = reps.iter().find(|r| r.0 == "FMA33586") {
        println!("uyarlama kalitesi FMA33586: ters {:.1}% gerilmiş {:.1}%", r.flipped_pct, r.stretched_pct);
    }
    println!(
        "uyarlama: {muscles} kas, {other} kıkırdak/hyoid erkekten kadına taşındı; {skipped} bacak/kalça kası atlandı (VHF'de gerçek) ({:.1} sn)",
        start.elapsed().as_secs_f32()
    );
    Ok(())
}

/// NLM kas klasörü: `labels.bin` (kas bölme çıktısı) + `nlm-ince.json` (`nlm::NlmToCt`).
/// Yer: `RUSTANATOMY_NLM_DIR` ortam değişkeni; yoksa `<raw>/nlm-vhf/derived/`. Neden `data/raw` altı: etiket hacmi
/// ~0,5 GB ve hat dışında (testlerle) üretiliyor; `data/raw/` zaten git dışı ve hattın tek girdi kökü.
const NLM_DIR_ENV: &str = "RUSTANATOMY_NLM_DIR";

fn nlm_dir(raw_root: &Path) -> PathBuf {
    std::env::var_os(NLM_DIR_ENV)
        .map(PathBuf::from)
        .unwrap_or_else(|| raw_root.join("nlm-vhf/derived"))
}

// Adım 3c: üst gövde kasları kadının kendi renkli kesitlerinden. Etiket başına kaba yüzey (`nlm_muscles.rs`) hedef;
/// aynı kasın erkekten uyarlanmış hali (`MALE:<FMA>`, önce `add_male_adapted` ekler) şablon olup hedefe uydurulur
/// (`fit_template.rs`). Uyum iyiyse düğüm `NLM:<FMA>` olur (yaklaşık değil; panelde "kaynak: bu kadının renkli
/// kesitlerinden"), değilse erkek hali kalır. Döner: dönüştürülen FMA'lar. Dosyalar yoksa hiçbir şey yapmaz.
/// Kas başına deri dışı oranı (14 Ara 2026): köşelerin kadın derisinin (`HRA:VH_F_skin`) 2 mm'den fazla dışında
/// kalan payı. Kaynak başına (`NLM:` / `MALE:`) ortanca, %10'u aşan sayısı ve en kötüler yazdırılır.
fn skin_outside_report(nodes: &[hra::HraNode], systems: &BTreeMap<String, System>, tag: &str) {
    let Some(skin) = nodes.iter().find(|n| n.key == "HRA:VH_F_skin").and_then(|n| n.part.as_ref()) else {
        return;
    };
    let field = arm::SkinField::new(skin);
    for src in ["NLM:", "MALE:"] {
        let mut rows: Vec<(f64, &str)> = nodes
            .iter()
            .filter(|n| n.key.starts_with(src) && systems.get(&n.key) == Some(&System::Muscular))
            .filter_map(|n| {
                let p = n.part.as_ref()?;
                let out = p
                    .positions
                    .iter()
                    .filter(|q| field.depth(q.map(f64::from)) < -0.002)
                    .count();
                Some((out as f64 / p.positions.len().max(1) as f64, n.key.as_str()))
            })
            .collect();
        if rows.is_empty() {
            continue;
        }
        rows.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut v: Vec<f64> = rows.iter().map(|r| r.0).collect();
        v.sort_by(f64::total_cmp);
        println!(
            "deri dışı {tag} ({src} {} kas, 2 mm'den dışarıda köşe): ortanca {:.1}%, %10'u aşan {}; en kötü: {}",
            rows.len(),
            v[v.len() / 2] * 100.0,
            rows.iter().filter(|r| r.0 > 0.1).count(),
            rows.iter()
                .take(10)
                .map(|r| format!("{} {:.0}%", r.1, r.0 * 100.0))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
}

/// Kasları (`NLM:`, `MALE:`) deri içine çeker (`arm::SkinField::pull_inside`): 1 mm içeride, 5 cm'den dışarıdaki
/// köşeye dokunmadan, itme 15 turda komşulara yayılır.
fn pull_muscles_inside_skin(nodes: &mut [hra::HraNode], systems: &BTreeMap<String, System>) {
    let Some(skin) = nodes.iter().find(|n| n.key == "HRA:VH_F_skin").and_then(|n| n.part.clone()) else {
        return;
    };
    let field = arm::SkinField::new(&skin);
    let (mut muscles, mut verts) = (0, 0);
    for n in nodes.iter_mut() {
        if !(n.key.starts_with("NLM:") || n.key.starts_with("MALE:")) || systems.get(&n.key) != Some(&System::Muscular) {
            continue;
        }
        let Some(p) = n.part.as_mut() else { continue };
        let k = field.pull_inside(&mut p.positions, &p.indices, 0.001, 0.05, 15);
        if k > 0 {
            muscles += 1;
            verts += k;
            p.normals.clear();
        }
    }
    println!("deri içine çekme: {muscles} kas, {verts} köşe itildi");
}

/// `nlm-yuzey/<FMA>.stl` (NLM mm: x, y, kesit no): kas yüzeyi şablonsuz, yerleştirilmiş çerçevede. Yoksa `None`.
fn direct_surface(
    dir: &Path,
    fma: &str,
    map: &nlm::NlmToCt,
    frames: &frames::Frames,
) -> Result<Option<ObjPart>> {
    let f = dir.join("nlm-yuzey").join(format!("{fma}.stl"));
    if !f.exists() {
        return Ok(None);
    }
    let raw = stl::parse(fma, &fs::read(&f)?)?;
    let (pos, idx) = simplify::weld(&raw.positions, &raw.indices);
    let (pos, idx) = if idx.len() / 3 > 20_000 {
        simplify::simplify(&pos, &idx, 20_000)
    } else {
        (pos, idx)
    };
    let positions: Vec<[f32; 3]> = pos
        .iter()
        .map(|p| {
            // `stl::parse`: (x, y, z) mm -> (-x, z, y) m.
            let q = [-p[0], p[2], p[1]].map(|v| f64::from(v) * 1000.0);
            frames.ct_to_placed_tissue(map.nlm_to_ct(q)).map(|v| v as f32)
        })
        .collect();
    Ok(Some(ObjPart {
        file_id: fma.to_owned(),
        concept: Some(format!("NLM:{fma}")),
        positions,
        indices: idx,
        ..Default::default()
    }))
}

/// Bir NLM yüzeyinin ağır hesabı (`nlm_muscle_outcome`); düğümlere `add_nlm_muscles` uygular. `ni`: şablon düğümü.
enum NlmOutcome {
    Stretched { dropped: usize, tris: usize },
    NoTemplate,
    EmptyTemplate,
    Fitted { ni: usize, pos: Vec<icp::V3>, rep: fit_template::FitReport },
    /// Uyum kabul edilmedi.
    Misfit { ni: usize, rep: fit_template::FitReport },
    /// Elle tohumlanmış kesit yüzeyi (`direct_surface`), şablonsuz.
    Direct { ni: usize, part: Result<ObjPart> },
    DirectStretched { dropped: usize, tris: usize },
}

/// Aynı kasın erkekten uyarlanmış hali (`MALE:<FMA>`): NLM uydurmasının şablonu.
fn nlm_template(nodes: &[hra::HraNode], fma: &str) -> Option<usize> {
    let male_key = format!("MALE:{fma}");
    nodes.iter().position(|n| n.key == male_key)
}

/// Yüzeyin şablona uydurulması. Yalnız okur; kaslar birbirinden bağımsız, paralel çağrılır.
fn nlm_muscle_outcome(
    s: &nlm_muscles::MuscleSurface,
    nodes: &[hra::HraNode],
    dir: &Path,
    map: &nlm::NlmToCt,
    frames: &frames::Frames,
    opts: &fit_template::FitOptions,
) -> NlmOutcome {
    let fma = nlm_muscles::fma_of(&s.key);
    // Kadının kesitinden elle tohumlanmış yüzeyi (tendonuyla) varsa önce o: şablonun tendonu erkeğin, aşağıdaki gerilme
    // elemesi de etiket yüzeyine bakıyor, bu yüzeye değil. Aynı ölçü burada daha sıkı (binde 1); geçmezse erkekten kalır.
    if let Some(ni) = nlm_template(nodes, fma) {
        match direct_surface(dir, fma, map, frames).transpose() {
            Some(Ok(part)) => {
                let (_, dropped) = nlm_muscles::drop_stretched(&part.positions, &part.indices, 0.02);
                let tris = part.indices.len() / 3;
                if dropped * 1000 > tris {
                    return NlmOutcome::DirectStretched { dropped, tris };
                }
                return NlmOutcome::Direct { ni, part: Ok(part) };
            }
            Some(e) => return NlmOutcome::Direct { ni, part: e },
            None => {}
        }
    }
    // Hedef: gerilmemiş üçgenlerin köşeleri (frames'in katlandığı yerler dışarıda).
    let (kept, dropped) = nlm_muscles::drop_stretched(&s.positions, &s.indices, 0.02);
    let tris = s.indices.len() / 3;
    if dropped * 100 > tris {
        return NlmOutcome::Stretched { dropped, tris };
    }
    let Some(ni) = nlm_template(nodes, fma) else {
        return NlmOutcome::NoTemplate;
    };
    let Some(tpl) = nodes[ni].part.as_ref() else {
        return NlmOutcome::EmptyTemplate;
    };
    let mut used = vec![false; s.positions.len()];
    for i in &kept {
        used[*i as usize] = true;
    }
    let tn = simplify::normals(&s.positions, &kept);
    let (target, target_n): (Vec<icp::V3>, Vec<icp::V3>) = s
        .positions
        .iter()
        .zip(&tn)
        .zip(&used)
        .filter(|(_, u)| **u)
        .map(|((p, n), _)| (p.map(f64::from), n.map(f64::from)))
        .unzip();
    let mut pos: Vec<icp::V3> = tpl.positions.iter().map(|p| p.map(f64::from)).collect();
    let rep = fit_template::fit(&mut pos, &tpl.indices, &target, &target_n, opts);
    // Kabul: şablon hedefe yakın, hedef şablonca kapsanmış, hacim makul.
    if rep.fwd_after_mm > 2.5
        || rep.back_after_mm > 5.0
        || !(0.5..=2.0).contains(&rep.volume_ratio)
    {
        return NlmOutcome::Misfit { ni, rep };
    }
    NlmOutcome::Fitted { ni, pos, rep }
}

/// Kol kemiklerinin ağları (humerus, ulna, radius; `frames::Frames::set_bone_meshes`).
pub(crate) fn arm_bone_meshes(nodes: &[hra::HraNode]) -> Vec<(String, Vec<[f32; 3]>, Vec<u32>)> {
    nodes
        .iter()
        .filter(|n| {
            ["HUMERUS", "ULNA", "RADIUS"]
                .iter()
                .any(|b| ["LEFT", "RIGHT"].iter().any(|s| n.key == format!("BH:{b}_{s}")))
        })
        .filter_map(|n| Some((n.key.clone(), n.part.as_ref()?.positions.clone(), n.part.as_ref()?.indices.clone())))
        .collect()
}

fn add_nlm_muscles(
    dir: &Path,
    frames: &frames::Frames,
    nodes: &mut Vec<hra::HraNode>,
    systems: &mut BTreeMap<String, System>,
    only: Option<&BTreeSet<String>>,
) -> Result<BTreeSet<String>> {
    let (lp, fp) = (dir.join("labels.bin"), dir.join("nlm-ince.json"));
    if !lp.exists() || !fp.exists() {
        eprintln!(
            "uyarı: {} ya da {} yok, NLM kasları atlandı (kaslar erkekten uyarlanır)",
            lp.display(),
            fp.display()
        );
        return Ok(BTreeSet::new());
    }
    let start = std::time::Instant::now();
    frames.set_bone_meshes(arm_bone_meshes(nodes));
    let map = nlm::NlmToCt::read(&fp)?;
    let mut labels = nlm_muscles::Labels::read(&lp)?;
    let filled = labels.fill_empty_slices();
    if !filled.is_empty() {
        println!("NLM etiket: boş kesitler komşudan dolduruldu: {filled:?}");
    }
    let group = "NLM:muscles".to_owned();
    let mut fmas = BTreeSet::new();
    let (mut report, mut rejected) = (Vec::new(), Vec::new());
    let mut direct: Vec<String> = Vec::new();
    let opts = fit_template::FitOptions::default();
    // Kabul edilenlerin şablonları (binme ölçüsünde "önce" hali).
    let mut templates: Vec<(String, Vec<[f32; 3]>, Vec<u32>)> = Vec::new();
    let surfaces = nlm_muscles::surfaces(&labels, &map, frames, only);
    // Ağır hesap kas başına paralel; düğümlere uygulama aşağıda tek iş parçacığında, yüzeylerin sırasıyla.
    let outcomes = {
        let nodes: &[hra::HraNode] = nodes;
        par::map(
            &surfaces,
            |s| s.positions.len(),
            |s| nlm_muscle_outcome(s, nodes, dir, &map, frames, &opts),
        )
    };
    for (s, outcome) in surfaces.iter().zip(outcomes) {
        let fma = nlm_muscles::fma_of(&s.key).to_owned();
        // Aynı kasın önceki yüzeyi şablonu aldıysa bu yüzeyin hesabı geçersiz: güncel düğümlerle yeniden.
        let outcome = match outcome {
            NlmOutcome::Fitted { ni, .. } | NlmOutcome::Misfit { ni, .. } | NlmOutcome::Direct { ni, .. }
                if nlm_template(nodes, &fma) != Some(ni) =>
            {
                nlm_muscle_outcome(s, nodes, dir, &map, frames, &opts)
            }
            o => o,
        };
        let (ni, pos, rep) = match outcome {
            NlmOutcome::Stretched { dropped, tris } => {
                rejected.push(format!("{fma} gerilmiş {dropped}/{tris}"));
                continue;
            }
            NlmOutcome::NoTemplate => {
                rejected.push(format!("{fma} şablon yok"));
                continue;
            }
            NlmOutcome::EmptyTemplate => continue,
            NlmOutcome::DirectStretched { dropped, tris } => {
                rejected.push(format!("{fma} kesit yüzeyi gerilmiş {dropped}/{tris}"));
                continue;
            }
            NlmOutcome::Direct { ni, part } => {
                let part = part?;
                direct.push(fma.clone());
                let key = format!("NLM:{fma}");
                let node = &mut nodes[ni];
                systems.remove(&node.key);
                systems.insert(key.clone(), System::Muscular);
                node.key = key;
                node.parent = Some(group.clone());
                node.part = Some(part);
                fmas.insert(fma);
                continue;
            }
            NlmOutcome::Misfit { rep, .. } => {
                rejected.push(format!(
                    "{fma} uyum {:.1}/{:.1} mm hacim {:.2}",
                    rep.fwd_after_mm, rep.back_after_mm, rep.volume_ratio
                ));
                continue;
            }
            NlmOutcome::Fitted { ni, pos, rep } => (ni, pos, rep),
        };
        let key = format!("NLM:{fma}");
        let node = &mut nodes[ni];
        let mut part = node.part.take().unwrap();
        templates.push((fma.clone(), part.positions.clone(), part.indices.clone()));
        part.positions = pos.iter().map(|p| p.map(|x| x as f32)).collect();
        part.normals.clear();
        part.file_id = fma.clone();
        part.concept = Some(key.clone());
        systems.remove(&node.key);
        systems.insert(key.clone(), System::Muscular);
        node.key = key;
        node.parent = Some(group.clone());
        node.part = Some(part);
        report.push(format!(
            "{fma} {:.1}->{:.1} mm (geri {:.1}, hacim {:.2}, hedef {:.1} cm³, adacık {}, ters {:.1}%, keskin {:.1}->{:.1}%)",
            rep.fwd_before_mm,
            rep.fwd_after_mm,
            rep.back_after_mm,
            rep.volume_ratio,
            s.volume_mm3 / 1000.0,
            s.islands_dropped.0,
            rep.flipped_pct,
            rep.sharp_before_pct,
            rep.sharp_after_pct
        ));
        fmas.insert(fma);
    }
    if !fmas.is_empty() {
        nodes.push(hra::HraNode {
            key: group,
            name: "muscles from this woman's color cryosections".into(),
            ontology: None,
            parent: None,
            part: None,
        });
    }
    println!(
        "NLM kasları (şablon uydurma): {} kas ({:.1} sn): {}",
        fmas.len(),
        start.elapsed().as_secs_f32(),
        report.join(", ")
    );
    println!("NLM kasları (doğrudan kesit yüzeyi): {} kas: {}", direct.len(), direct.join(", "));
    nlm_overlap_report(nodes, systems, &templates);
    if !rejected.is_empty() {
        println!(
            "NLM kasları: {} reddedildi (erkekten uyarlanan kalır): {}",
            rejected.len(),
            rejected.join(", ")
        );
    }
    Ok(fmas)
}

/// Erkek kaslarının birbirine binmesi: özgün (BodyParts3D, erkek çerçevesi) ve kadına uyarlanmış hâl (13 Ara 2026).
/// Uyarlanmışta binme özgündekinden çok fazlaysa binmeyi uyarlama yaratıyor demektir.
fn male_overlap_report(originals: &[(String, ObjPart)], adapted: &[hra::HraNode]) {
    let t0 = std::time::Instant::now();
    let orig: Vec<overlap::Mesh> = originals
        .iter()
        .map(|(f, p)| (f.clone(), p.positions.as_slice(), p.indices.as_slice()))
        .collect();
    let by_fma: BTreeMap<&str, &ObjPart> = adapted
        .iter()
        .filter_map(|n| Some((n.ontology.as_deref()?, n.part.as_ref()?)))
        .collect();
    let adap: Vec<overlap::Mesh> = originals
        .iter()
        .filter_map(|(f, _)| {
            let p = by_fma.get(f.as_str())?;
            Some((f.clone(), p.positions.as_slice(), p.indices.as_slice()))
        })
        .collect();
    let (vo, va) = (overlap::voxels_all(&orig, 8), overlap::voxels_all(&adap, 8));
    let (ao, aa): (Vec<&muscle_split::AtlasPart>, Vec<&muscle_split::AtlasPart>) =
        (vo.iter().flatten().collect(), va.iter().flatten().collect());
    let mut rows = Vec::new();
    for a in &aa {
        let Some(o) = ao.iter().find(|o| o.key == a.key) else {
            continue;
        };
        let (po, pa) = (overlap::overlap(o, &ao), overlap::overlap(a, &aa));
        rows.push((a.key.clone(), po.pct(), pa.pct(), pa.top.map(|t| t.0).unwrap_or_default()));
    }
    let stat = |v: Vec<f64>| {
        let mut v = v;
        v.sort_by(f64::total_cmp);
        let n = v.len();
        (
            v.get(n / 2).copied().unwrap_or(0.0),
            v.iter().filter(|x| **x > 20.0).count(),
        )
    };
    let (mo, no) = stat(rows.iter().map(|r| r.1).collect());
    let (ma, na) = stat(rows.iter().map(|r| r.2).collect());
    rows.sort_by(|a, b| (b.2 - b.1).total_cmp(&(a.2 - a.1)));
    println!(
        "erkek kas binmesi ({} kas, özgün {} / uyarlanmış {} vokselli, {:.1} sn): özgün ortanca {mo:.1}% (>20%: {no}), uyarlanmış ortanca {ma:.1}% (>20%: {na}); en çok artan: {}",
        rows.len(),
        ao.len(),
        aa.len(),
        t0.elapsed().as_secs_f32(),
        rows.iter()
            .take(15)
            .map(|r| format!("{} {:.1}->{:.1}% ({})", r.0, r.1, r.2, r.3))
            .collect::<Vec<_>>()
            .join(", ")
    );
    rows.sort_by(|a, b| b.1.total_cmp(&a.1));
    println!(
        "erkek kas binmesi, özgünde en çok binenler: {}",
        rows.iter()
            .take(10)
            .map(|r| format!("{} {:.1}->{:.1}%", r.0, r.1, r.2))
            .collect::<Vec<_>>()
            .join(", ")
    );
}

/// Binme ölçüsü (adım 3c): her `NLM:` kasın öbür kaslarla çakışan hacim oranı, uydurmadan önce (şablon, komşu NLM
/// kasları da şablon hâlinde) ve sonra. Satır: `FMA önce->sonra% (en çok çakışan komşu, oranı)`.
fn nlm_overlap_report(
    nodes: &[hra::HraNode],
    systems: &BTreeMap<String, System>,
    templates: &[(String, Vec<[f32; 3]>, Vec<u32>)],
) {
    if templates.is_empty() {
        return;
    }
    let t0 = std::time::Instant::now();
    let mut meshes: Vec<overlap::Mesh> = nodes
        .iter()
        .filter(|n| systems.get(&n.key) == Some(&System::Muscular))
        .filter_map(|n| {
            let p = n.part.as_ref()?;
            Some((n.key.clone(), p.positions.as_slice(), p.indices.as_slice()))
        })
        .collect();
    let n_after = meshes.len();
    for (fma, pos, idx) in templates {
        meshes.push((format!("NLM:{fma}"), pos.as_slice(), idx.as_slice()));
    }
    let vox = overlap::voxels_all(&meshes, 4);
    let after: Vec<&muscle_split::AtlasPart> = vox[..n_after].iter().flatten().collect();
    let tmpl: BTreeMap<&str, &muscle_split::AtlasPart> = vox[n_after..]
        .iter()
        .flatten()
        .map(|a| (a.key.as_str(), a))
        .collect();
    let before: Vec<&muscle_split::AtlasPart> = after
        .iter()
        .map(|a| tmpl.get(a.key.as_str()).copied().unwrap_or(a))
        .collect();
    let (mut lines, mut pb, mut pa) = (Vec::new(), Vec::new(), Vec::new());
    for (fma, _, _) in templates {
        let key = format!("NLM:{fma}");
        let (Some(a), Some(b)) = (after.iter().find(|x| x.key == key), tmpl.get(key.as_str()))
        else {
            continue;
        };
        let (ob, oa) = (overlap::overlap(b, &before), overlap::overlap(a, &after));
        pb.push(ob.pct());
        pa.push(oa.pct());
        let top = oa.top.as_ref().map_or("-".to_owned(), |(k, c)| {
            format!("{k} {:.1}%", 100.0 * *c as f64 / oa.voxels.max(1) as f64)
        });
        lines.push(format!("{fma} {:.1}->{:.1}% ({top})", ob.pct(), oa.pct()));
    }
    let med = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v.get(v.len() / 2).copied().unwrap_or(0.0)
    };
    println!(
        "NLM binme ({} kas, {} komşu, {:.1} sn): ortanca {:.1}% -> {:.1}%: {}",
        lines.len(),
        n_after,
        t0.elapsed().as_secs_f32(),
        med(&mut pb),
        med(&mut pa),
        lines.join(", ")
    );
}

/// Andreassen'in ayak kemikleri: BoneHub varken onunkiler kullanılır (metatars ve parmaklar ayrı).
const VHF_FOOT_BONES: [&str; 8] = [
    "Calcaneus",
    "Cuboid",
    "IntermediateCuneiform",
    "LateralCuneiform",
    "MedialCuneiform",
    "Navicular",
    "Phalanges",
    "Talus",
];

fn add_vhf_legs(
    zip: &Path,
    nodes: &mut Vec<hra::HraNode>,
    systems: &mut BTreeMap<String, System>,
    without_feet: bool,
) -> Result<()> {
    let start = std::time::Instant::now();
    let parts = vhf::read_zip(zip)?;
    let placed = {
        let by_key: BTreeMap<&str, &ObjPart> = nodes
            .iter()
            .filter_map(|n| n.part.as_ref().map(|p| (n.key.as_str(), p)))
            .collect();
        vhf::place(parts, |k| by_key.get(k).copied())?
    };
    let before = nodes.len();
    nodes.retain(|n| !vhf::REPLACED_HRA.contains(&n.key.as_str()));
    if before - nodes.len() != vhf::REPLACED_HRA.len() {
        bail!("HRA'dan çıkarılacak kemiklerin bazıları yok");
    }
    // Üst yapı grupları: taraf + doku.
    let mut groups = BTreeSet::new();
    for p in placed {
        if without_feet
            && p.tissue == vhf::Tissue::Bone
            && VHF_FOOT_BONES.contains(&p.name.as_str())
        {
            continue;
        }
        let group = format!("VHF:{:?}_{:?}", p.side, p.tissue);
        if groups.insert(group.clone()) {
            let side = if p.side == vhf::Side::Left {
                "left"
            } else {
                "right"
            };
            let what = match p.tissue {
                vhf::Tissue::Bone => "bones",
                vhf::Tissue::Cartilage => "articular cartilages",
                vhf::Tissue::Ligament => "knee ligaments",
                vhf::Tissue::Muscle => "muscles",
            };
            nodes.push(hra::HraNode {
                key: group.clone(),
                name: format!("{what} of {side} lower limb"),
                ontology: None,
                parent: None,
                part: None,
            });
        }
        let key = vhf::key(p.side, p.tissue, &p.name);
        let mut part = p.part;
        part.file_id = key.trim_start_matches("VHF:").to_owned();
        part.concept = Some(key.clone());
        systems.insert(
            key.clone(),
            if p.tissue == vhf::Tissue::Muscle {
                System::Muscular
            } else {
                System::Skeletal
            },
        );
        nodes.push(hra::HraNode {
            key,
            name: vhf::display_name(p.side, p.tissue, &p.name),
            ontology: None,
            parent: Some(group),
            part: Some(part),
        });
    }
    println!("vhf: bitti ({:.1} sn)", start.elapsed().as_secs_f32());
    Ok(())
}

/// Kadın setinin tüm dosyalarını okur. Aynı düğüm birden çok dosyada olabilir (böbrek pelvisi hem
/// renal-pelvis hem ureter dosyasında, birebir aynı mesh): ilki tutulur; mesh'ler farklıysa durur.
/// Dönen: düğümler ve düğüm anahtarı -> sistem (dosyanın sistemi).
fn read_hra_female(dir: &Path) -> Result<(Vec<hra::HraNode>, BTreeMap<String, System>)> {
    let on_disk: BTreeSet<String> = fs::read_dir(dir)?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|f| f.ends_with(".glb"))
        .collect();
    let listed: BTreeSet<String> = HRA_FEMALE.iter().map(|(f, _)| (*f).to_owned()).collect();
    if on_disk != listed {
        bail!(
            "{}: HRA_FEMALE listesiyle uyuşmuyor: listede yok {:?}, diskte yok {:?}",
            dir.display(),
            on_disk.difference(&listed).collect::<Vec<_>>(),
            listed.difference(&on_disk).collect::<Vec<_>>()
        );
    }
    let mut nodes: Vec<hra::HraNode> = Vec::new();
    let mut index: BTreeMap<String, usize> = BTreeMap::new();
    let mut systems: BTreeMap<String, System> = BTreeMap::new();
    let mut dup_meshes = 0;
    for (file, sys) in HRA_FEMALE {
        for n in hra::read(&dir.join(file))? {
            match index.get(&n.key) {
                None => {
                    index.insert(n.key.clone(), nodes.len());
                    systems.insert(n.key.clone(), sys);
                    nodes.push(n);
                }
                Some(&i) => match (&nodes[i].part, &n.part) {
                    (Some(a), Some(b)) => {
                        if a.positions != b.positions || a.indices != b.indices {
                            bail!("{}: {file} içinde farklı bir mesh'le yineleniyor", n.key);
                        }
                        dup_meshes += 1;
                    }
                    (None, None) => {}
                    _ => bail!("{}: {file} içinde hem grup hem mesh olarak geçiyor", n.key),
                },
            }
        }
    }
    println!(
        "kadın: {} dosya, {} düğüm ({} mesh), aynı mesh iki dosyada: {dup_meshes}",
        HRA_FEMALE.len(),
        nodes.len(),
        nodes.iter().filter(|n| n.part.is_some()).count()
    );
    Ok((nodes, systems))
}

/// Zip'teki `FJ<n>[M].obj` dosyalarını okur; başka bir dosya görürse durur.
fn read_zip(path: &Path) -> Result<Vec<ObjPart>> {
    let file = fs::File::open(path).with_context(|| format!("açılamadı: {}", path.display()))?;
    let mut zip = zip::ZipArchive::new(std::io::BufReader::new(file))?;
    let mut parts = Vec::with_capacity(zip.len());
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name()?.into_owned();
        let stem = name.rsplit('/').next().unwrap_or(&name);
        let Some(id) = stem.strip_suffix(".obj").filter(|id| is_file_id(id)) else {
            bail!("beklenmeyen dosya zip içinde: {name}");
        };
        let id = id.to_owned();
        let mut text = String::new();
        entry
            .read_to_string(&mut text)
            .with_context(|| format!("okunamadı: {name}"))?;
        parts.push(obj::parse(&id, &text)?);
    }
    Ok(parts)
}

/// `FJ1423` ya da `FJ1423M`.
fn is_file_id(s: &str) -> bool {
    let digits = s
        .strip_prefix("FJ")
        .map(|r| r.strip_suffix('M').unwrap_or(r));
    digits.is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
}

/// Sistem başına ton sayısı: komşu parçalar ayrışsın, materyal sayısı az kalsın.
const SHADES: usize = 5;
/// Tonların parlaklık çarpanları (ortadaki = sistem rengi).
const SHADE_FACTORS: [f32; SHADES] = [0.86, 0.93, 1.0, 1.06, 1.12];

const BP3D_COPYRIGHT: &str =
    "BodyParts3D, (c) The Database Center for Life Science, CC BY 4.0. Modified.";
const HRA_COPYRIGHT: &str =
    "Human Reference Atlas (HuBMAP), 3D Reference Organs, female, CC BY 4.0. Modified.";

/// data/raw/hra-female altındaki dosyalar (scripts/fetch-data.sh ile aynı liste) ve sistemleri.
/// Bir dosyanın tüm düğümleri aynı sisteme gider. Lenfoid organlar (dalak, timus, lenf düğümü,
/// bademcik) BodyParts3D'deki gibi: timus endokrin, ötekiler "diğer". Dişler ağız dosyasında,
/// ayrılmadıkları için sindirimde (BodyParts3D'de iskelet).
const HRA_FEMALE: [(&str, System); 44] = [
    ("3d-vh-f-pelvis.glb", System::Skeletal),
    ("3d-vh-f-sternum.glb", System::Skeletal),
    ("3d-vh-f-manubrium.glb", System::Skeletal),
    ("3d-vh-f-intervertebral-disk.glb", System::Skeletal),
    ("3d-vh-f-knee-l.glb", System::Skeletal),
    ("3d-vh-f-knee-r.glb", System::Skeletal),
    ("3d-allen-f-brain.glb", System::Nervous),
    ("3d-vh-f-spinal-cord.glb", System::Nervous),
    ("3d-vh-f-heart.glb", System::Cardiovascular),
    ("3d-vh-f-blood-vasculature.glb", System::Cardiovascular),
    ("3d-vh-f-lung.glb", System::Respiratory),
    ("3d-vh-f-main-bronchus.glb", System::Respiratory),
    ("3d-vh-f-trachea.glb", System::Respiratory),
    ("3d-vh-f-larynx.glb", System::Respiratory),
    ("3d-vh-f-mouth.glb", System::Digestive),
    ("3d-vh-f-liver.glb", System::Digestive),
    ("3d-vh-f-pancreas.glb", System::Digestive),
    ("3d-vh-f-small-intestine.glb", System::Digestive),
    ("3d-sbu-f-large-intestine.glb", System::Digestive),
    ("3d-vh-f-omentum.glb", System::Digestive),
    (
        "3d-vh-f-epiploic-appendage-of-transverse-colon.glb",
        System::Digestive,
    ),
    ("3d-vh-f-kidney-l.glb", System::Urinary),
    ("3d-vh-f-kidney-r.glb", System::Urinary),
    ("3d-vh-f-renal-pelvis-l.glb", System::Urinary),
    ("3d-vh-f-renal-pelvis-r.glb", System::Urinary),
    ("3d-vh-f-ureter-l.glb", System::Urinary),
    ("3d-vh-f-ureter-r.glb", System::Urinary),
    ("3d-vh-f-urinary-bladder.glb", System::Urinary),
    ("3d-vh-f-uterus.glb", System::Reproductive),
    ("3d-vh-f-ovary-l.glb", System::Reproductive),
    ("3d-vh-f-ovary-r.glb", System::Reproductive),
    ("3d-vh-f-fallopian-tube-l.glb", System::Reproductive),
    ("3d-vh-f-fallopian-tube-r.glb", System::Reproductive),
    ("3d-vh-f-mammary-gland-l.glb", System::Reproductive),
    ("3d-vh-f-mammary-gland-r.glb", System::Reproductive),
    ("3d-vh-f-eye-l.glb", System::Sensory),
    ("3d-vh-f-eye-r.glb", System::Sensory),
    ("3d-vh-f-thymus.glb", System::Endocrine),
    ("3d-vh-f-spleen.glb", System::Other),
    ("3d-nih-f-lymph-node.glb", System::Other),
    ("3d-vh-f-palatine-tonsil-l.glb", System::Other),
    ("3d-vh-f-palatine-tonsil-r.glb", System::Other),
    ("3d-vh-f-skin.glb", System::Integumentary),
    ("3d-vh-f-adipose.glb", System::Integumentary),
];

/// Sistemin `SHADES` tonluk materyal listesi.
fn materials(s: System) -> Vec<glb::MaterialSpec> {
    let c = color(s);
    SHADE_FACTORS
        .iter()
        .map(|k| glb::MaterialSpec {
            // Ton sRGB'de uygulanır (göze eşit adımlar), glTF doğrusal renk ister.
            color: c.map(|x| srgb_to_linear((x * k).min(1.0))),
            roughness: roughness(s),
        })
        .collect()
}

/// Parçanın tonu: anahtarın kararlı karması (FNV-1a), her çalıştırmada aynı sonuç.
fn shade(key: &str) -> usize {
    let h = key.bytes().fold(0x811c_9dc5u32, |h, b| {
        (h ^ b as u32).wrapping_mul(0x0100_0193)
    });
    h as usize % SHADES
}

/// Pürüzlülük: kemik ve deri mat; ıslak dokular (damar, organ) daha parlak.
fn roughness(s: System) -> f32 {
    match s {
        System::Skeletal => 0.85,
        System::Integumentary => 0.75,
        System::Muscular => 0.55,
        System::Nervous | System::Endocrine | System::Other => 0.6,
        System::Cardiovascular | System::Sensory => 0.4,
        System::Respiratory | System::Digestive | System::Urinary | System::Reproductive => 0.5,
    }
}

// sRGB (0..1) -> doğrusal. glTF baseColorFactor doğrusaldır; renkler sRGB düşünülerek seçildi.
fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Sistem renkleri, **sRGB** (ekranda görünen). Yazarken doğrusala çevrilir (`materials`).
fn color(s: System) -> [f32; 3] {
    match s {
        System::Skeletal => [0.94, 0.91, 0.83],
        System::Muscular => [0.70, 0.20, 0.18],
        System::Nervous => [0.95, 0.85, 0.35],
        System::Cardiovascular => [0.75, 0.10, 0.12],
        System::Respiratory => [0.85, 0.55, 0.60],
        System::Digestive => [0.80, 0.55, 0.35],
        System::Urinary => [0.75, 0.65, 0.30],
        System::Reproductive => [0.80, 0.50, 0.65],
        System::Sensory => [0.90, 0.90, 0.95],
        System::Endocrine => [0.55, 0.70, 0.40],
        System::Integumentary => [0.90, 0.72, 0.60],
        System::Other => [0.60, 0.60, 0.60],
    }
}

#[derive(Serialize)]
struct PartJson {
    fma: String,
    /// İngilizce ad (isa, yoksa partof parts list).
    name: Option<String>,
    #[serde(serialize_with = "ser_system")]
    system: System,
    /// Erkekte yazılmaz (dosya küçük kalsın; okuyan taraf varsayılanı erkek alır).
    #[serde(skip_serializing_if = "is_male", serialize_with = "ser_body")]
    body: Body,
    /// partof ağacındaki ebeveyn, yoksa isa'daki.
    parent: Option<String>,
    /// OBJ dosya kimlikleri (= glb'de bu düğümün primitive'leri, aynı sırada).
    files: Vec<String>,
    /// glTF koordinatlarında (metre, Y yukarı).
    min: [f32; 3],
    max: [f32; 3],
    /// Kaynağın ontoloji kimliği (HRA: FMA ya da UBERON); BodyParts3D'te anahtar zaten FMA.
    #[serde(skip_serializing_if = "Option::is_none")]
    ontology: Option<String>,
    /// Erkek modelden (`MALE:`) ya da başka bir kadından (`DONOR:`) uyarlandı (yaklaşık). Yalnız true
    /// iken yazılır.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    approx: bool,
}

fn ser_system<S: serde::Serializer>(s: &System, ser: S) -> Result<S::Ok, S::Error> {
    ser.serialize_str(s.file_stem())
}

fn ser_body<S: serde::Serializer>(b: &Body, ser: S) -> Result<S::Ok, S::Error> {
    ser.serialize_str(b.code())
}

fn is_male(b: &Body) -> bool {
    *b == Body::Male
}

fn parts_json(
    data: &Bp3d,
    groups: &BTreeMap<System, BTreeMap<String, Vec<&ObjPart>>>,
) -> Vec<PartJson> {
    let mut out = Vec::new();
    for (sys, concepts) in groups {
        for (fma, ps) in concepts {
            let points: Vec<[f32; 3]> =
                ps.iter().flat_map(|p| <[_; 2]>::from(p.bounds())).collect();
            let (min, max) = obj::bounds(&points);
            out.push(PartJson {
                fma: fma.clone(),
                name: data
                    .isa
                    .names
                    .get(fma)
                    .or_else(|| data.partof.names.get(fma))
                    .cloned(),
                system: *sys,
                body: Body::Male,
                parent: data
                    .partof
                    .parent
                    .get(fma)
                    .or_else(|| data.isa.parent.get(fma))
                    .cloned(),
                files: ps.iter().map(|p| p.file_id.clone()).collect(),
                min,
                max,
                ontology: None,
                approx: false,
            });
        }
    }
    out
}

#[derive(Serialize, Default)]
struct TermJson {
    name: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    synonyms: Vec<String>,
}

struct Terms {
    /// FMA id -> dil kodu -> terim.
    table: BTreeMap<String, BTreeMap<&'static str, TermJson>>,
    /// Dil -> çevirisi olmayan parça sayısı.
    missing: Vec<(Lang, usize)>,
}

/// İngilizce BodyParts3D'den; ja/tr `data/terms/<dil>.tsv`'den (biçim: data/terms/README.md).
fn terms_json<'a>(
    parts: &'a [PartJson],
    extra: &'a [(String, String)],
    terms_dir: &Path,
    ja: Option<&ja::Lists>,
) -> Result<Terms> {
    let mut table: BTreeMap<String, BTreeMap<&'static str, TermJson>> = BTreeMap::new();
    for (key, name) in extra {
        table.entry(key.clone()).or_default().insert(
            Lang::En.code(),
            TermJson {
                name: name.clone(),
                ..Default::default()
            },
        );
    }
    let ids: BTreeSet<&str> = parts.iter().map(|p| p.fma.as_str()).collect();
    for p in parts {
        if let Some(name) = &p.name {
            table.entry(p.fma.clone()).or_default().insert(
                Lang::En.code(),
                TermJson {
                    name: name.clone(),
                    ..Default::default()
                },
            );
        }
    }

    // Çevrilecekler: her parça anahtarı (İngilizce ad + varsa ontoloji FMA'sı) ve grup düğümleri.
    // HRA ontolojiyi "FMA:54973" diye yazar; TSV ve BodyParts3D anahtarı "FMA54973". Eşleşsin diye iki nokta atılır.
    let onto_fma: Vec<Option<String>> = parts
        .iter()
        .map(|p| {
            p.ontology
                .as_deref()
                .and_then(|o| o.strip_prefix("FMA:"))
                .map(|n| format!("FMA{n}"))
        })
        .collect();
    let mut subjects: BTreeMap<&str, (Option<&str>, Option<&str>)> = BTreeMap::new();
    for (key, name) in extra {
        subjects.insert(key, (Some(name), None));
    }
    for (p, norm) in parts.iter().zip(&onto_fma) {
        let onto = norm.as_deref().or(p.ontology.as_deref());
        subjects.insert(&p.fma, (p.name.as_deref(), onto));
    }
    // Bir anahtarın FMA adayları: kendisi, `MALE:`/`CT:`/`NLM:` önekinin arkasındaki FMA, ontoloji FMA'sı.
    fn fmas_of<'s>(key: &'s str, onto: Option<&'s str>) -> Vec<&'s str> {
        let base = key
            .strip_prefix("MALE:")
            .or_else(|| key.strip_prefix("CT:"))
            .or_else(|| key.strip_prefix("NLM:"));
        [Some(key), base, onto].into_iter().flatten().collect()
    }
    let known: BTreeSet<&str> = subjects
        .iter()
        .flat_map(|(k, (_, o))| fmas_of(k, *o))
        .collect();

    let mut missing = Vec::new();
    for lang in [Lang::Ja, Lang::Tr] {
        // Elle yazılmış terimler (TSV) her kaynağın önünde.
        let path = terms_dir.join(format!("{}.tsv", lang.code()));
        let mut manual: BTreeMap<String, TermJson> = BTreeMap::new();
        for row in read_tsv(&path, &["fma_id", "name", "synonyms", "source"])? {
            let [id, name, syn, source] = &row[..] else {
                unreachable!()
            };
            if manual.contains_key(id) {
                bail!("{}: {id} iki kez geçiyor", path.display());
            }
            if source.trim().is_empty() {
                bail!(
                    "{}: {id} için source boş (lisans takibi için zorunlu)",
                    path.display()
                );
            }
            if !known.contains(id.as_str()) {
                eprintln!("uyarı: {}: {id} hiçbir parçada yok", path.display());
            }
            let synonyms = syn
                .split(';')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect();
            manual.insert(
                id.clone(),
                TermJson {
                    name: name.clone(),
                    synonyms,
                },
            );
        }
        let mut via: BTreeMap<&str, usize> = BTreeMap::new();
        let mut side_examples = Vec::new();
        let mut absent = 0;
        for (key, (en, onto)) in &subjects {
            let fmas = fmas_of(key, *onto);
            let term = if let Some(t) = fmas.iter().find_map(|f| manual.get(*f)) {
                *via.entry("elle (TSV)").or_default() += 1;
                Some(TermJson {
                    name: t.name.clone(),
                    synonyms: t.synonyms.clone(),
                })
            } else if lang == Lang::Ja {
                ja.and_then(|l| l.resolve(&fmas, *en)).map(|(t, v)| {
                    let label = match v {
                        ja::Via::Fma => "BodyParts3D, aynı FMA",
                        ja::Via::English => "BodyParts3D, aynı İngilizce ad",
                        ja::Via::Side => "左/右 + BodyParts3D (türetildi)",
                    };
                    *via.entry(label).or_default() += 1;
                    if v == ja::Via::Side && side_examples.len() < 6 {
                        side_examples.push(format!("{} -> {}", en.unwrap_or(key), t.name));
                    }
                    TermJson {
                        name: t.name,
                        synonyms: t.synonyms,
                    }
                })
            } else {
                None
            };
            match term {
                Some(t) => {
                    table
                        .entry(key.to_string())
                        .or_default()
                        .insert(lang.code(), t);
                }
                None if ids.contains(key) => absent += 1,
                None => {}
            }
        }
        if !via.is_empty() {
            let parts: Vec<String> = via.iter().map(|(k, n)| format!("{k} {n}")).collect();
            println!("terimler ({}): {}", lang.code(), parts.join(", "));
        }
        if !side_examples.is_empty() {
            println!("  türetilen örnekler: {}", side_examples.join("; "));
        }
        missing.push((lang, absent));
    }
    Ok(Terms { table, missing })
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let text = serde_json::to_string(value)?;
    fs::write(path, text).with_context(|| format!("yazılamadı: {}", path.display()))
}

fn report(
    table: &[(String, usize, glb::Stats)],
    fallback: &[String],
    split: &[&str],
    missing: &[(Lang, usize)],
) {
    const LIMIT: usize = 25 * 1024 * 1024; // Cloudflare Pages dosya sınırı (docs/mimari.md)
    let mb = |b: usize| b as f64 / (1024.0 * 1024.0);
    println!(
        "{:<22} {:>6} {:>10} {:>10} {:>10} {:>9}",
        "sistem", "düğüm", "üçgen önce", "üçgen", "köşe", "MB"
    );
    let (mut t0, mut t, mut v, mut b) = (0, 0, 0, 0);
    for (name, t_before, s) in table {
        let t_before = *t_before;
        let flag = if s.bytes > LIMIT { "  > 25 MB!" } else { "" };
        println!(
            "{:<22} {:>6} {:>10} {:>10} {:>10} {:>9.1}{flag}",
            name,
            s.nodes,
            t_before,
            s.triangles,
            s.vertices,
            mb(s.bytes)
        );
        (t0, t, v, b) = (t0 + t_before, t + s.triangles, v + s.vertices, b + s.bytes);
    }
    println!(
        "{:<22} {:>6} {:>10} {:>10} {:>10} {:>9.1}",
        "toplam",
        "",
        t0,
        t,
        v,
        mb(b)
    );
    println!(
        "\nbaşlığı boş OBJ ({}), en dar kavram kullanıldı: {}",
        fallback.len(),
        fallback.join(", ")
    );
    println!(
        "birden çok sisteme bölünen kavram: {} {:?}",
        split.len(),
        split
    );
    for (lang, n) in missing {
        println!("çevirisi eksik ({}): {n}", lang.code());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// tr.tsv: HRA'nın "FMA:<n>" ontolojisi ve `NLM:`/`MALE:` önekli anahtarlar çıplak FMA satırıyla eşleşir.
    #[test]
    fn manual_terms_match_prefixed_and_hra_keys() {
        let dir = std::env::temp_dir().join(format!("rustanatomy-terim-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let head = "fma_id\tname\tsynonyms\tsource\n";
        fs::write(dir.join("ja.tsv"), head).unwrap();
        fs::write(
            dir.join("tr.tsv"),
            format!("{head}FMA1\tad-bir\tes; es2\tdeneme\nFMA2\tad-iki\t\tdeneme\nBH:X\tad-uc\t\tdeneme\n"),
        )
        .unwrap();
        let part = |fma: &str, onto: Option<&str>| PartJson {
            fma: fma.into(),
            name: Some(fma.into()),
            system: System::Muscular,
            body: Body::Female,
            parent: None,
            files: vec![],
            min: [0.0; 3],
            max: [0.0; 3],
            ontology: onto.map(str::to_owned),
            approx: false,
        };
        let parts = [
            part("HRA:VH_F_x", Some("FMA:1")),
            part("NLM:FMA2", Some("FMA2")),
            part("MALE:FMA2", None),
            part("BH:X", None),
            part("HRA:VH_F_y", Some("UBERON:1")),
        ];
        let terms = terms_json(&parts, &[], &dir, None).unwrap();
        fs::remove_dir_all(&dir).ok();
        let tr = |k: &str| terms.table.get(k).and_then(|m| m.get("tr")).map(|t| t.name.as_str());
        assert_eq!(tr("HRA:VH_F_x"), Some("ad-bir"));
        assert_eq!(terms.table["HRA:VH_F_x"]["tr"].synonyms, ["es", "es2"]);
        assert_eq!(tr("NLM:FMA2"), Some("ad-iki"));
        assert_eq!(tr("MALE:FMA2"), Some("ad-iki"));
        assert_eq!(tr("BH:X"), Some("ad-uc"));
        assert_eq!(tr("HRA:VH_F_y"), None);
        assert_eq!(terms.missing.iter().find(|(l, _)| *l == Lang::Tr).map(|m| m.1), Some(1));
    }

    /// Şablon uydurma, gerçek veriyle (hat çalışmış olmalı: `assets/debug`, `data/raw/nlm-vhf/derived`):
    /// `cargo test --release -p anatomy-prep -- --ignored nlm_fit_real --nocapture`. Erkek şablonları önbellekten.
    #[test]
    #[ignore]
    fn nlm_fit_real() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dbg = root.join("assets/debug");
        let frames = frames::Frames::read(&dbg.join(cache::FRAMES)).unwrap();
        let parts = cache::read_parts(&dbg.join(cache::PARTS)).unwrap();
        let mut nodes: Vec<hra::HraNode> = parts
            .into_iter()
            .filter(|p| p.key.starts_with("MALE:") && p.system == "muscular")
            .map(|p| hra::HraNode {
                key: p.key.clone(),
                name: p.key.clone(),
                ontology: None,
                parent: None,
                part: Some(ObjPart {
                    file_id: p.key,
                    positions: p.positions,
                    indices: p.indices,
                    ..Default::default()
                }),
            })
            .collect();
        let mut systems: BTreeMap<String, System> = nodes
            .iter()
            .map(|n| (n.key.clone(), System::Muscular))
            .collect();
        let got = add_nlm_muscles(
            &root.join("data/raw/nlm-vhf/derived"),
            &frames,
            &mut nodes,
            &mut systems,
            None,
        )
        .unwrap();
        println!("uydurulan: {}", got.len());
    }

    /// Kemiklerin deri dışı oranı (14 Ara 2026): önbellekteki iskelet parçalarının köşelerinden kadın derisinin
    /// (`HRA:VH_F_skin`) 2 mm'den fazla dışında kalan payı ve en derin taşma; kaynak öneki başına özet.
    /// `cargo test --release -p anatomy-prep -- --ignored bone_skin_audit --nocapture`;
    /// çıktı `data/raw/nlm-vhf/derived/muscle-split-work/kemik-deri.tsv`.
    #[test]
    #[ignore]
    fn bone_skin_audit() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let parts = cache::read_parts(&root.join("assets/debug").join(cache::PARTS)).unwrap();
        let skin = parts.iter().find(|p| p.key == "HRA:VH_F_skin").expect("deri yok");
        let field = arm::SkinField::new(&ObjPart {
            positions: skin.positions.clone(),
            indices: skin.indices.clone(),
            ..Default::default()
        });
        let mut rows = Vec::new();
        for p in parts.iter().filter(|p| p.system == "skeletal") {
            let d: Vec<f64> = p.positions.iter().map(|q| field.depth(q.map(f64::from))).collect();
            let out = d.iter().filter(|&&x| x < -0.002).count() as f64 / d.len().max(1) as f64;
            let deepest = -d.iter().copied().fold(f64::INFINITY, f64::min);
            rows.push((out, deepest.max(0.0), p.key.clone()));
        }
        rows.sort_by(|a, b| b.0.total_cmp(&a.0));
        let prefix = |k: &str| k.split(':').next().unwrap_or("").to_owned();
        let mut by: BTreeMap<String, Vec<f64>> = BTreeMap::new();
        for r in &rows {
            by.entry(prefix(&r.2)).or_default().push(r.0);
        }
        for (src, mut v) in by {
            v.sort_by(f64::total_cmp);
            println!(
                "{src}: {} kemik, ortanca {:.1}%, %10'u aşan {}, %1'i aşan {}",
                v.len(),
                v[v.len() / 2] * 100.0,
                v.iter().filter(|&&x| x > 0.1).count(),
                v.iter().filter(|&&x| x > 0.01).count()
            );
        }
        for r in rows.iter().take(30) {
            println!("{:5.1}%  en derin {:5.1} mm  {}", r.0 * 100.0, r.1 * 1000.0, r.2);
        }
        let tsv: String = rows
            .iter()
            .map(|r| format!("{}\t{:.4}\t{:.1}\n", r.2, r.0, r.1 * 1000.0))
            .collect();
        fs::write(
            root.join("data/raw/nlm-vhf/derived/muscle-split-work/kemik-deri.tsv"),
            format!("key\tdisari_oran\ten_derin_mm\n{tsv}"),
        )
        .unwrap();
    }

    /// Omuz kuşağının deriden taşma yönü (15 Ara 2026). Eksenler: +x kişinin solu, +y yukarı, +z ön.
    /// Kemik başına: dışarıdaki köşeleri deriye 2 mm içeri sokan düzeltmenin ortalaması (yana / yukarı / öne,
    /// mm), taşan bölgenin kemik boyunca yeri (0 = iç uç, 1 = dış uç). Sonra taraf başına kuşak (clavicula +
    /// scapula + humerus) için en iyi katı öteleme ve sternoklavikular eklem etrafında en iyi dönme.
    /// `cargo test --release -p anatomy-prep -- --ignored shoulder_skin_dir --nocapture`.
    #[test]
    #[ignore]
    fn shoulder_skin_dir() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let parts = cache::read_parts(&root.join("assets/debug").join(cache::PARTS)).unwrap();
        let skin = parts.iter().find(|p| p.key == "HRA:VH_F_skin").expect("deri yok");
        let field = arm::SkinField::new(&ObjPart {
            positions: skin.positions.clone(),
            indices: skin.indices.clone(),
            ..Default::default()
        });
        let pts_of = |k: &str| -> Vec<[f64; 3]> {
            let p = parts.iter().find(|p| p.key == k).unwrap_or_else(|| panic!("yok: {k}"));
            let step = (p.positions.len() / 4000).max(1);
            p.positions.iter().step_by(step).map(|q| q.map(f64::from)).collect()
        };
        let outside = |pts: &[[f64; 3]]| {
            pts.iter().filter(|q| field.depth(**q) < -0.002).count() as f64 / pts.len().max(1) as f64
        };
        for side in ["LEFT", "RIGHT"] {
            let lat = if side == "LEFT" { 1.0 } else { -1.0 };
            let fmt = |v: [f64; 3]| {
                format!(
                    "yana {:+.1}, yukarı {:+.1}, öne {:+.1} mm",
                    v[0] * lat * 1000.0,
                    v[1] * 1000.0,
                    v[2] * 1000.0
                )
            };
            let mut girdle = Vec::new();
            let mut sc_joint = [0.0; 3];
            for b in ["CLAVICLE", "SCAPULA", "HUMERUS"] {
                let pts = pts_of(&format!("BH:{b}_{side}"));
                let (c, ax) = arm::pca(&pts);
                // Ana eksen içten dışa (orta hattan uzağa) baksın.
                let mut a = ax[0];
                if a[0] * lat < 0.0 {
                    a = a.map(|x| -x);
                }
                let proj: Vec<f64> = pts
                    .iter()
                    .map(|q| (0..3).map(|i| (q[i] - c[i]) * a[i]).sum::<f64>())
                    .collect();
                let (lo, hi) = proj.iter().fold((f64::MAX, f64::MIN), |m, &x| (m.0.min(x), m.1.max(x)));
                if b == "CLAVICLE" {
                    // İç uç: projeksiyonu en küçük %5 köşenin ortası.
                    let mut idx: Vec<usize> = (0..pts.len()).collect();
                    idx.sort_by(|&i, &j| proj[i].total_cmp(&proj[j]));
                    let k = (pts.len() / 20).max(1);
                    for &i in &idx[..k] {
                        for d in 0..3 {
                            sc_joint[d] += pts[i][d] / k as f64;
                        }
                    }
                }
                let mut corr = [0.0; 3];
                let mut pos = Vec::new();
                for (q, t) in pts.iter().zip(&proj) {
                    let (d, inward) = field.depth_inward(*q);
                    if d < -0.002 {
                        for i in 0..3 {
                            corr[i] += inward[i] * (0.002 - d);
                        }
                        pos.push((t - lo) / (hi - lo));
                    }
                }
                let n = pos.len().max(1) as f64;
                pos.sort_by(f64::total_cmp);
                println!(
                    "{b}_{side}: dışarıda {:.1}%; ortalama düzeltme {}; taşan yer kemik boyunca {:.2}..{:.2} (ortanca {:.2})",
                    outside(&pts) * 100.0,
                    fmt(corr.map(|x| x / n)),
                    pos.first().unwrap_or(&0.0),
                    pos.last().unwrap_or(&0.0),
                    pos.get(pos.len() / 2).unwrap_or(&0.0)
                );
                girdle.extend(pts);
            }
            // Katı öteleme: dışarıdakilerin düzeltmesinin ortalaması, 40 tur.
            let mut t = [0.0; 3];
            for _ in 0..40 {
                let (mut s, mut n) = ([0.0; 3], 0.0);
                for q in &girdle {
                    let m = [q[0] + t[0], q[1] + t[1], q[2] + t[2]];
                    let (d, inward) = field.depth_inward(m);
                    if d < 0.002 {
                        for i in 0..3 {
                            s[i] += inward[i] * (0.002 - d);
                        }
                        n += 1.0;
                    }
                }
                if n == 0.0 {
                    break;
                }
                for i in 0..3 {
                    t[i] += 0.5 * s[i] / n;
                }
            }
            let moved: Vec<[f64; 3]> =
                girdle.iter().map(|q| [q[0] + t[0], q[1] + t[1], q[2] + t[2]]).collect();
            println!(
                "kuşak {side}: önce {:.1}% dışarıda; katı öteleme {} -> {:.1}%",
                outside(&girdle) * 100.0,
                fmt(t),
                outside(&moved) * 100.0
            );
            // Sternoklavikular eklem etrafında: x (öne-arkaya eğilme), y (protraksiyon/retraksiyon), z (yükselme).
            let axes = [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]];
            let (r, c0, c1, ang) = arm::optimize_rotation(&field, &girdle, sc_joint, &axes, 30.0, 0.004);
            let rot: Vec<[f64; 3]> = girdle
                .iter()
                .map(|q| {
                    let v = [q[0] - sc_joint[0], q[1] - sc_joint[1], q[2] - sc_joint[2]];
                    let w: Vec<f64> = (0..3).map(|i| (0..3).map(|j| r[i][j] * v[j]).sum::<f64>()).collect();
                    [w[0] + sc_joint[0], w[1] + sc_joint[1], w[2] + sc_joint[2]]
                })
                .collect();
            // Açıların anatomik anlamı: y ekseni = dikey; z = ön-arka. İşaret taraf için düzeltilir.
            println!(
                "kuşak {side}: SK eklemi etrafında dikey eksen {:+.1}° (+ = {}), ön-arka eksen {:+.1}° (+ = {}), \
                 yan eksen {:+.1}°; ceza {:.2e} -> {:.2e}; dışarıda {:.1}%",
                ang[0],
                if side == "LEFT" { "dış uç arkaya" } else { "dış uç öne" },
                ang[1],
                if side == "LEFT" { "dış uç yukarı" } else { "dış uç aşağı" },
                ang[2],
                c0,
                c1,
                outside(&rot) * 100.0
            );
        }
    }

    /// Kuşak dönmesinden sonra kolun neden bozulduğu (15 Ara 2026). Önceki önbellek (`female-parts-oncesi.bin`) ile
    /// yenisi arasında aynı kemiğin köşeleri birebir eşleşir: kemik başına değişim (Horn) ve eklemdeki göreli değişim
    /// (kuşak->humerus, humerus->ulna, ulna->el). Segment başına deri dışı oranı önce/sonra (dolgular ayrı). Dolgunun
    /// taştığı yön. Yeni yerleşimde kol (humerus, ön kol, dolgular, el) humerus ekseni etrafında taranır: dolgular
    /// görülse hangi açı seçilirdi? `cargo test --release -p anatomy-prep -- --ignored arm_change_diag --nocapture`.
    #[test]
    #[ignore]
    fn arm_change_diag() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let w = root.join("data/raw/nlm-vhf/derived/muscle-split-work");
        let new = cache::read_parts(&root.join("assets/debug").join(cache::PARTS)).unwrap();
        let old = cache::read_parts(&w.join("female-parts-oncesi.bin")).unwrap();
        let skin = new.iter().find(|p| p.key == "HRA:VH_F_skin").unwrap();
        let field = arm::SkinField::new(&ObjPart {
            positions: skin.positions.clone(),
            indices: skin.indices.clone(),
            ..Default::default()
        });
        let get = |ps: &[cache::CachedPart], k: &str| -> Vec<[f64; 3]> {
            ps.iter()
                .find(|p| p.key == k)
                .map(|p| p.positions.iter().map(|q| q.map(f64::from)).collect())
                .unwrap_or_default()
        };
        let sub = |ps: Vec<[f64; 3]>| -> Vec<[f64; 3]> {
            let s = (ps.len() / 3000).max(1);
            ps.into_iter().step_by(s).collect()
        };
        let out = |pts: &[[f64; 3]]| {
            pts.iter().filter(|q| field.depth(**q) < -0.002).count() as f64 / pts.len().max(1) as f64 * 100.0
        };
        const HAND: [&str; 10] = [
            "METACARPAL", "PHALANGE_HAND", "CAPITATE", "LUNATE", "SCAPHOID", "TRAPEZIUM", "TRAPEZOID", "HAMATE",
            "PISIFORM", "TRIQUETRUM",
        ];
        for side in ["LEFT", "RIGHT"] {
            let lat = if side == "LEFT" { 1.0 } else { -1.0 };
            let delta = |b: &str| {
                let k = format!("BH:{b}_{side}");
                icp::horn(&get(&old, &k), &get(&new, &k), false)
            };
            let (dc, dh, du, dm) = (delta("CLAVICLE"), delta("HUMERUS"), delta("ULNA"), delta("METACARPAL_3"));
            println!(
                "{side}: kemik değişimi kuşak {:.1}°, humerus {:.1}°, ulna {:.1}°, 3. metakarp {:.1}°; eklemde göreli: \
                 kuşak->humerus {:.1}°, humerus->ulna {:.1}°, ulna->el {:.1}°",
                dc.angle_deg(),
                dh.angle_deg(),
                du.angle_deg(),
                dm.angle_deg(),
                dc.inverse().compose(&dh).angle_deg(),
                dh.inverse().compose(&du).angle_deg(),
                du.inverse().compose(&dm).angle_deg()
            );
            let seg = |ps: &[cache::CachedPart], keys: &[String]| -> Vec<[f64; 3]> {
                sub(keys.iter().flat_map(|k| get(ps, k)).collect())
            };
            let hand_keys: Vec<String> = new
                .iter()
                .filter(|p| {
                    p.key.ends_with(&format!("_{side}"))
                        && HAND.iter().any(|h| p.key.starts_with(&format!("BH:{h}")))
                })
                .map(|p| p.key.clone())
                .collect();
            let groups: Vec<(&str, Vec<String>)> = vec![
                ("humerus", vec![format!("BH:HUMERUS_{side}")]),
                ("humerus dolgusu", vec![format!("DONOR:humerus_outside_ct_{side}")]),
                ("ön kol (BT)", vec![format!("BH:RADIUS_{side}"), format!("BH:ULNA_{side}")]),
                (
                    "ön kol dolguları",
                    vec![format!("MALE:radius_outside_ct_{side}"), format!("MALE:ulna_outside_ct_{side}")],
                ),
                ("el", hand_keys.clone()),
            ];
            for (name, keys) in &groups {
                println!(
                    "  {name}: deri dışı %{:.1} -> %{:.1}",
                    out(&seg(&old, keys)),
                    out(&seg(&new, keys))
                );
            }
            // Ulna dolgusunun taştığı yön: humerus eksenine ve menteşeye göre.
            let fill = sub(get(&new, &format!("MALE:ulna_outside_ct_{side}")));
            let (mut corr, mut n) = ([0.0f64; 3], 0.0f64);
            for q in &fill {
                let (d, inward) = field.depth_inward(*q);
                if d < -0.002 {
                    for i in 0..3 {
                        corr[i] -= inward[i] * (0.002 - d); // dışa doğru taşma
                    }
                    n += 1.0;
                }
            }
            let corr = corr.map(|x| x / n.max(1.0) * 1000.0);
            println!(
                "  ulna dolgusu dışa taşma ortalaması: yana {:+.1}, yukarı {:+.1}, öne {:+.1} mm",
                corr[0] * lat,
                corr[1],
                corr[2]
            );
            // Humerus ekseni etrafında tarama (yeni yerleşim): eksen humerus PCA'sı, pivot humerus başı.
            let hum = sub([get(&new, &format!("BH:HUMERUS_{side}")), get(&new, &format!("DONOR:humerus_outside_ct_{side}"))].concat());
            let (c, ax) = arm::pca(&hum);
            let fc = arm::pca(&seg(&new, &groups[2].1)).0;
            let mut a = ax[0];
            if (0..3).map(|i| a[i] * (fc[i] - c[i])).sum::<f64>() < 0.0 {
                a = a.map(|x| -x);
            }
            let lo = hum
                .iter()
                .map(|q| (0..3).map(|i| (q[i] - c[i]) * a[i]).sum::<f64>())
                .fold(f64::INFINITY, f64::min);
            let pivot = [0, 1, 2].map(|i| c[i] + a[i] * (lo + 0.022));
            let sets: Vec<Vec<[f64; 3]>> = groups.iter().map(|(_, k)| seg(&new, k)).collect();
            let mut line = String::new();
            for deg in (-180..180).step_by(20) {
                let r = arm::rot_axis(a, (deg as f64).to_radians());
                let rot = |p: &[f64; 3]| {
                    let v = [0, 1, 2].map(|i| p[i] - pivot[i]);
                    [0, 1, 2].map(|i| pivot[i] + (0..3).map(|j| r[i][j] * v[j]).sum::<f64>())
                };
                let o: Vec<f64> = sets.iter().map(|s| out(&s.iter().map(rot).collect::<Vec<_>>())).collect();
                line += &format!(
                    "\n    {deg:+4}°: humerus {:4.1} dolgu {:4.1} | ön kol {:4.1} dolgular {:4.1} | el {:4.1}",
                    o[0], o[1], o[2], o[3], o[4]
                );
            }
            println!("  humerus ekseni etrafında tarama (% deri dışı):{line}");
        }
    }

    /// Binme ölçüsünün denetimi (13 Ara 2026): önbellekteki (`assets/debug`, NLM uydurmasından önceki) bütün kas
    /// ağları için kapalılık (dikişler kaynaklı: sınır ve çoklu kenar sayısı), ağ hacmi ile voksel hacminin oranı
    /// (ışın paritesi açık ağda boşluğu doldurursa oran şişer) ve her kasın öbürleriyle binmesi.
    /// `cargo test --release -p anatomy-prep -- --ignored overlap_audit --nocapture`;
    /// çıktı `data/raw/nlm-vhf/derived/muscle-split-work/binme-denetim.tsv`.
    #[test]
    #[ignore]
    fn overlap_audit() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let parts = cache::read_parts(&root.join("assets/debug").join(cache::PARTS)).unwrap();
        let names: BTreeMap<String, String> = {
            let j: serde_json::Value =
                serde_json::from_slice(&fs::read(root.join("assets/parts.json")).unwrap()).unwrap();
            j.as_array()
                .unwrap()
                .iter()
                .map(|p| {
                    (
                        p["fma"].as_str().unwrap_or("").to_owned(),
                        p["name"].as_str().unwrap_or("").to_owned(),
                    )
                })
                .collect()
        };
        let name = |k: &str| {
            names
                .get(nlm_muscles::fma_of(k))
                .cloned()
                .unwrap_or_else(|| k.to_owned())
        };
        let muscles: Vec<&cache::CachedPart> =
            parts.iter().filter(|p| p.system == "muscular").collect();
        // Kapalılık: aynı konumdaki köşeler tek köşe.
        let topo = |p: &cache::CachedPart| {
            let mut ids: std::collections::HashMap<[u32; 3], u32> = Default::default();
            let canon: Vec<u32> = p
                .positions
                .iter()
                .map(|q| {
                    let n = ids.len() as u32;
                    *ids.entry(q.map(f32::to_bits)).or_insert(n)
                })
                .collect();
            let mut edges: std::collections::HashMap<(u32, u32), u32> = Default::default();
            for t in p.indices.as_chunks::<3>().0 {
                let c = t.map(|i| canon[i as usize]);
                for (a, b) in [(c[0], c[1]), (c[1], c[2]), (c[2], c[0])] {
                    if a != b {
                        *edges.entry((a.min(b), a.max(b))).or_default() += 1;
                    }
                }
            }
            let boundary = edges.values().filter(|n| **n == 1).count();
            let nonmanifold = edges.values().filter(|n| **n > 2).count();
            (boundary, nonmanifold, edges.len())
        };
        let meshes: Vec<overlap::Mesh> = muscles
            .iter()
            .map(|p| (p.key.clone(), p.positions.as_slice(), p.indices.as_slice()))
            .collect();
        let vox = overlap::voxels_all(&meshes, 8);
        let all: Vec<&muscle_split::AtlasPart> = vox.iter().flatten().collect();
        let mut tsv = String::from(
            "anahtar\tad\tsinir_kenar\tcoklu_kenar\tkenar\tkapali\tag_hacim_mm3\tvoksel_mm3\toran\tbinme_yuzde\tkomsu\tkomsu_ad\tkomsu_yuzde\n",
        );
        let (mut open, mut closed) = (Vec::new(), Vec::new());
        for (p, v) in muscles.iter().zip(&vox) {
            let (b, nm, e) = topo(p);
            let is_closed = b == 0 && nm == 0;
            let mv = simplify::volume(&p.positions, &p.indices).abs() * 1e9;
            let (vc, o) = match v {
                Some(v) => (v.count(), Some(overlap::overlap(v, &all))),
                None => (0, None),
            };
            let ratio = vc as f64 / mv.max(1e-9);
            if is_closed { &mut closed } else { &mut open }.push(ratio);
            let (pct, top, top_pct) = match &o {
                Some(o) => {
                    let (k, c) = o.top.clone().unwrap_or_default();
                    (o.pct(), k, 100.0 * c as f64 / o.voxels.max(1) as f64)
                }
                None => (0.0, String::new(), 0.0),
            };
            tsv += &format!(
                "{}\t{}\t{b}\t{nm}\t{e}\t{is_closed}\t{mv:.0}\t{vc}\t{ratio:.2}\t{pct:.1}\t{top}\t{}\t{top_pct:.1}\n",
                p.key,
                name(&p.key),
                if top.is_empty() { String::new() } else { name(&top) }
            );
        }
        let med = |v: &mut Vec<f64>| {
            v.sort_by(f64::total_cmp);
            v.get(v.len() / 2).copied().unwrap_or(0.0)
        };
        println!(
            "kas ağı {}: kapalı {} (voksel/ağ hacim ortanca {:.2}), açık {} (ortanca {:.2})",
            muscles.len(),
            closed.len(),
            med(&mut closed),
            open.len(),
            med(&mut open)
        );
        let out = root.join("data/raw/nlm-vhf/derived/muscle-split-work/binme-denetim.tsv");
        fs::write(&out, tsv).unwrap();
        println!("yazıldı: {}", out.display());
    }

    /// Yazılımsal çizim paneli: ağlar (köşeler metre, üçgenler, renk), görüş tabanı (sağ, yukarı, göze doğru; birim),
    /// merkez ve genişlik (metre). Arka yüzü görünen üçgen renginin mavi tonuyla çizilir (katlanma izi).
    struct Panel<'a> {
        meshes: Vec<(&'a [[f32; 3]], &'a [u32], [f32; 3])>,
        basis: [[f32; 3]; 3],
        center: [f32; 3],
        span: f32,
    }

    fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }

    fn draw_panel(px: &mut [u8], w: usize, ox: usize, oy: usize, cell: usize, p: &Panel) {
        let mut zb = vec![f32::NEG_INFINITY; cell * cell];
        let [r, u, e] = p.basis;
        let to2 = |q: [f32; 3]| {
            let d = [0, 1, 2].map(|i| q[i] - p.center[i]);
            [
                (dot3(d, r) / p.span + 0.5) * cell as f32,
                (0.5 - dot3(d, u) / p.span) * cell as f32,
                dot3(d, e),
            ]
        };
        for (pos, idx, col) in &p.meshes {
            for t in idx.as_chunks::<3>().0 {
                let [a, b, c] = t.map(|i| pos[i as usize]);
                let uu = [0, 1, 2].map(|i| b[i] - a[i]);
                let vv = [0, 1, 2].map(|i| c[i] - a[i]);
                let n = [
                    uu[1] * vv[2] - uu[2] * vv[1],
                    uu[2] * vv[0] - uu[0] * vv[2],
                    uu[0] * vv[1] - uu[1] * vv[0],
                ];
                let l = dot3(n, n).sqrt();
                if l < 1e-20 {
                    continue;
                }
                let facing = dot3(n, e) / l;
                let shade = 0.25 + 0.75 * facing.abs();
                let col = if facing >= 0.0 { *col } else { [90.0, 140.0, 235.0] };
                let [p0, p1, p2] = [a, b, c].map(to2);
                let area = (p1[0] - p0[0]) * (p2[1] - p0[1]) - (p2[0] - p0[0]) * (p1[1] - p0[1]);
                if area.abs() < 1e-9 {
                    continue;
                }
                let lo = |k: usize| p0[k].min(p1[k]).min(p2[k]).floor().max(0.0) as usize;
                let hi = |k: usize| (p0[k].max(p1[k]).max(p2[k]).ceil().max(0.0) as usize).min(cell - 1);
                for y in lo(1)..=hi(1) {
                    for x in lo(0)..=hi(0) {
                        let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                        let w0 = ((p1[0] - fx) * (p2[1] - fy) - (p2[0] - fx) * (p1[1] - fy)) / area;
                        let w1 = ((p2[0] - fx) * (p0[1] - fy) - (p0[0] - fx) * (p2[1] - fy)) / area;
                        let w2 = 1.0 - w0 - w1;
                        if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                            continue;
                        }
                        let z = w0 * p0[2] + w1 * p1[2] + w2 * p2[2];
                        let k = y * cell + x;
                        if z > zb[k] {
                            zb[k] = z;
                            let o = ((oy + y) * w + ox + x) * 3;
                            for i in 0..3 {
                                px[o + i] = (col[i] * shade) as u8;
                            }
                        }
                    }
                }
            }
        }
    }

    fn write_rgb_png(out: &Path, w: usize, h: usize, px: &[u8]) {
        let f = fs::File::create(out).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(f), w as u32, h as u32);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(px).unwrap();
    }

    /// Ön kol teşhisi (13 Ara 2026): sağ ön kol kasları, erkeğin özgün hâli (sol sütun) ve kadına uyarlanmış hâli (sağ
    /// sütun), radius / ulna / humerus ile. Görüş ön kolun kendi tabanında: yukarı = ulna ekseni (dirseğe doğru), sağ =
    /// ulnadan radiusa. Satırlar: önden, arkadan, el ucundan, ön kol ortasından kesit (iki kas üst üste: pembe).
    /// Önce `ADAPT_DUMP=<dosya>` ile hat çalışmış olmalı; `DUMP=<dosya> cargo test --release -p anatomy-prep --
    /// --ignored forearm_view --nocapture`; çıktı `data/raw/nlm-vhf/derived/muscle-split-work/onkol.png`.
    #[test]
    #[ignore]
    fn forearm_view() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dump = cache::read_parts(Path::new(&std::env::var("DUMP").expect("DUMP"))).unwrap();
        let fem = cache::read_parts(&root.join("assets/debug").join(cache::PARTS)).unwrap();
        let names: BTreeMap<String, String> = {
            let j: serde_json::Value =
                serde_json::from_slice(&fs::read(root.join("assets/parts.json")).unwrap()).unwrap();
            j.as_array()
                .unwrap()
                .iter()
                .map(|p| (p["fma"].as_str().unwrap_or("").to_owned(), p["name"].as_str().unwrap_or("").to_owned()))
                .collect()
        };
        const FOREARM: [&str; 12] = [
            "carpi", "digitorum", "pollicis longus", "pollicis brevis", "palmaris longus", "pronator",
            "supinator", "brachioradialis", "anconeus", "indicis", "abductor pollicis longus", "extensor pollicis",
        ];
        let is_forearm = |fma: &str| {
            let n = names.get(fma).map(String::as_str).unwrap_or("");
            n.contains("right") && !n.contains("hand") && FOREARM.iter().any(|w| n.contains(w))
        };
        let fmas: Vec<String> = dump
            .iter()
            .filter_map(|p| p.key.strip_prefix("ORIG:"))
            .filter(|f| is_forearm(f))
            .map(str::to_owned)
            .collect();
        println!("ön kol kasları {}: {:?}", fmas.len(), fmas.iter().map(|f| &names[f]).collect::<Vec<_>>());
        let find = |set: &'_ [cache::CachedPart], key: &str| set.iter().position(|p| p.key == key);
        let male_m: Vec<&cache::CachedPart> = fmas
            .iter()
            .filter_map(|f| find(&dump, &format!("ORIG:{f}")).map(|i| &dump[i]))
            .collect();
        let fem_m: Vec<&cache::CachedPart> = fmas
            .iter()
            .filter_map(|f| find(&fem, &format!("MALE:{f}")).map(|i| &fem[i]))
            .collect();
        let male_b: Vec<&cache::CachedPart> = ["FMA23464", "FMA23467", "FMA23130"]
            .iter()
            .filter_map(|f| find(&dump, &format!("ORIGBONE:{f}")).map(|i| &dump[i]))
            .collect();
        let fem_b: Vec<&cache::CachedPart> = ["BH:RADIUS_RIGHT", "BH:ULNA_RIGHT", "BH:HUMERUS_RIGHT"]
            .iter()
            .filter_map(|k| find(&fem, k).map(|i| &fem[i]))
            .collect();
        assert!(male_b.len() == 3 && fem_b.len() == 3, "kemik eksik");
        // Ön kol tabanı: ulna PCA ekseni (humerusa doğru), radius-ulna yönü, ikisine dik.
        let frame = |b: &[&cache::CachedPart]| {
            let pts = |p: &cache::CachedPart| -> Vec<icp::V3> {
                p.positions.iter().map(|q| q.map(f64::from)).collect()
            };
            let (cu, ax) = arm::pca(&pts(b[1]));
            let (cr, _) = arm::pca(&pts(b[0]));
            let (ch, _) = arm::pca(&pts(b[2]));
            let mut up = ax[0];
            if (0..3).map(|i| up[i] * (ch[i] - cu[i])).sum::<f64>() < 0.0 {
                up = up.map(|x| -x);
            }
            let d = [0, 1, 2].map(|i| cr[i] - cu[i]);
            let k = (0..3).map(|i| d[i] * up[i]).sum::<f64>();
            let mut r = [0, 1, 2].map(|i| d[i] - k * up[i]);
            let l = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt();
            r = r.map(|x| x / l);
            let e = [
                r[1] * up[2] - r[2] * up[1],
                r[2] * up[0] - r[0] * up[2],
                r[0] * up[1] - r[1] * up[0],
            ];
            // Merkez: ulna merkezi; uzunluk: ulna boyu.
            let len = b[1]
                .positions
                .iter()
                .map(|q| (0..3).map(|i| (q[i] as f64 - cu[i]) * up[i]).sum::<f64>())
                .fold((f64::MAX, f64::MIN), |(a, z), v| (a.min(v), z.max(v)));
            (
                [r, up, e].map(|v| v.map(|x| x as f32)),
                cu.map(|x| x as f32),
                (len.1 - len.0) as f32,
            )
        };
        let palette = |i: usize| -> [f32; 3] {
            let h = (i as f32 * 0.618_034).fract() * 6.0;
            let x = 1.0 - (h % 2.0 - 1.0).abs();
            let (r, g, b) = match h as usize {
                0 => (1.0, x, 0.0),
                1 => (x, 1.0, 0.0),
                2 => (0.0, 1.0, x),
                3 => (0.0, x, 1.0),
                4 => (x, 0.0, 1.0),
                _ => (1.0, 0.0, x),
            };
            [r, g, b].map(|c| 70.0 + 160.0 * c)
        };
        let cell = 420usize;
        let (w, h) = (cell * 2, cell * 4);
        let mut px = vec![24u8; w * h * 3];
        for (col, (muscles, bones)) in [(&male_m, &male_b), (&fem_m, &fem_b)].into_iter().enumerate() {
            let ([r, u, e], c, len) = frame(bones);
            let span = len * 1.25;
            let neg = |v: [f32; 3]| v.map(|x| -x);
            let mut meshes: Vec<(&[[f32; 3]], &[u32], [f32; 3])> = bones
                .iter()
                .map(|b| (b.positions.as_slice(), b.indices.as_slice(), [235.0, 235.0, 225.0]))
                .collect();
            for (i, m) in muscles.iter().enumerate() {
                meshes.push((m.positions.as_slice(), m.indices.as_slice(), palette(i)));
            }
            let views = [[r, u, e], [neg(r), u, neg(e)], [r, neg(e), neg(u)]];
            for (row, basis) in views.into_iter().enumerate() {
                let p = Panel {
                    meshes: meshes.clone(),
                    basis,
                    center: c,
                    span,
                };
                draw_panel(&mut px, w, col * cell, row * cell, cell, &p);
            }
            // Kesit: ön kol ortası (ulna merkezinden 3 cm el yönüne), düzlem r-e; vokselle içerik testi.
            let vox: Vec<Option<muscle_split::AtlasPart>> = muscles
                .iter()
                .chain(bones.iter())
                .map(|m| overlap::voxels(&m.key, &m.positions, &m.indices))
                .collect();
            let s_span = span * 0.35;
            let mid = [0, 1, 2].map(|i| c[i] - 0.03 * u[i]);
            for y in 0..cell {
                for x in 0..cell {
                    let a = (x as f32 / cell as f32 - 0.5) * s_span;
                    let b = (0.5 - y as f32 / cell as f32) * s_span;
                    let q = [0, 1, 2].map(|i| mid[i] + a * r[i] + b * e[i]);
                    let g = q.map(|v| (v as f64 * 1000.0 + 1000.0).round() as usize);
                    let mut hits = Vec::new();
                    for (k, v) in vox.iter().enumerate() {
                        if v.as_ref().is_some_and(|v| v.contains(g)) {
                            hits.push(k);
                        }
                    }
                    let nm = muscles.len();
                    let colr: [f32; 3] = if hits.iter().any(|k| *k >= nm) {
                        [235.0, 235.0, 225.0]
                    } else if hits.len() > 1 {
                        [255.0, 0.0, 255.0]
                    } else if let Some(k) = hits.first() {
                        palette(*k)
                    } else {
                        continue;
                    };
                    let o = ((3 * cell + y) * w + col * cell + x) * 3;
                    for i in 0..3 {
                        px[o + i] = colr[i] as u8;
                    }
                }
            }
        }
        let out = root.join("data/raw/nlm-vhf/derived/muscle-split-work/onkol.png");
        write_rgb_png(&out, w, h, &px);
        println!("yazıldı: {}", out.display());
    }

    /// NLM kas yüzeyinin (kesitten, uydurmadan önce) deri dışı köşelerinin hangi kemik dönüşümüyle taşındığı
    /// (`frames.rs`, ham BT çerçevesinde en yakın kemikler). Varsayılan sağ brachioradialis; `FMA=` ile başka kas.
    /// İçerideki ve dışarıdaki köşeler için baskın kemik sayımı ve ortalama ağırlık.
    /// `cargo test --release -p anatomy-prep -- --ignored nlm_frames_diag --nocapture`.
    #[test]
    #[ignore]
    fn nlm_frames_diag() {
        let fma = std::env::var("FMA").unwrap_or_else(|_| "FMA38486".into());
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dbg = root.join("assets/debug");
        let dir = root.join("data/raw/nlm-vhf/derived");
        let frames = frames::Frames::read(&dbg.join(cache::FRAMES)).unwrap();
        let parts = cache::read_parts(&dbg.join(cache::PARTS)).unwrap();
        let skin = parts.iter().find(|p| p.key == "HRA:VH_F_skin").unwrap();
        let field = arm::SkinField::new(&ObjPart {
            positions: skin.positions.clone(),
            indices: skin.indices.clone(),
            ..Default::default()
        });
        let map = nlm::NlmToCt::read(&dir.join("nlm-ince.json")).unwrap();
        let mut labels = nlm_muscles::Labels::read(&dir.join("labels.bin")).unwrap();
        labels.fill_empty_slices();
        let surf = nlm_muscles::surfaces(&labels, &map, &frames, None)
            .into_iter()
            .find(|s| s.key == format!("MALE:{fma}"))
            .expect("yüzey yok");
        let mut stats: BTreeMap<(bool, String), (usize, f64)> = BTreeMap::new();
        let (mut n_out, mut n) = (0, 0);
        for q in &surf.positions {
            let q = q.map(f64::from);
            let out = field.depth(q) < -0.002;
            let raw = ct::lps_mm_to_raw(frames.placed_to_ct(q)).map(f64::from);
            let w = frames.raw_weights(raw);
            let Some((k, wt)) = w.first() else { continue };
            let e = stats.entry((out, k.to_string())).or_default();
            e.0 += 1;
            e.1 += wt;
            n += 1;
            n_out += out as usize;
        }
        println!("{fma}: {} köşe, deri dışı {:.1}%", n, 100.0 * n_out as f64 / n.max(1) as f64);
        for ((out, k), (c, wsum)) in &stats {
            println!(
                "  {} baskın {k}: {c} köşe, ortalama ağırlık {:.2}",
                if *out { "dışarıda" } else { "içeride " },
                wsum / *c as f64
            );
        }
    }

    /// Sağ ön kol, kaynağa göre renkli (14 Ara 2026, şişkinlik teşhisi). NLM uydurması önbellekten burada
    /// çalıştırılır (`nlm_fit_real` gibi, ~6 dk). Üst satır üç boyutlu (önden): `NLM:` kaslar yeşil tonları,
    /// uyarlanmış (`MALE:`) kırmızı tonları; yalnız NLM, yalnız MALE, ikisi. Alt satır dirsekten bileğe %15/%30/%50
    /// kesitler (1 mm voksel): NLM yeşil, MALE kırmızı, ikisi sarı, kemik beyaz, deri gri. Ön kol: kas merkezi
    /// ulna ekseninde dirsekle bilek arasında ve eksene 8 cm'den yakın. Kas listesi (FMA, kaynak, hacim cm³)
    /// yazdırılır. `cargo test --release -p anatomy-prep -- --ignored forearm_source_view --nocapture`;
    /// çıktı `muscle-split-work/onkol-kaynak.png`.
    #[test]
    #[ignore]
    fn forearm_source_view() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dbg = root.join("assets/debug");
        let frames = frames::Frames::read(&dbg.join(cache::FRAMES)).unwrap();
        let parts = cache::read_parts(&dbg.join(cache::PARTS)).unwrap();
        let get = |k: &str| parts.iter().find(|p| p.key == k).unwrap_or_else(|| panic!("yok: {k}"));
        let v3 = |p: &[[f32; 3]]| -> Vec<icp::V3> { p.iter().map(|q| q.map(f64::from)).collect() };
        let bones: Vec<&cache::CachedPart> = ["BH:RADIUS_RIGHT", "BH:ULNA_RIGHT", "MALE:radius_outside_ct_RIGHT", "MALE:ulna_outside_ct_RIGHT"]
            .iter()
            .map(|k| get(k))
            .collect();
        let skin = get("HRA:VH_F_skin");
        let mut nodes: Vec<hra::HraNode> = parts
            .iter()
            .filter(|p| p.key.starts_with("MALE:") && p.system == "muscular")
            .map(|p| hra::HraNode {
                key: p.key.clone(),
                name: p.key.clone(),
                ontology: None,
                parent: None,
                part: Some(ObjPart {
                    file_id: p.key.clone(),
                    positions: p.positions.clone(),
                    indices: p.indices.clone(),
                    ..Default::default()
                }),
            })
            .collect();
        let mut systems: BTreeMap<String, System> =
            nodes.iter().map(|n| (n.key.clone(), System::Muscular)).collect();
        add_nlm_muscles(&root.join("data/raw/nlm-vhf/derived"), &frames, &mut nodes, &mut systems, None).unwrap();
        // Ulna ekseni (dolgulu), dirsekten bileğe; dirsek: humerusa yakın uç.
        let mut ul = v3(&bones[1].positions);
        ul.extend(v3(&bones[3].positions));
        let (cu, au) = arm::pca(&ul);
        let hum = icp::centroid(&v3(&get("BH:HUMERUS_RIGHT").positions));
        let mut ax = au[0];
        if (0..3).map(|i| ax[i] * (hum[i] - cu[i])).sum::<f64>() > 0.0 {
            ax = ax.map(|x| -x);
        }
        let proj = |p: icp::V3| (0..3).map(|i| (p[i] - cu[i]) * ax[i]).sum::<f64>();
        let (t0, t1) = ul.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(proj(*p)), b.max(proj(*p))));
        let radial = |p: icp::V3| {
            let t = proj(p);
            (0..3).map(|i| (p[i] - cu[i] - t * ax[i]).powi(2)).sum::<f64>().sqrt()
        };
        let fore: Vec<&hra::HraNode> = nodes
            .iter()
            .filter(|n| {
                let Some(p) = &n.part else { return false };
                let c = icp::centroid(&v3(&p.positions));
                let t = proj(c);
                t > t0 && t < t1 && radial(c) < 0.08
            })
            .collect();
        for n in &fore {
            let p = n.part.as_ref().unwrap();
            println!("  {} {:.1} cm³", n.key, simplify::volume(&p.positions, &p.indices).abs() * 1e6);
        }
        let is_nlm = |n: &hra::HraNode| n.key.starts_with("NLM:");
        let shade = |k: usize, nlm: bool| -> [f32; 3] {
            let f = (k % 5) as f32 * 0.12;
            if nlm { [40.0 + 60.0 * f, 200.0 - 80.0 * f, 70.0 + 80.0 * f] } else { [230.0 - 60.0 * f, 60.0 + 70.0 * f, 50.0 + 40.0 * f] }
        };
        // Görüş: yukarı = dirseğe doğru, sağ = ulnadan radiusa.
        let cr = icp::centroid(&v3(&bones[0].positions));
        let up = ax.map(|x| -x);
        let d = [0, 1, 2].map(|i| cr[i] - cu[i]);
        let kk = (0..3).map(|i| d[i] * up[i]).sum::<f64>();
        let mut r = [0, 1, 2].map(|i| d[i] - kk * up[i]);
        let l = (0..3).map(|i| r[i] * r[i]).sum::<f64>().sqrt();
        r = r.map(|x| x / l);
        let e = [up[1] * r[2] - up[2] * r[1], up[2] * r[0] - up[0] * r[2], up[0] * r[1] - up[1] * r[0]];
        let [rf, uf, ef] = [r, up, e].map(|v| v.map(|x| x as f32));
        let center = [0, 1, 2].map(|i| (cu[i] + ax[i] * (t0 + 0.35 * (t1 - t0))) as f32);
        let cell = 450usize;
        let (w, h) = (cell * 3, cell * 2);
        let mut px = vec![24u8; w * h * 3];
        for col in 0..3 {
            let mut meshes: Vec<(&[[f32; 3]], &[u32], [f32; 3])> = Vec::new();
            for b in &bones {
                meshes.push((&b.positions, &b.indices, [235.0, 235.0, 225.0]));
            }
            for (k, n) in fore.iter().enumerate() {
                let nl = is_nlm(n);
                if (col == 0 && !nl) || (col == 1 && nl) {
                    continue;
                }
                let p = n.part.as_ref().unwrap();
                meshes.push((&p.positions, &p.indices, shade(k, nl)));
            }
            draw_panel(&mut px, w, col * cell, 0, cell, &Panel { meshes, basis: [rf, uf, ef], center, span: 0.32 });
        }
        // Kesitler.
        let vox: Vec<(bool, muscle_split::AtlasPart)> = fore
            .iter()
            .filter_map(|n| {
                let p = n.part.as_ref().unwrap();
                overlap::voxels(&n.key, &p.positions, &p.indices).map(|v| (is_nlm(n), v))
            })
            .collect();
        let bv: Vec<muscle_split::AtlasPart> = bones.iter().filter_map(|b| overlap::voxels(&b.key, &b.positions, &b.indices)).collect();
        let span = 0.14f64;
        for (col, frac) in [0.15, 0.30, 0.50].into_iter().enumerate() {
            let mid = [0, 1, 2].map(|i| cu[i] + ax[i] * (t0 + frac * (t1 - t0)));
            for y in 0..cell {
                for x in 0..cell {
                    let a = (x as f64 / cell as f64 - 0.5) * span;
                    let b = (0.5 - y as f64 / cell as f64) * span;
                    let q = [0, 1, 2].map(|i| mid[i] + a * r[i] + b * e[i]);
                    let g = q.map(|v| (v * 1000.0 + 1000.0).round() as usize);
                    let (mut nn, mut mm) = (false, false);
                    for (nl, v) in &vox {
                        if v.contains(g) {
                            if *nl { nn = true } else { mm = true }
                        }
                    }
                    let col_px: Option<[f32; 3]> = if bv.iter().any(|v| v.contains(g)) {
                        Some([235.0, 235.0, 225.0])
                    } else {
                        match (nn, mm) {
                            (true, true) => Some([240.0, 220.0, 60.0]),
                            (true, false) => Some([60.0, 190.0, 90.0]),
                            (false, true) => Some([220.0, 70.0, 60.0]),
                            _ => None,
                        }
                    };
                    if let Some(c) = col_px {
                        let o = ((cell + y) * w + col * cell + x) * 3;
                        px[o..o + 3].copy_from_slice(&c.map(|v| v as u8));
                    }
                }
            }
            // Deri: kesit düzleminin 1,5 mm yakınındaki köşeler.
            for p in &skin.positions {
                let p = p.map(f64::from);
                let dd = [0, 1, 2].map(|i| p[i] - mid[i]);
                if (0..3).map(|i| dd[i] * ax[i]).sum::<f64>().abs() > 0.0015 {
                    continue;
                }
                let a = (0..3).map(|i| dd[i] * r[i]).sum::<f64>();
                let b = (0..3).map(|i| dd[i] * e[i]).sum::<f64>();
                let x = ((a / span + 0.5) * cell as f64) as i64;
                let y = ((0.5 - b / span) * cell as f64) as i64;
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (xx, yy) = (x + dx, y + dy);
                    if xx >= 0 && yy >= 0 && (xx as usize) < cell && (yy as usize) < cell {
                        let o = ((cell + yy as usize) * w + col * cell + xx as usize) * 3;
                        px[o..o + 3].copy_from_slice(&[150, 150, 150]);
                    }
                }
            }
        }
        let out = root.join("data/raw/nlm-vhf/derived/muscle-split-work/onkol-kaynak.png");
        write_rgb_png(&out, w, h, &px);
        println!("yazıldı: {}", out.display());
    }

    /// Kas hacmi teşhisi: uyarlanmış her kasın (`MALE:`/`NLM:`) hacmi / erkeğin özgün kasınınki (`ORIG:`), ve
    /// sınırlayıcı kutunun en uzun kenarı oranı. Şişen ya da ezilen kasları bulmak için; TSV
    /// `muscle-split-work/hacim.tsv`. `DUMP=<dosya> cargo test --release -p anatomy-prep -- --ignored
    /// muscle_volume_audit --nocapture`.
    #[test]
    #[ignore]
    fn muscle_volume_audit() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dump = cache::read_parts(Path::new(&std::env::var("DUMP").expect("DUMP"))).unwrap();
        let fem = cache::read_parts(&root.join("assets/debug").join(cache::PARTS)).unwrap();
        let extent = |p: &[[f32; 3]]| {
            let (lo, hi) = obj::bounds(p);
            (0..3).map(|i| hi[i] - lo[i]).fold(0.0f32, f32::max) as f64
        };
        let mut tsv = String::from("fma	kaynak	hacim_oran	boy_oran	ozgun_cm3
");
        for o in dump.iter().filter(|p| p.key.starts_with("ORIG:")) {
            let fma = &o.key[5..];
            let Some(a) = fem.iter().find(|p| p.key == format!("MALE:{fma}") || p.key == format!("NLM:{fma}")) else {
                continue;
            };
            let vo = simplify::volume(&o.positions, &o.indices).abs();
            let va = simplify::volume(&a.positions, &a.indices).abs();
            tsv += &format!(
                "{fma}\t{}\t{:.2}\t{:.2}\t{:.1}\n",
                a.key.split(':').next().unwrap(),
                va / vo.max(1e-12),
                extent(&a.positions) / extent(&o.positions).max(1e-12),
                vo * 1e6
            );
        }
        let out = root.join("data/raw/nlm-vhf/derived/muscle-split-work/hacim.tsv");
        std::fs::write(&out, tsv).unwrap();
        println!("yazıldı: {}", out.display());
    }

    /// Sağ dirsek yakından: sütunlar kadın (BoneHub kemikleri + görüş alanı dışı dolgular mavi), oturtulmuş erkek,
    /// ikisi üst üste; satırlar iki yön (önden: radius sağda; yandan: 90° döndürülmüş). Kadın: humerus beyaz,
    /// radius açık sarı, ulna açık yeşil. Erkek: humerus kırmızı, radius turuncu, ulna mor. Yukarı: kadının
    /// humerus ekseni. `DUMP=<dosya> cargo test --release -p anatomy-prep -- --ignored elbow_view --nocapture`;
    /// çıktı `muscle-split-work/dirsek.png`.
    #[test]
    #[ignore]
    fn elbow_view() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dump = cache::read_parts(Path::new(&std::env::var("DUMP").expect("DUMP"))).unwrap();
        let fem = cache::read_parts(&root.join("assets/debug").join(cache::PARTS)).unwrap();
        let get = |set: &'_ [cache::CachedPart], k: &str| -> usize {
            set.iter().position(|p| p.key == k).unwrap_or_else(|| panic!("yok: {k}"))
        };
        let female = [
            ("BH:HUMERUS_RIGHT", [235.0, 235.0, 225.0]),
            ("BH:RADIUS_RIGHT", [240.0, 225.0, 150.0]),
            ("BH:ULNA_RIGHT", [170.0, 230.0, 170.0]),
            ("DONOR:humerus_outside_ct_RIGHT", [110.0, 170.0, 240.0]),
            ("MALE:radius_outside_ct_RIGHT", [90.0, 140.0, 230.0]),
            ("MALE:ulna_outside_ct_RIGHT", [60.0, 110.0, 220.0]),
        ];
        let male = [
            ("FITBONE:right humerus", [225.0, 60.0, 50.0]),
            ("FITBONE:right radius", [240.0, 150.0, 40.0]),
            ("FITBONE:right ulna", [160.0, 70.0, 200.0]),
        ];
        let fp: Vec<(&cache::CachedPart, [f32; 3])> = female.iter().map(|(k, c)| (&fem[get(&fem, k)], *c)).collect();
        let mp: Vec<(&cache::CachedPart, [f32; 3])> = male.iter().map(|(k, c)| (&dump[get(&dump, k)], *c)).collect();
        let v3 = |p: &cache::CachedPart| -> Vec<icp::V3> { p.positions.iter().map(|q| q.map(f64::from)).collect() };
        let trunk = icp::centroid(&v3(&dump[get(&dump, "FITBONE:gövde")]));
        let mut hum = v3(fp[0].0);
        hum.extend(v3(fp[3].0));
        let (ch, ah) = arm::pca(&hum);
        // Yukarı: humerus ekseni, ön koldan uzak uca (omuza) doğru.
        let mut up = ah[0];
        let cu0 = icp::centroid(&v3(fp[2].0));
        if (0..3).map(|i| up[i] * (cu0[i] - ch[i])).sum::<f64>() > 0.0 {
            up = up.map(|x| -x);
        }
        let _ = trunk;
        let t: Vec<f64> = hum.iter().map(|p| (0..3).map(|i| (p[i] - ch[i]) * up[i]).sum()).collect();
        let lo = t.iter().cloned().fold(f64::MAX, f64::min);
        let center = [0, 1, 2].map(|i| (ch[i] + up[i] * (lo + 0.02)) as f32);
        let (cr, cu) = (icp::centroid(&v3(fp[1].0)), icp::centroid(&v3(fp[2].0)));
        let d = [0, 1, 2].map(|i| cr[i] - cu[i]);
        let k = (0..3).map(|i| d[i] * up[i]).sum::<f64>();
        let mut r = [0, 1, 2].map(|i| d[i] - k * up[i]);
        let n = (0..3).map(|i| r[i] * r[i]).sum::<f64>().sqrt();
        r = r.map(|x| x / n);
        let e = [up[1] * r[2] - up[2] * r[1], up[2] * r[0] - up[0] * r[2], up[0] * r[1] - up[1] * r[0]];
        let [r, up, e] = [r, up, e].map(|v| v.map(|x| x as f32));
        let neg = |v: [f32; 3]| v.map(|x| -x);
        let views = [[r, up, e], [e, up, neg(r)]];
        let cell = 500usize;
        let (w, h) = (cell * 3, cell * 2);
        let mut px = vec![24u8; w * h * 3];
        for (vi, basis) in views.into_iter().enumerate() {
            for col in 0..3 {
                let mut meshes: Vec<(&[[f32; 3]], &[u32], [f32; 3])> = Vec::new();
                if col != 1 {
                    for (p, c) in &fp {
                        meshes.push((&p.positions, &p.indices, *c));
                    }
                }
                if col != 0 {
                    for (p, c) in &mp {
                        meshes.push((&p.positions, &p.indices, *c));
                    }
                }
                draw_panel(&mut px, w, col * cell, vi * cell, cell, &Panel { meshes, basis, center, span: 0.22 });
            }
        }
        let out = root.join("data/raw/nlm-vhf/derived/muscle-split-work/dirsek.png");
        write_rgb_png(&out, w, h, &px);
        println!("yazıldı: {}", out.display());
    }

    /// Kol kemiklerinin kendi ekseni etrafındaki dönmesi (iki kol, humerus/radius/ulna; döküm dosyasından):
    /// (a) oturtulmuş erkek kemiği kendi ekseninde -150..+180° döndürülünce iki yönlü uzaklık (kadın + görüş
    /// alanı dışı dolgu); (b) iki ucun en geniş yönünün (ekseni dik düzlemde; humerusun distal ucunda
    /// epikondiller arası) kadınla erkek arasındaki açısı (0-90°; işaretli: eksen etrafında). Gövdeden uzak uç
    /// distal. `DUMP=<dosya> cargo test --release -p anatomy-prep -- --ignored arm_roll_diag --nocapture`.
    #[test]
    #[ignore]
    fn arm_roll_diag() {
        use icp::{Similarity, V3};
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dump = cache::read_parts(Path::new(&std::env::var("DUMP").expect("DUMP"))).unwrap();
        let fem = cache::read_parts(&root.join("assets/debug").join(cache::PARTS)).unwrap();
        let pts = |set: &[cache::CachedPart], k: &str| -> Option<Vec<V3>> {
            set.iter().find(|p| p.key == k).map(|p| p.positions.iter().map(|q| q.map(f64::from)).collect())
        };
        let dotv = |a: V3, b: V3| (0..3).map(|i| a[i] * b[i]).sum::<f64>();
        let subv = |a: V3, b: V3| [0, 1, 2].map(|i| a[i] - b[i]);
        let cross = |a: V3, b: V3| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        // Özgün erkek kemiği: oturtulmuşla köşe eşlemesi tutan `ORIGBONE:`.
        let original = |anchor: &str| -> (Vec<V3>, Similarity) {
            let f = pts(&dump, &format!("FITBONE:{anchor}")).unwrap();
            for p in dump.iter().filter(|p| p.key.starts_with("ORIGBONE:")) {
                if p.positions.len() != f.len() {
                    continue;
                }
                let o: Vec<V3> = p.positions.iter().map(|q| q.map(f64::from)).collect();
                let t = icp::horn(&o, &f, true);
                if o.iter().zip(&f).all(|(a, b)| icp::dist2(t.apply(*a), *b) < 1e-8) {
                    return (o, t);
                }
            }
            panic!("özgün kemik yok: {anchor}");
        };
        let trunk = icp::centroid(&pts(&dump, "FITBONE:gövde").unwrap());
        let sub = |v: &[V3], n: usize| -> Vec<V3> { v.iter().step_by((v.len() / n).max(1)).copied().collect() };
        // Bir ucun en geniş yönü: eksene dik düzlemde, uçtaki %15'lik dilimin ana yönü.
        let wide = |v: &[V3], c: V3, ax: V3, distal: bool| -> V3 {
            let t: Vec<f64> = v.iter().map(|p| dotv(subv(*p, c), ax)).collect();
            let (lo, hi) = t.iter().fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(*x), b.max(*x)));
            let cut = if distal { hi - 0.15 * (hi - lo) } else { lo + 0.15 * (hi - lo) };
            let slab: Vec<V3> = v
                .iter()
                .zip(&t)
                .filter(|(_, x)| if distal { **x >= cut } else { **x <= cut })
                .map(|(p, x)| subv(*p, [0, 1, 2].map(|i| c[i] + ax[i] * x)))
                .collect();
            arm::pca(&slab).1[0]
        };
        for side in ["right", "left"] {
            let up = side.to_uppercase();
            for (bone, fill) in [("humerus", "DONOR"), ("radius", "MALE"), ("ulna", "MALE")] {
                let anchor = format!("{side} {bone}");
                let (male, t) = original(&anchor);
                let mut dst = pts(&fem, &format!("BH:{}_{up}", bone.to_uppercase())).unwrap();
                if let Some(f) = pts(&fem, &format!("{fill}:{bone}_outside_ct_{up}")) {
                    dst.extend(f);
                }
                let dst = sub(&dst, 40000);
                let src = sub(&male, 6000);
                let moved: Vec<V3> = male.iter().map(|p| t.apply(*p)).collect();
                let (cf, af) = arm::pca(&dst);
                let mut ax = af[0];
                if dotv(ax, subv(cf, trunk)) < 0.0 {
                    ax = ax.map(|x| -x); // proksimal -> distal
                }
                let (cm, amv) = arm::pca(&moved);
                let mut axm = amv[0];
                if dotv(axm, ax) < 0.0 {
                    axm = axm.map(|x| -x);
                }
                // (a) dönme taraması.
                let mut row = Vec::new();
                let mut best = (f64::MAX, 0);
                for deg in (-150..=180).step_by(30) {
                    let r = arm::about(cm, arm::rot_axis(axm, (deg as f64).to_radians()));
                    let (m2f, f2m) = adapt::two_way(&src, &dst, &r.compose(&t));
                    let tot = (m2f + f2m) * 1000.0;
                    if tot < best.0 {
                        best = (tot, deg);
                    }
                    row.push(format!("{deg:+}° {tot:.1}"));
                }
                // (b) uçların en geniş yönleri.
                let ang = |distal: bool| {
                    let wf = wide(&dst, cf, ax, distal);
                    let wm = wide(&moved, cm, axm, distal);
                    let c = dotv(wf, wm).abs().clamp(0.0, 1.0).acos().to_degrees();
                    // İşaret: erkeğin yönünden kadınınkine eksen etrafında (ikisi aynı yarıya çevrilmiş).
                    let wm = if dotv(wf, wm) < 0.0 { wm.map(|x| -x) } else { wm };
                    if dotv(cross(wm, wf), ax) < 0.0 { -c } else { c }
                };
                // Humerusa göre göreli dönmenin ekseni (erkek çerçevesinde): dirsek menteşesine (erkek humerusunun
                // epikondiller arası yönü) mi, humerusun / kemiğin uzun eksenine mi yakın?
                if bone != "humerus" {
                    let (hm, ht) = original(&format!("{side} humerus"));
                    let (h, b) = (ht.rot, t.rot);
                    let mut rel = [[0.0; 3]; 3];
                    for i in 0..3 {
                        for j in 0..3 {
                            rel[i][j] = (0..3).map(|k| h[k][i] * b[k][j]).sum();
                        }
                    }
                    let angle = Similarity { scale: 1.0, rot: rel, trans: [0.0; 3] }.angle_deg();
                    let raxis = {
                        let v = [rel[2][1] - rel[1][2], rel[0][2] - rel[2][0], rel[1][0] - rel[0][1]];
                        let n = dotv(v, v).sqrt();
                        v.map(|x| x / n)
                    };
                    let mtrunk = icp::centroid(&male.iter().map(|p| t.apply(*p)).collect::<Vec<_>>());
                    let _ = mtrunk;
                    let (chm, ahm) = arm::pca(&hm);
                    let (_, abm) = arm::pca(&male);
                    let hinge = wide(&hm, chm, ahm[0], true).map(|x| x);
                    // Distal uç: erkek humerusunda ön kola yakın uç.
                    let hinge = {
                        let cb = icp::centroid(&male);
                        let d = if dotv(ahm[0], subv(cb, chm)) > 0.0 { true } else { false };
                        if d { hinge } else { wide(&hm, chm, ahm[0], false) }
                    };
                    let a = |v: V3| dotv(raxis, v).abs().clamp(0.0, 1.0).acos().to_degrees();
                    println!(
                        "    humerusa göre dönme {angle:.0}°; ekseni ile açı: dirsek menteşesi {:.0}°, humerus uzun ekseni {:.0}°, kendi uzun ekseni {:.0}°",
                        a(hinge),
                        a(ahm[0]),
                        a(abm[0])
                    );
                }
                println!(
                    "{anchor}: en iyi dönme {:+}° (toplam {:.1} mm); en geniş yön farkı proksimal {:+.0}°, distal {:+.0}°\n    {}",
                    best.1,
                    best.0,
                    ang(false),
                    ang(true),
                    row.join(", ")
                );
            }
        }
    }

    /// Sağ ulna ve radius oturtma teşhisi (döküm dosyasından, hat çalıştırmadan). Oturtulmuş dönüşüm, özgün
    /// erkek kemiği (`ORIGBONE:`) ile oturtulmuşun (`FITBONE:`) köşe eşlemesinden geri çıkarılır. Ulna: ölçek
    /// taraması (her ölçekte iki başlangıç; iki yönlü uzaklık, rms, uçların eksen boyunca kayması). Radius ve
    /// ulna: humerusa göre kendi ekseni etrafındaki dönme (burulma) ve o eksende ±90° döndürünce iki yönlü
    /// uzaklık. `DUMP=<dosya> cargo test --release -p anatomy-prep -- --ignored arm_fit_diag --nocapture`.
    #[test]
    #[ignore]
    fn arm_fit_diag() {
        use icp::{Similarity, V3};
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dump = cache::read_parts(Path::new(&std::env::var("DUMP").expect("DUMP"))).unwrap();
        let fem = cache::read_parts(&root.join("assets/debug").join(cache::PARTS)).unwrap();
        let pts = |set: &[cache::CachedPart], k: &str| -> Vec<V3> {
            let p = set.iter().find(|p| p.key == k).unwrap_or_else(|| panic!("yok: {k}"));
            p.positions.iter().map(|q| q.map(f64::from)).collect()
        };
        let fitted = |fma: &str, anchor: &str| -> (Vec<V3>, Similarity) {
            let (o, f) = (pts(&dump, &format!("ORIGBONE:{fma}")), pts(&dump, &format!("FITBONE:{anchor}")));
            assert_eq!(o.len(), f.len(), "{anchor}: köşe sayısı tutmuyor");
            let t = icp::horn(&o, &f, true);
            let err = o.iter().zip(&f).map(|(a, b)| icp::dist2(t.apply(*a), *b).sqrt()).fold(0.0, f64::max);
            assert!(err < 1e-4, "{anchor}: dönüşüm geri çıkmadı ({err})");
            (o, t)
        };
        let sub = |v: &[V3], n: usize| -> Vec<V3> { v.iter().step_by((v.len() / n).max(1)).copied().collect() };
        let rot_of = |r: [[f64; 3]; 3], v: V3| -> V3 { [0, 1, 2].map(|i| (0..3).map(|j| r[i][j] * v[j]).sum()) };
        // Humerusun FMA'sı: oturtulmuşla köşe sayısı ve eşlemesi tutan özgün kemik.
        let hum_fma = {
            let f = pts(&dump, "FITBONE:right humerus");
            dump.iter()
                .filter_map(|p| p.key.strip_prefix("ORIGBONE:"))
                .find(|k| {
                    let o = pts(&dump, &format!("ORIGBONE:{k}"));
                    o.len() == f.len() && {
                        let t = icp::horn(&o, &f, true);
                        o.iter().zip(&f).all(|(a, b)| icp::dist2(t.apply(*a), *b) < 1e-8)
                    }
                })
                .expect("humerus bulunamadı")
                .to_owned()
        };
        let (_, hum_t) = fitted(&hum_fma, "right humerus");
        let opts = icp::IcpOptions { iterations: 150, trim: 0.2, with_scale: false, max_dist: 0.08, cell: 0.004 };
        for (fma, anchor, bh, fill) in [
            ("FMA23467", "right ulna", "BH:ULNA_RIGHT", "MALE:ulna_outside_ct_RIGHT"),
            ("FMA23464", "right radius", "BH:RADIUS_RIGHT", "MALE:radius_outside_ct_RIGHT"),
        ] {
            let (male, t) = fitted(fma, anchor);
            let src = sub(&male, 6000);
            let mut dst = pts(&fem, bh);
            dst.extend(pts(&fem, fill));
            let dst = sub(&dst, 40000);
            // Kadın ekseni (proksimal -> distal: humerusa uzak uç distal).
            let (cf, af) = arm::pca(&dst);
            let hc = icp::centroid(&pts(&dump, "FITBONE:right humerus"));
            let mut ax = af[0];
            if (0..3).map(|i| ax[i] * (hc[i] - cf[i])).sum::<f64>() > 0.0 {
                ax = ax.map(|x| -x);
            }
            let span = |v: &[V3]| {
                v.iter()
                    .map(|p| (0..3).map(|i| (p[i] - cf[i]) * ax[i]).sum::<f64>())
                    .fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)))
            };
            let (f0, f1) = span(&dst);
            let ends = |tr: &Similarity| {
                let moved: Vec<V3> = male.iter().map(|p| tr.apply(*p)).collect();
                let (m0, m1) = span(&moved);
                ((m0 - f0) * 1000.0, (m1 - f1) * 1000.0)
            };
            let line = |tag: &str, tr: &Similarity| {
                let (m2f, f2m) = adapt::two_way(&src, &dst, tr);
                let (p, d) = ends(tr);
                println!(
                    "  {tag}: ölçek {:.3}, erkek->kadın {:.1} mm, kadın->erkek {:.1} mm, toplam {:.1}; proksimal uç kayması {p:+.0} mm, distal {d:+.0} mm (+: distale doğru)",
                    tr.scale,
                    m2f * 1000.0,
                    f2m * 1000.0,
                    (m2f + f2m) * 1000.0
                );
            };
            println!("{anchor}: kadın (+dolgu) boy {:.0} mm", (f1 - f0) * 1000.0);
            // Ters dönme denetimi: erkek kemiğin özgün humerusa yakın ucu (proksimal), taşındıktan sonra kadının
            // ekseninde hangi tarafta? (0 = kadının proksimal ucu, 1 = distal ucu)
            {
                let hum_male = icp::centroid(&pts(&dump, &format!("ORIGBONE:{hum_fma}")));
                let (cmo, amo) = arm::pca(&male);
                let mut a = amo[0];
                if (0..3).map(|i| a[i] * (hum_male[i] - cmo[i])).sum::<f64>() < 0.0 {
                    a = a.map(|x| -x);
                }
                let proj: Vec<f64> = male.iter().map(|p| (0..3).map(|i| (p[i] - cmo[i]) * a[i]).sum()).collect();
                let top = proj.iter().cloned().fold(f64::MIN, f64::max);
                let prox: Vec<V3> = male.iter().zip(&proj).filter(|(_, t)| **t > top - 0.03).map(|(p, _)| t.apply(*p)).collect();
                let c = icp::centroid(&prox);
                let tt = (0..3).map(|i| (c[i] - cf[i]) * ax[i]).sum::<f64>();
                println!("  erkeğin proksimal ucu (son 3 cm) kadın ekseninde: {:.2} (0 proksimal, 1 distal)", (tt - f0) / (f1 - f0));
            }
            line("şu anki", &t);
            let free = icp::icp_from(&src, dst.clone(), icp::IcpOptions { with_scale: true, ..opts }, t);
            line("serbest ölçek, şu andan", &free.transform);
            // Ölçek taraması: şu anki ölçeğin 0,85-1,35 katı (gövde ölçeği bilinmiyor; kapı aralığını kapsar).
            for k in 0..11 {
                let sc = t.scale * (0.85 + 0.05 * k as f64);
                for (tag, target) in [("kadın merkezi", cf), ("şu anki merkez", icp::centroid(&src.iter().map(|p| t.apply(*p)).collect::<Vec<_>>()))] {
                    let mut init = Similarity { scale: sc, ..t };
                    let cm = icp::centroid(&src.iter().map(|p| init.apply(*p)).collect::<Vec<_>>());
                    init.trans = [0, 1, 2].map(|i| init.trans[i] + target[i] - cm[i]);
                    let r = adapt::icp_fixed_scale(&src, dst.clone(), opts, init);
                    line(&format!("ölçek x{:.2}, {tag}", 0.85 + 0.05 * k as f64), &r.transform);
                }
            }
            // Uç hizalaması: erkeğin proksimal ucunu (humerusa yakın uç) kadının (+dolgu) proksimal ucuna, ekseni
            // kadının eksenine çakıştır; sonra sabit ölçekle oturt.
            {
                let hum_male = icp::centroid(&pts(&dump, &format!("ORIGBONE:{hum_fma}")));
                let (cmo, amo) = arm::pca(&male);
                let mut a = amo[0];
                if (0..3).map(|i| a[i] * (hum_male[i] - cmo[i])).sum::<f64>() < 0.0 {
                    a = a.map(|x| -x);
                }
                let pm: Vec<f64> = male.iter().map(|p| (0..3).map(|i| (p[i] - cmo[i]) * a[i]).sum()).collect();
                let top = pm.iter().cloned().fold(f64::MIN, f64::max);
                let tip_m = icp::centroid(&male.iter().zip(&pm).filter(|(_, t)| **t > top - 0.015).map(|(p, _)| *p).collect::<Vec<_>>());
                let tip_f = icp::centroid(
                    &dst.iter()
                        .filter(|p| (0..3).map(|i| (p[i] - cf[i]) * ax[i]).sum::<f64>() < f0 + 0.015)
                        .copied()
                        .collect::<Vec<_>>(),
                );
                // Erkeğin distal yönü (−a), şu anki dönmeyle taşınıp kadının distal eksenine (ax) çevrilir.
                let moved = rot_of(t.rot, a.map(|x| -x));
                let fix = arm::rot_between(moved, ax);
                let mut rot = [[0.0; 3]; 3];
                for i in 0..3 {
                    for j in 0..3 {
                        rot[i][j] = (0..3).map(|k| fix[i][k] * t.rot[k][j]).sum();
                    }
                }
                let mut rows = Vec::new();
                for k in 0..9 {
                    let sc = t.scale * (0.85 + 0.05 * k as f64);
                    let mut init = Similarity { scale: sc, rot, trans: [0.0; 3] };
                    let q = init.apply(tip_m);
                    init.trans = [0, 1, 2].map(|i| tip_f[i] - q[i]);
                    let r = adapt::icp_fixed_scale(&src, dst.clone(), opts, init);
                    line(&format!("uç hizalı, ölçek x{:.2}", 0.85 + 0.05 * k as f64), &r.transform);
                    rows.push(r);
                }
                let _ = rows;
            }
            // Burulma: humerusa göre göreli dönmenin erkek kemik ekseni etrafındaki bileşeni.
            let (_, am) = arm::pca(&male);
            let a = am[0];
            let rel = {
                let (h, b) = (hum_t.rot, t.rot);
                let ht = [0, 1, 2].map(|i| [h[0][i], h[1][i], h[2][i]]);
                let mut m = [[0.0; 3]; 3];
                for i in 0..3 {
                    for j in 0..3 {
                        m[i][j] = (0..3).map(|k| ht[i][k] * b[k][j]).sum();
                    }
                }
                m
            };
            let ra = rot_of(rel, a);
            let swing = arm::rot_between(a, ra);
            let st = [0, 1, 2].map(|i| [swing[0][i], swing[1][i], swing[2][i]]);
            let twist = {
                let mut m = [[0.0; 3]; 3];
                for i in 0..3 {
                    for j in 0..3 {
                        m[i][j] = (0..3).map(|k| st[i][k] * rel[k][j]).sum();
                    }
                }
                m
            };
            let tw = Similarity { scale: 1.0, rot: twist, trans: [0.0; 3] }.angle_deg();
            let sw = Similarity { scale: 1.0, rot: swing, trans: [0.0; 3] }.angle_deg();
            println!("  humerusa göre: eksen sapması {sw:.0}°, kendi ekseni etrafında burulma {tw:.0}°");
            // Kendi ekseni etrafında döndür: iki yönlü uzaklık (0° = şu anki).
            let moved: Vec<V3> = male.iter().map(|p| t.apply(*p)).collect();
            let (cm, amv) = arm::pca(&moved);
            let mut row = Vec::new();
            for deg in (-90..=90).step_by(30) {
                let r = arm::about(cm, arm::rot_axis(amv[0], (deg as f64).to_radians()));
                let tr = r.compose(&t);
                let (m2f, f2m) = adapt::two_way(&src, &dst, &tr);
                row.push(format!("{deg:+}° {:.1}", (m2f + f2m) * 1000.0));
            }
            println!("  kendi ekseninde döndürünce iki yönlü toplam (mm): {}", row.join(", "));
        }
    }

    /// Kol uzun kemiklerinin BT görüş alanıyla kesilişi: BoneHub ham ağından (kadının BT segmentasyonu) boy,
    /// görüş alanı sınırına değen köşe oranı ve sağ ulnanın 10 mm'lik eksenel dilim profili; aynı dilimlerde
    /// BT'nin kendisinde kemik vokseli sayısı (ağ merkezinin 25 mm çevresi). `cargo test --release -p
    /// anatomy-prep -- --ignored arm_fov_audit --nocapture`.
    #[test]
    #[ignore]
    fn arm_fov_audit() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/raw");
        let bones = bonehub::read_dir(&root.join("bonehub-female")).unwrap();
        let [cx, cy] = bonehub::FOV_CENTER_MM;
        let rad = |p: [f64; 3]| (p[0] - cx).hypot(p[1] - cy);
        let lps = |b: &bonehub::Bone| -> Vec<[f64; 3]> {
            b.part
                .positions
                .iter()
                .map(|p| ct::raw_to_lps_mm(p.map(f64::from)))
                .collect()
        };
        for side in ["LEFT", "RIGHT"] {
            for bone in ["HUMERUS", "RADIUS", "ULNA"] {
                let name = format!("{bone}_{side}");
                let b = bones.iter().find(|b| b.is(&name)).unwrap();
                let pts = lps(b);
                let (c, ax) = arm::pca(&pts);
                let t: Vec<f64> = pts.iter().map(|p| (0..3).map(|i| (p[i] - c[i]) * ax[0][i]).sum()).collect();
                let len = t.iter().cloned().fold(f64::NEG_INFINITY, f64::max)
                    - t.iter().cloned().fold(f64::INFINITY, f64::min);
                let edge: Vec<&[f64; 3]> =
                    pts.iter().filter(|p| rad(**p) > bonehub::FOV_RADIUS_MM - 2.0).collect();
                let z = |v: &mut dyn Iterator<Item = f64>| {
                    v.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)))
                };
                let (z0, z1) = z(&mut pts.iter().map(|p| p[2]));
                let (e0, e1) = z(&mut edge.iter().map(|p| p[2]));
                println!(
                    "{name}: boy {len:.0} mm, z {z0:.0}..{z1:.0} mm, sınıra 2 mm'den yakın köşe {:.1}% (z {e0:.0}..{e1:.0}), eksen eğimi {:.0}° (z'ye göre)",
                    100.0 * edge.len() as f64 / pts.len() as f64,
                    ax[0][2].abs().acos().to_degrees()
                );
            }
        }
        // Sağ ulna dilim profili + BT.
        let b = bones.iter().find(|b| b.is("ULNA_RIGHT")).unwrap();
        let pts = lps(b);
        let (z0, z1) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, c), p| (a.min(p[2]), c.max(p[2])));
        let ct_path = root.join(FEMALE_CT);
        // Dilim aralığı: ulnanın 80 mm altından üstüne kadar (BT'nin dışına taşarsa kırpılır).
        let mut z = (z1 / 10.0).floor() * 10.0;
        println!("sağ ulna dilimleri (z mm: ağ kesit köşesi, merkez xy, merkezin FOV merkezine uzaklığı, en dış köşe; BT kemik vokseli 25 mm içinde / bunların FOV sınırına 3 mm'den yakın olanı):");
        let mut last_c: Option<[f64; 2]> = None;
        while z > z0 - 80.0 {
            let sec: Vec<&[f64; 3]> = pts.iter().filter(|p| (p[2] - z).abs() < 1.5).collect();
            let c = if sec.is_empty() {
                last_c
            } else {
                let n = sec.len() as f64;
                Some([sec.iter().map(|p| p[0]).sum::<f64>() / n, sec.iter().map(|p| p[1]).sum::<f64>() / n])
            };
            last_c = c;
            let Some(c) = c else {
                z -= 10.0;
                continue;
            };
            let outer = sec.iter().map(|p| rad(**p)).fold(0.0, f64::max);
            let mut ct_line = String::from("BT yok");
            if let Ok(slab) = ct::read_slab(&ct_path, 0, 1) {
                let k = (z / slab.spacing[2]).round();
                if k >= 0.0 {
                    if let Ok(s) = ct::read_slab(&ct_path, k as usize, k as usize + 1) {
                        let (mut n, mut at_edge) = (0, 0);
                        for j in 0..s.ny {
                            for i in 0..s.nx {
                                let (x, y) = (i as f64 * s.spacing[0], j as f64 * s.spacing[1]);
                                if (x - c[0]).hypot(y - c[1]) > 25.0 || s.at(i, j, k as usize) < ct::HYOID_THRESHOLD {
                                    continue;
                                }
                                n += 1;
                                if rad([x, y, 0.0]) > bonehub::FOV_RADIUS_MM - 3.0 {
                                    at_edge += 1;
                                }
                            }
                        }
                        ct_line = format!("BT {n} / {at_edge}");
                    }
                }
            }
            println!(
                "  z {z:.0}: {} köşe, merkez ({:.0}, {:.0}), uzaklık {:.0}, en dış {:.0} mm; {ct_line}",
                sec.len(),
                c[0],
                c[1],
                (c[0] - cx).hypot(c[1] - cy),
                outer
            );
            z -= 10.0;
        }
    }

    /// Kemik oturtma teşhisi (13 Ara 2026): sağ kolda kadının kemikleri (BoneHub, beyaz) ile erkeğin oturtulmuş
    /// kemikleri (çapa dönüşümüyle taşınmış, kırmızı) üst üste; ön kol tabanında önden, yandan, uçtan ve ön kol
    /// ortasından kesit (kesitte yalnız kadın: beyaz, yalnız erkek: kırmızı, ikisi: sarı). Boylar ve iki yönlü yüzey
    /// uzaklıkları yazılır. `ADAPT_DUMP` ile hat çalışmış olmalı (`FITBONE:` girdileri); `DUMP=<dosya> cargo test
    /// --release -p anatomy-prep -- --ignored bone_fit_view --nocapture`; çıktı `muscle-split-work/kemik-oturtma.png`.
    #[test]
    #[ignore]
    fn bone_fit_view() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dump = cache::read_parts(Path::new(&std::env::var("DUMP").expect("DUMP"))).unwrap();
        let fem = cache::read_parts(&root.join("assets/debug").join(cache::PARTS)).unwrap();
        let get = |set: &'_ [cache::CachedPart], k: &str| set.iter().position(|p| p.key == k);
        let pairs = [
            ("BH:RADIUS_RIGHT", "FITBONE:right radius"),
            ("BH:ULNA_RIGHT", "FITBONE:right ulna"),
            ("BH:HUMERUS_RIGHT", "FITBONE:right humerus"),
        ];
        let fb: Vec<&cache::CachedPart> = pairs.iter().map(|(f, _)| &fem[get(&fem, f).expect(f)]).collect();
        let mb: Vec<&cache::CachedPart> = pairs.iter().map(|(_, m)| &dump[get(&dump, m).expect(m)]).collect();
        // Görüş alanı dışı dolgular (çapa hedefinde de var): ölçüye katılır, ayrı renkle çizilir.
        let fills: Vec<Option<&cache::CachedPart>> =
            ["MALE:radius_outside_ct_RIGHT", "MALE:ulna_outside_ct_RIGHT", "DONOR:humerus_outside_ct_RIGHT"]
                .iter()
                .map(|k| get(&fem, k).map(|i| &fem[i]))
                .collect();
        let v3 = |p: &cache::CachedPart| -> Vec<icp::V3> { p.positions.iter().map(|q| q.map(f64::from)).collect() };
        let v3f = |k: usize| -> Vec<icp::V3> {
            let mut v = v3(fb[k]);
            if let Some(f) = fills[k] {
                v.extend(v3(f));
            }
            v
        };
        let length_pts = |pts: Vec<icp::V3>| {
            let (c, ax) = arm::pca(&pts);
            let proj: Vec<f64> = pts.iter().map(|q| (0..3).map(|i| (q[i] - c[i]) * ax[0][i]).sum()).collect();
            let (lo, hi) = proj.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
            ((hi - lo) * 1000.0, c, ax[0])
        };
        let length = |p: &cache::CachedPart| length_pts(v3(p));
        let mean_dist = |a: &[icp::V3], b: &[icp::V3]| {
            let g = icp::Grid::new(b.to_vec(), 0.004);
            let step = (a.len() / 3000).max(1);
            let d: Vec<f64> = a.iter().step_by(step).map(|p| g.nearest(*p, 0.1).map_or(100.0, |x| x.1.sqrt() * 1000.0)).collect();
            d.iter().sum::<f64>() / d.len() as f64
        };
        for (k, (f, m)) in fb.iter().zip(&mb).enumerate() {
            let _ = f;
            let (lf, cf, af) = length_pts(v3f(k));
            let (lm, cm, am) = length(m);
            let ang = (0..3).map(|i| af[i] * am[i]).sum::<f64>().abs().clamp(0.0, 1.0).acos().to_degrees();
            let off = (0..3).map(|i| (cf[i] - cm[i]).powi(2)).sum::<f64>().sqrt() * 1000.0;
            println!(
                "{} (+dolgu {}): boy kadın {lf:.0} mm, erkek oturtulmuş {lm:.0} mm; eksen farkı {ang:.1}°, merkez farkı {off:.1} mm; yüzey uzaklığı erkek->kadın {:.1} mm, kadın->erkek {:.1} mm",
                pairs[k].0,
                if fills[k].is_some() { "var" } else { "yok" },
                mean_dist(&v3(m), &v3f(k)),
                mean_dist(&v3f(k), &v3(m))
            );
        }
        // Görüş tabanı: kadının ön kolu (ulna ekseni yukarı, ulnadan radiusa sağ).
        let (_, cu, up) = length(fb[1]);
        let (_, cr, _) = length(fb[0]);
        let (_, ch, _) = length(fb[2]);
        let mut up = up;
        if (0..3).map(|i| up[i] * (ch[i] - cu[i])).sum::<f64>() < 0.0 {
            up = up.map(|x| -x);
        }
        let d = [0, 1, 2].map(|i| cr[i] - cu[i]);
        let kk = (0..3).map(|i| d[i] * up[i]).sum::<f64>();
        let mut r = [0, 1, 2].map(|i| d[i] - kk * up[i]);
        let l = (0..3).map(|i| r[i] * r[i]).sum::<f64>().sqrt();
        r = r.map(|x| x / l);
        let e = [up[1] * r[2] - up[2] * r[1], up[2] * r[0] - up[0] * r[2], up[0] * r[1] - up[1] * r[0]];
        let [r, up, e] = [r, up, e].map(|v| v.map(|x| x as f32));
        let center = [0, 1, 2].map(|i| (cu[i] as f32 + ch[i] as f32) / 2.0);
        let span = 0.6f32;
        let neg = |v: [f32; 3]| v.map(|x| -x);
        let white = [235.0, 235.0, 225.0];
        let red = [230.0, 70.0, 60.0];
        let cell = 500usize;
        let (w, h) = (cell * 4, cell);
        let mut px = vec![24u8; w * h * 3];
        let views = [[r, up, e], [e, up, neg(r)], [r, neg(e), neg(up)]];
        for (vi, basis) in views.into_iter().enumerate() {
            // Kadın ve erkek ayrı çizilip yan yana değil, üst üste: önce kadın, sonra erkek (z-tamponu ortak değil:
            // ikisini tek panelde birlikte çizmek için tek çağrı).
            let mut meshes: Vec<(&[[f32; 3]], &[u32], [f32; 3])> = Vec::new();
            for b in &fb {
                meshes.push((&b.positions, &b.indices, white));
            }
            for b in fills.iter().flatten() {
                meshes.push((&b.positions, &b.indices, [120.0, 190.0, 240.0]));
            }
            for b in &mb {
                meshes.push((&b.positions, &b.indices, red));
            }
            let c = if vi == 2 { [0, 1, 2].map(|i| cu[i] as f32) } else { center };
            let sp = if vi == 2 { span * 0.4 } else { span };
            draw_panel(&mut px, w, vi * cell, 0, cell, &Panel { meshes, basis, center: c, span: sp });
        }
        // Kesit: ulna merkezinden 3 cm el yönüne.
        let vf: Vec<_> = fb.iter().filter_map(|b| overlap::voxels(&b.key, &b.positions, &b.indices)).collect();
        let vm: Vec<_> = mb.iter().filter_map(|b| overlap::voxels(&b.key, &b.positions, &b.indices)).collect();
        let mid = [0, 1, 2].map(|i| cu[i] as f32 - 0.03 * up[i]);
        let s_span = 0.12f32;
        for y in 0..cell {
            for x in 0..cell {
                let a = (x as f32 / cell as f32 - 0.5) * s_span;
                let b = (0.5 - y as f32 / cell as f32) * s_span;
                let q = [0, 1, 2].map(|i| mid[i] + a * r[i] + b * e[i]);
                let g = q.map(|v| (v as f64 * 1000.0 + 1000.0).round() as usize);
                let inf = vf.iter().any(|v| v.contains(g));
                let inm = vm.iter().any(|v| v.contains(g));
                let col: [f32; 3] = match (inf, inm) {
                    (true, true) => [240.0, 220.0, 60.0],
                    (true, false) => white,
                    (false, true) => red,
                    _ => continue,
                };
                let o = (y * w + 3 * cell + x) * 3;
                for i in 0..3 {
                    px[o + i] = col[i] as u8;
                }
            }
        }
        let out = root.join("data/raw/nlm-vhf/derived/muscle-split-work/kemik-oturtma.png");
        write_rgb_png(&out, w, h, &px);
        println!("yazıldı: {}", out.display());
    }

    /// Kırışıklık teşhisi (13 Ara 2026): bir kasın hedef yüzeyi (NLM etiketi), şablonu (erkekten uyarlanmış) ve
    /// uydurulmuş hâli yan yana, üç yönden, yazılımsal çizimle. Arka yüzü görünen üçgen mavi (katlanma izi).
    /// `FMA=FMA33586 cargo test --release -p anatomy-prep -- --ignored nlm_fit_view --nocapture`;
    /// çıktı `data/raw/nlm-vhf/derived/muscle-split-work/yan-<FMA>.png`.
    #[test]
    #[ignore]
    fn nlm_fit_view() {
        let fma = std::env::var("FMA").unwrap_or_else(|_| "FMA33586".into());
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dbg = root.join("assets/debug");
        let dir = root.join("data/raw/nlm-vhf/derived");
        let frames = frames::Frames::read(&dbg.join(cache::FRAMES)).unwrap();
        let parts = cache::read_parts(&dbg.join(cache::PARTS)).unwrap();
        let tpl = parts
            .iter()
            .find(|p| p.key == format!("MALE:{fma}"))
            .expect("şablon yok");
        let map = nlm::NlmToCt::read(&dir.join("nlm-ince.json")).unwrap();
        let mut labels = nlm_muscles::Labels::read(&dir.join("labels.bin")).unwrap();
        labels.fill_empty_slices();
        let s = nlm_muscles::surfaces(&labels, &map, &frames, None)
            .into_iter()
            .find(|s| nlm_muscles::fma_of(&s.key) == fma)
            .expect("etiket yok");
        let (kept, _) = nlm_muscles::drop_stretched(&s.positions, &s.indices, 0.02);
        let tn = simplify::normals(&s.positions, &kept);
        let mut used = vec![false; s.positions.len()];
        for i in &kept {
            used[*i as usize] = true;
        }
        let (target, target_n): (Vec<icp::V3>, Vec<icp::V3>) = s
            .positions
            .iter()
            .zip(&tn)
            .zip(&used)
            .filter(|(_, u)| **u)
            .map(|((p, n), _)| (p.map(f64::from), n.map(f64::from)))
            .unzip();
        let mut pos: Vec<icp::V3> = tpl.positions.iter().map(|p| p.map(f64::from)).collect();
        let rep = fit_template::fit(
            &mut pos,
            &tpl.indices,
            &target,
            &target_n,
            &fit_template::FitOptions::default(),
        );
        println!(
            "{fma}: ileri {:.1} geri {:.1} hacim {:.2} ters {:.1}%",
            rep.fwd_after_mm, rep.back_after_mm, rep.volume_ratio, rep.flipped_pct
        );
        let fitted: Vec<[f32; 3]> = pos.iter().map(|p| p.map(|x| x as f32)).collect();
        let meshes: [(&[[f32; 3]], &[u32]); 3] = [
            (&s.positions, &kept),
            (&tpl.positions, &tpl.indices),
            (&fitted, &tpl.indices),
        ];
        // Ortak kutu: üç ağın birleşimi (aynı ölçek ve yer).
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for (p, _) in &meshes {
            for q in p.iter() {
                for i in 0..3 {
                    lo[i] = lo[i].min(q[i]);
                    hi[i] = hi[i].max(q[i]);
                }
            }
        }
        // Görüş: (sağa eksen, yukarı eksen, bakış ekseni, bakış işareti).
        let views = [(0usize, 1usize, 2usize, 1.0f32), (0, 1, 2, -1.0), (2, 1, 0, 1.0)];
        let cell = 420usize;
        let (w, h) = (cell * 3, cell * views.len());
        let mut px = vec![24u8; w * h * 3];
        for (vi, &(ax, ay, az, sign)) in views.iter().enumerate() {
            let span = (hi[ax] - lo[ax]).max(hi[ay] - lo[ay]) * 1.08;
            let (cx, cy) = ((lo[ax] + hi[ax]) / 2.0, (lo[ay] + hi[ay]) / 2.0);
            for (mi, (p, idx)) in meshes.iter().enumerate() {
                let mut zb = vec![f32::NEG_INFINITY; cell * cell];
                let to2 = |q: [f32; 3]| {
                    let x = ((q[ax] - cx) / span + 0.5) * cell as f32;
                    // Ters bakışta sağ-sol aynalanır (arkadan bakış).
                    let x = if sign < 0.0 { cell as f32 - x } else { x };
                    let y = (0.5 - (q[ay] - cy) / span) * cell as f32;
                    [x, y, q[az] * sign]
                };
                for t in idx.as_chunks::<3>().0 {
                    let [a, b, c] = t.map(|i| p[i as usize]);
                    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
                    let n = [
                        u[1] * v[2] - u[2] * v[1],
                        u[2] * v[0] - u[0] * v[2],
                        u[0] * v[1] - u[1] * v[0],
                    ];
                    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                    if l < 1e-20 {
                        continue;
                    }
                    // Bakana dönük mü (bakış yönü -az*sign; göze doğru +az*sign).
                    let facing = n[az] * sign / l;
                    let shade = 0.25 + 0.75 * facing.abs();
                    let col: [f32; 3] = if facing >= 0.0 {
                        [235.0, 190.0, 110.0]
                    } else {
                        [90.0, 140.0, 235.0]
                    };
                    let [p0, p1, p2] = [a, b, c].map(to2);
                    let minx = p0[0].min(p1[0]).min(p2[0]).floor().max(0.0) as usize;
                    let maxx = (p0[0].max(p1[0]).max(p2[0]).ceil() as usize).min(cell - 1);
                    let miny = p0[1].min(p1[1]).min(p2[1]).floor().max(0.0) as usize;
                    let maxy = (p0[1].max(p1[1]).max(p2[1]).ceil() as usize).min(cell - 1);
                    let area = (p1[0] - p0[0]) * (p2[1] - p0[1]) - (p2[0] - p0[0]) * (p1[1] - p0[1]);
                    if area.abs() < 1e-9 {
                        continue;
                    }
                    for y in miny..=maxy {
                        for x in minx..=maxx {
                            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                            let w0 = ((p1[0] - fx) * (p2[1] - fy) - (p2[0] - fx) * (p1[1] - fy)) / area;
                            let w1 = ((p2[0] - fx) * (p0[1] - fy) - (p0[0] - fx) * (p2[1] - fy)) / area;
                            let w2 = 1.0 - w0 - w1;
                            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                                continue;
                            }
                            let z = w0 * p0[2] + w1 * p1[2] + w2 * p2[2];
                            let k = y * cell + x;
                            if z > zb[k] {
                                zb[k] = z;
                                let o = ((vi * cell + y) * w + mi * cell + x) * 3;
                                for i in 0..3 {
                                    px[o + i] = (col[i] * shade) as u8;
                                }
                            }
                        }
                    }
                }
            }
        }
        let out = dir.join(format!("muscle-split-work/yan-{fma}.png"));
        let f = fs::File::create(&out).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(f), w as u32, h as u32);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&px).unwrap();
        println!("yazıldı: {}", out.display());
    }

    /// NLM kas bağlantısı: küçük etiket hacmi + yalnız küresel (birim) dönüşüm + birim kemik dönüşümü.
    #[test]
    fn nlm_muscles_are_added_with_own_key() {
        let dir = std::env::temp_dir().join(format!("nlm-bag-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        // Dosya yokken hiçbir şey eklenmez.
        let frames = frames::Frames::new(
            vec![(
                "BH:A".into(),
                icp::Similarity::IDENTITY,
                // Örnekler etiket hacminin yakınında (ham çerçeve: LPS z 1001-1031 mm -> y ~1,0 m).
                (0..20).map(|i| [i as f64 * 0.002, 1.0, -0.015]).collect(),
            )],
            100,
        );
        let (mut nodes, mut systems) = (Vec::new(), BTreeMap::new());
        let got = add_nlm_muscles(&dir, &frames, &mut nodes, &mut systems, None).unwrap();
        assert!(got.is_empty() && nodes.is_empty());
        // 30^3 hacimde r 8 voksel küre, etiket `MALE:FMA1`.
        let n = 30;
        let mut data = vec![0u16; n * n * n];
        for (i, v) in data.iter_mut().enumerate() {
            let (x, y, z) = (i % n, (i / n) % n, i / (n * n));
            let d2 = [x, y, z]
                .iter()
                .map(|c| (*c as f64 - 15.0).powi(2))
                .sum::<f64>();
            if d2 <= 64.0 {
                *v = 1;
            }
        }
        nlm_muscles::Labels {
            w: n,
            h: n,
            nz: n,
            bin: 3,
            n0: 1001,
            keys: vec!["MALE:FMA1".into()],
            data,
        }
        .write(&dir.join("labels.bin"))
        .unwrap();
        nlm::NlmToCt::global_only(icp::Similarity::IDENTITY)
            .write(&dir.join("nlm-ince.json"))
            .unwrap();
        // Şablon: hedef yüzeyin merkezinde 7 mm'lik küre (erkekten uyarlanmış kas yerine).
        let labels = nlm_muscles::Labels::read(&dir.join("labels.bin")).unwrap();
        let map = nlm::NlmToCt::read(&dir.join("nlm-ince.json")).unwrap();
        let surf = &nlm_muscles::surfaces(&labels, &map, &frames, None)[0];
        let c = surf.positions.iter().fold([0f32; 3], |a, p| {
            [0, 1, 2].map(|i| a[i] + p[i] / surf.positions.len() as f32)
        });
        let (sp, si) = ct::surface_nets(
            &(0..20 * 20 * 20)
                .map(|i| {
                    let (x, y, z) = (i % 20, (i / 20) % 20, i / 400);
                    let d = [x, y, z].map(|v| v as f32 - 9.5);
                    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() - 7.0
                })
                .collect::<Vec<f32>>(),
            [20, 20, 20],
        );
        let template = ObjPart {
            file_id: "FMA1".into(),
            positions: sp
                .iter()
                .map(|p| [0, 1, 2].map(|i| c[i] + (p[i] as f32 - 9.5) / 1000.0))
                .collect(),
            indices: si,
            ..Default::default()
        };
        nodes.push(hra::HraNode {
            key: "MALE:FMA1".into(),
            name: "test muscle".into(),
            ontology: Some("FMA1".into()),
            parent: Some("MALE:adapted".into()),
            part: Some(template),
        });
        systems.insert("MALE:FMA1".into(), System::Muscular);
        let got = add_nlm_muscles(&dir, &frames, &mut nodes, &mut systems, None).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        assert!(!systems.contains_key("MALE:FMA1"));
        assert_eq!(got, BTreeSet::from(["FMA1".to_owned()]));
        let m = nodes.iter().find(|n| n.key == "NLM:FMA1").unwrap();
        assert_eq!(m.name, "test muscle");
        assert_eq!(m.parent.as_deref(), Some("NLM:muscles"));
        assert_eq!(systems["NLM:FMA1"], System::Muscular);
        let p = m.part.as_ref().unwrap();
        assert!(is_closed(&p.indices) && p.triangles() > 100);
        // Hacim: r 8 voksel, voksel 0,99 x 0,99 x 1 mm (metre³ -> mm³).
        let v = simplify::volume(&p.positions, &p.indices) * 1e9;
        let exact = 4.0 / 3.0 * std::f64::consts::PI * 512.0 * 0.99 * 0.99;
        assert!((v - exact).abs() / exact < 0.15, "{v} / {exact}");
    }
}
