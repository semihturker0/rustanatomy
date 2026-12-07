//! Erkek (BodyParts3D) kaslarını ve kadında eksik bazı kemik dışı yapıları (kostal kıkırdak, hyoid)
//! kadın iskeletine uyarlar (adım 3b, kullanıcı kararı 7 Ara 2026). Açık lisanslı kadın üst gövde kas
//! verisi yok (docs/veri-kaynaklari.md 3.5); sonuç "yaklaşık"tır (`MALE:` anahtarı, `approx`).
//!
//! 1. Çapa kemikleri: her erkek kemiği (ya da grup) kadındaki karşılığına ölçekli ICP ile oturtulur.
//!    Sıralı: gövde -> her kemik; kol kemiklerinde ana eksen eşlemesiyle ikinci başlangıç denenir.
//! 2. Kas köşeleri en yakın (en çok 3) çapanın dönüşümlerinin ağırlıklı karışımıyla taşınır
//!    (doğrusal "skinning"): iki kemik arasındaki kas (ör. pektoral: göğüs -> humerus) kopmaz.

use crate::arm::{about, pca, rot_between};
use crate::icp::{self, Grid, IcpOptions, IcpResult, Similarity, V3};
use crate::obj::ObjPart;
use crate::vhf::sample;
use anyhow::{bail, Result};

/// Bir çapa: erkek FMA kimlikleri -> kadın düğüm anahtarları; `parent` başlangıç dönüşümünü verir.
pub struct Anchor {
    pub name: String,
    pub male: Vec<String>,
    pub female: Vec<String>,
    pub parent: Option<usize>,
    /// Uzun kemik: ana eksen eşlemesiyle ikinci başlangıç dene.
    pub long: bool,
}

/// Çapa listesi. `male_fma(name)`: erkek kemik adı -> FMA; `has_female(key)`: kadında var mı.
pub fn anchors(male_fma: &dyn Fn(&str) -> Option<String>) -> Result<Vec<Anchor>> {
    let mut out: Vec<Anchor> = Vec::new();
    let m = |names: &[String]| -> Result<Vec<String>> {
        names
            .iter()
            .map(|n| male_fma(n).ok_or_else(|| anyhow::anyhow!("erkek modelde yok: {n}")))
            .collect()
    };
    let ord = [
        "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth",
        "tenth", "eleventh", "twelfth",
    ];
    // 0: gövde kökü (omurga + kaburgalar + pelvis), her şeyin başlangıcı.
    let mut trunk_m = vec!["sacrum".to_owned()];
    let mut trunk_f = vec!["HRA:VH_F_sacrum".to_owned()];
    for (i, o) in ord.iter().enumerate() {
        trunk_m.push(format!("{o} thoracic vertebra"));
        trunk_f.push(format!("BH:VERTEBRA_T{}", i + 1));
    }
    out.push(Anchor {
        name: "gövde".into(),
        male: m(&trunk_m)?,
        female: trunk_f,
        parent: None,
        long: false,
    });
    let push = |out: &mut Vec<Anchor>,
                name: &str,
                male: Vec<String>,
                female: Vec<String>,
                parent: usize,
                long: bool|
     -> Result<usize> {
        out.push(Anchor {
            name: name.into(),
            male: m(&male)?,
            female,
            parent: Some(parent),
            long,
        });
        Ok(out.len() - 1)
    };
    // Omurga
    let mut verts: Vec<(String, String)> = vec![
        ("atlas".into(), "BH:VERTEBRA_C1".into()),
        ("axis".into(), "BH:VERTEBRA_C2".into()),
    ];
    for k in 3..=7 {
        verts.push((
            format!("{} cervical vertebra", ord[k - 1]),
            format!("BH:VERTEBRA_C{k}"),
        ));
    }
    for k in 1..=12 {
        verts.push((
            format!("{} thoracic vertebra", ord[k - 1]),
            format!("BH:VERTEBRA_T{k}"),
        ));
    }
    for k in 1..=5 {
        verts.push((
            format!("{} lumbar vertebra", ord[k - 1]),
            format!("BH:VERTEBRA_L{k}"),
        ));
    }
    for (mn, fk) in verts {
        push(&mut out, &mn, vec![mn.clone()], vec![fk], 0, false)?;
    }
    push(
        &mut out,
        "sacrum",
        vec!["sacrum".into()],
        vec!["HRA:VH_F_sacrum".into()],
        0,
        false,
    )?;
    // Kaburgalar, sternum
    for (side, s, f) in [("left", "LEFT", "L"), ("right", "RIGHT", "R")] {
        for k in 1..=12 {
            let n = format!("{side} {} rib", ord[k - 1]);
            push(
                &mut out,
                &n,
                vec![n.clone()],
                vec![format!("BH:RIB_{k}_{s}")],
                0,
                false,
            )?;
        }
        let hip: Vec<String> = ["ilium", "ischium", "pubis"]
            .iter()
            .map(|b| format!("HRA:VH_F_{b}_compact_bone_{f}"))
            .collect();
        push(
            &mut out,
            &format!("{side} hip bone"),
            vec![format!("{side} hip bone")],
            hip,
            0,
            false,
        )?;
    }
    push(
        &mut out,
        "sternum",
        vec!["body of sternum".into()],
        vec!["BH:STERNUM".into()],
        0,
        false,
    )?;
    // Kafatası
    let skull_m: Vec<String> = [
        "frontal bone",
        "occipital bone",
        "sphenoid bone",
        "ethmoid",
        "vomer",
    ]
    .iter()
    .map(|s| s.to_string())
    .chain(
        [
            "parietal bone",
            "temporal bone",
            "zygomatic bone",
            "maxilla",
            "nasal bone",
        ]
        .iter()
        .flat_map(|b| ["left", "right"].map(|s| format!("{s} {b}"))),
    )
    .collect();
    let skull = push(
        &mut out,
        "kafatası",
        skull_m,
        vec!["BH:SKULL_CRANIAL_MAXILLA".into()],
        0,
        false,
    )?;
    push(
        &mut out,
        "mandibula",
        vec!["mandible".into()],
        vec!["BH:SKULL_MANDIBLE".into()],
        skull,
        false,
    )?;
    // Kollar: omuz kemeri göğüsle, sonra zincir.
    for (side, s) in [("left", "LEFT"), ("right", "RIGHT")] {
        let cl = push(
            &mut out,
            &format!("{side} clavicle"),
            vec![format!("{side} clavicle")],
            vec![format!("BH:CLAVICLE_{s}")],
            0,
            true,
        )?;
        let sc = push(
            &mut out,
            &format!("{side} scapula"),
            vec![format!("{side} scapula")],
            vec![format!("BH:SCAPULA_{s}")],
            cl,
            false,
        )?;
        let hu = push(
            &mut out,
            &format!("{side} humerus"),
            vec![format!("{side} humerus")],
            vec![format!("BH:HUMERUS_{s}")],
            sc,
            true,
        )?;
        let ra = push(
            &mut out,
            &format!("{side} radius"),
            vec![format!("{side} radius")],
            vec![format!("BH:RADIUS_{s}")],
            hu,
            true,
        )?;
        push(
            &mut out,
            &format!("{side} ulna"),
            vec![format!("{side} ulna")],
            vec![format!("BH:ULNA_{s}")],
            hu,
            true,
        )?;
        // El: önce bütün el (başlangıç), sonra her kemik.
        let carpals = [
            ("scaphoid", "SCAPHOID"),
            ("lunate", "LUNATE"),
            ("triquetral", "TRIQUETRUM"),
            ("pisiform", "PISIFORM"),
            ("trapezium", "TRAPEZIUM"),
            ("trapezoid", "TRAPEZOID"),
            ("capitate", "CAPITATE"),
            ("hamate", "HAMATE"),
        ];
        let digits = [
            "thumb",
            "index finger",
            "middle finger",
            "ring finger",
            "little finger",
        ];
        let mut hand_m: Vec<String> = carpals.iter().map(|(m, _)| format!("{side} {m}")).collect();
        let mut hand_f: Vec<String> = carpals.iter().map(|(_, f)| format!("BH:{f}_{s}")).collect();
        for k in 1..=5 {
            hand_m.push(format!("{side} {} metacarpal bone", ord[k - 1]));
            hand_f.push(format!("BH:METACARPAL_{k}_{s}"));
        }
        let hand = push(&mut out, &format!("{side} hand"), hand_m, hand_f, ra, false)?;
        for (m, f) in carpals {
            push(
                &mut out,
                &format!("{side} {m}"),
                vec![format!("{side} {m}")],
                vec![format!("BH:{f}_{s}")],
                hand,
                false,
            )?;
        }
        for k in 1..=5 {
            let n = format!("{side} {} metacarpal bone", ord[k - 1]);
            push(
                &mut out,
                &n,
                vec![n.clone()],
                vec![format!("BH:METACARPAL_{k}_{s}")],
                hand,
                true,
            )?;
            let mut ph: Vec<String> = vec![format!("proximal phalanx of {side} {}", digits[k - 1])];
            if k > 1 {
                ph.push(format!("middle phalanx of {side} {}", digits[k - 1]));
            }
            ph.push(format!("distal phalanx of {side} {}", digits[k - 1]));
            push(
                &mut out,
                &format!("{side} {} phalanges", digits[k - 1]),
                ph,
                vec![format!("BH:PHALANGE_HAND_{k}_{s}")],
                hand,
                true,
            )?;
        }
    }
    Ok(out)
}

/// Çapa dönüşümlerini bulur (erkek -> kadın, ölçekli). `male(fma)`, `female(key)`: parçalar.
pub fn fit_anchors<'a>(
    anchors: &[Anchor],
    male: &dyn Fn(&str) -> Vec<&'a ObjPart>,
    female: &dyn Fn(&str) -> Option<&'a ObjPart>,
) -> Result<Vec<(Similarity, IcpResult)>> {
    let opts = |trim: f64, max_dist: f64| IcpOptions {
        iterations: 150,
        trim,
        with_scale: true,
        max_dist,
        cell: 0.004,
    };
    let mut out: Vec<(Similarity, IcpResult)> = Vec::with_capacity(anchors.len());
    let mut report = Vec::new();
    for a in anchors {
        let mp: Vec<&ObjPart> = a.male.iter().flat_map(|f| male(f)).collect();
        let fp: Vec<&ObjPart> = a
            .female
            .iter()
            .map(|k| female(k).ok_or_else(|| anyhow::anyhow!("kadında yok: {k} ({})", a.name)))
            .collect::<Result<_>>()?;
        if mp.is_empty() {
            bail!("erkek parçası yok: {}", a.name);
        }
        let src = sample(&mp, 6_000);
        let dst = sample(&fp, 40_000);
        let r = match a.parent {
            None => icp::icp(&src, dst, opts(0.2, 0.1)),
            Some(p) => {
                // Ebeveynin dönüşümü + ağırlık merkezlerini çakıştıran öteleme (el gibi uzak düşen gruplar için).
                let mut base = out[p].0;
                let cm = centroid(&src.iter().map(|q| base.apply(*q)).collect::<Vec<_>>());
                let cf = centroid(&dst);
                base.trans = [0, 1, 2].map(|i| base.trans[i] + cf[i] - cm[i]);
                let mut best = icp::icp_from(&src, dst.clone(), opts(0.2, 0.08), base);
                if !best.rms.is_finite() {
                    best.transform = base;
                }
                if a.long {
                    // Ana eksenleri çakıştır (yön: ebeveynin dönüşümüne göre aynı tarafa bakan).
                    let moved: Vec<V3> = src.iter().map(|q| base.apply(*q)).collect();
                    let (cm, am) = pca(&moved);
                    let (cf, af) = pca(&dst);
                    let mut axf = af[0];
                    if axf.iter().zip(am[0]).map(|(a, b)| a * b).sum::<f64>() < 0.0 {
                        axf = axf.map(|x| -x);
                    }
                    let mut init = about(cm, rot_between(am[0], axf)).compose(&base);
                    init.trans = [0, 1, 2].map(|i| init.trans[i] + cf[i] - cm[i]);
                    let alt = icp::icp_from(&src, dst, opts(0.2, 0.08), init);
                    if alt.rms < best.rms {
                        best = alt;
                    }
                }
                best
            }
        };
        report.push(format!("{} {:.1}", a.name, r.rms * 1000.0));
        out.push((r.transform, r));
    }
    let bad: Vec<&String> = report
        .iter()
        .filter(|s| {
            s.rsplit(' ')
                .next()
                .and_then(|x| x.parse::<f64>().ok())
                .is_some_and(|v| v > 4.0)
        })
        .collect();
    println!(
        "uyarlama: {} çapa, rms > 4 mm olanlar: {}",
        anchors.len(),
        if bad.is_empty() {
            "yok".to_owned()
        } else {
            bad.iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        }
    );
    Ok(out)
}

/// Erkek çerçevesindeki çapa noktaları (ağırlık hesabı için), çapa sırasıyla etiketli.
pub struct Skin {
    grid: Grid,
    labels: Vec<usize>,
    transforms: Vec<Similarity>,
}

impl Skin {
    pub fn new<'a>(
        anchors: &[Anchor],
        male: &dyn Fn(&str) -> Vec<&'a ObjPart>,
        transforms: Vec<Similarity>,
    ) -> Skin {
        let mut pts = Vec::new();
        let mut labels = Vec::new();
        for (i, a) in anchors.iter().enumerate() {
            if a.parent.is_none() || a.name.ends_with(" hand") {
                continue; // grup çapaları (gövde, bütün el) ağırlıkta kullanılmaz: tek kemikler var
            }
            let mp: Vec<&ObjPart> = a.male.iter().flat_map(|f| male(f)).collect();
            for q in sample(&mp, 1_500) {
                pts.push(q);
                labels.push(i);
            }
        }
        Skin {
            grid: Grid::new(pts, 0.01),
            labels,
            transforms,
        }
    }

    /// Bir erkek köşesini kadına taşır: en yakın çapadan başlayıp yakın komşu çapalarla karışım.
    /// Ağırlık: 1 / (d² + 1 cm²)², en çok 3 çapa (her çapanın en yakın noktası).
    pub fn map(&self, p: V3) -> V3 {
        let near = self.grid.k_nearest(p, 12, 0.25);
        let mut best: Vec<(usize, f64)> = Vec::new();
        for (i, d2) in near {
            let l = self.labels[i];
            match best.iter_mut().find(|(b, _)| *b == l) {
                Some(e) => e.1 = e.1.min(d2),
                None => best.push((l, d2)),
            }
        }
        best.sort_by(|a, b| a.1.total_cmp(&b.1));
        best.truncate(3);
        if best.is_empty() {
            return self.transforms[0].apply(p);
        }
        let mut acc = [0.0; 3];
        let mut wsum = 0.0;
        for (l, d2) in best {
            let w = 1.0 / (d2 + 1e-4).powi(2);
            let q = self.transforms[l].apply(p);
            for i in 0..3 {
                acc[i] += w * q[i];
            }
            wsum += w;
        }
        acc.map(|x| x / wsum)
    }
}

/// VHF'de gerçeği olan (alt ekstremite ve kalça) ya da ayak/bacak kasları: erkekten alınmaz.
pub fn is_lower_limb(name: &str) -> bool {
    const KEYS: &[&str] = &[
        "gluteus",
        "iliacus",
        "psoas",
        "piriformis",
        "obturator",
        "gemellus",
        "quadratus femoris",
        "pectineus",
        "adductor brevis",
        "adductor longus",
        "adductor magnus",
        "adductor minimus",
        "gracilis",
        "sartorius",
        "tensor fasciae latae",
        "iliotibial",
        "rectus femoris",
        "vastus",
        "biceps femoris",
        "semitendinosus",
        "semimembranosus",
        "gastrocnemius",
        "soleus",
        "plantaris",
        "popliteus",
        "tibialis",
        "fibularis",
        "peroneus",
        "extensor digitorum longus",
        "extensor hallucis",
        "flexor digitorum longus",
        "flexor hallucis",
        "flexor digitorum brevis",
        "flexor accessorius",
        "abductor hallucis",
        "adductor hallucis",
        "of left foot",
        "of right foot",
        "calcaneal tendon",
        "extensor digitorum brevis",
        "quadratus plantae",
        "toe",
    ];
    let n = name.to_lowercase();
    KEYS.iter().any(|k| n.contains(k))
}

/// Bir parçanın köşelerini `skin` ile taşır (yeni parça).
pub fn transfer(skin: &Skin, part: &ObjPart) -> ObjPart {
    let positions = part
        .positions
        .iter()
        .map(|p| skin.map(p.map(f64::from)).map(|x| x as f32))
        .collect();
    ObjPart {
        positions,
        indices: part.indices.clone(),
        ..Default::default()
    }
}

fn centroid(p: &[V3]) -> V3 {
    let n = p.len().max(1) as f64;
    p.iter()
        .fold([0.0; 3], |s, q| [0, 1, 2].map(|i| s[i] + q[i] / n))
}
