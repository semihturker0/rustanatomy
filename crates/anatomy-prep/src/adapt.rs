//! Erkek (BodyParts3D) kaslarını ve kadında eksik bazı kemik dışı yapıları (kostal kıkırdak, hyoid)
//! kadın iskeletine uyarlar (adım 3b, kullanıcı kararı 7 Ara 2026). Açık lisanslı kadın üst gövde kas
//! verisi yok (docs/veri-kaynaklari.md 3.5); sonuç "yaklaşık"tır (`MALE:` anahtarı, `approx`).
//!
//! 1. Çapa kemikleri: her erkek kemiği (ya da grup) kadındaki karşılığına ölçekli ICP ile oturtulur.
//!    Sıralı: gövde -> her kemik; kol kemiklerinde ana eksen eşlemesiyle ikinci başlangıç denenir.
//! 2. Kas köşeleri en yakın (en çok 3) çapanın dönüşümlerinin ağırlıklı karışımıyla taşınır
//!    (doğrusal "skinning"): iki kemik arasındaki kas (ör. pektoral: göğüs -> humerus) kopmaz.

use crate::arm::{about, pca, rot_axis, rot_between};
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
    /// BT görüş alanı dışı dolgu parçası (`main.rs`, `*_outside_ct_*`): varsa hedefe eklenir. Yoksa kadının
    /// kesik kemiğine oturtulan erkek kemiği kayar ya da küçülür (sağ ulna 151 mm, 14 Ara 2026).
    pub fill: Option<String>,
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
        fill: None,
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
            fill: None,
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
        // BoneHub sternumu manubrium ve ksifoidi de içerir (22 Ara 2026: önceden yalnız gövde eşleniyordu).
        vec!["manubrium".into(), "body of sternum".into(), "xiphoid process".into()],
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
        let ul = push(
            &mut out,
            &format!("{side} ulna"),
            vec![format!("{side} ulna")],
            vec![format!("BH:ULNA_{s}")],
            hu,
            true,
        )?;
        out[hu].fill = Some(format!("DONOR:humerus_outside_ct_{s}"));
        out[ra].fill = Some(format!("MALE:radius_outside_ct_{s}"));
        out[ul].fill = Some(format!("MALE:ulna_outside_ct_{s}"));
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
    // Bacak ve ayak (23 Ara 2026): aktarımda bacak/ayak kemikleri çapa değildi, alan oralarda kısıtsızdı. Kadında uyluk, kaval,
    // fibula, diz kapağı VHF'den; ayak kemikleri BoneHub'dan. Erkek ayak kasları (VHF'de olmayan) bunlarla taşınır.
    for (side, s, vs) in [("left", "LEFT", "Left"), ("right", "RIGHT", "Right")] {
        let hip = out
            .iter()
            .position(|a| a.name == format!("{side} hip bone"))
            .ok_or_else(|| anyhow::anyhow!("çapa yok: {side} hip bone"))?;
        let fe = push(&mut out, &format!("{side} femur"), vec![format!("{side} femur")], vec![format!("VHF:{vs}_Bone_Femur")], hip, true)?;
        push(&mut out, &format!("{side} patella"), vec![format!("{side} patella")], vec![format!("VHF:{vs}_Bone_Patella")], fe, false)?;
        let ti = push(&mut out, &format!("{side} tibia"), vec![format!("{side} tibia")], vec![format!("VHF:{vs}_Bone_Tibia")], fe, true)?;
        push(&mut out, &format!("{side} fibula"), vec![format!("{side} fibula")], vec![format!("VHF:{vs}_Bone_Fibula")], ti, true)?;
        let tarsal = [
            (format!("{side} talus"), "TALUS"),
            (format!("{side} calcaneus"), "CALCANEUS"),
            (format!("navicular bone of {side} foot"), "NAVICULAR"),
            (format!("{side} cuboid bone"), "CUBOID"),
            (format!("{side} medial cuneiform bone"), "MEDIAL_CUNEIFORM"),
            (format!("{side} intermediate cuneiform bone"), "INTERMEDIATE_CUNEIFORM"),
            (format!("{side} lateral cuneiform bone"), "LATERAL_CUNEIFORM"),
        ];
        let mut foot_m: Vec<String> = tarsal.iter().map(|(m, _)| m.clone()).collect();
        let mut foot_f: Vec<String> = tarsal.iter().map(|(_, f)| format!("BH:{f}_{s}")).collect();
        for k in 1..=5 {
            foot_m.push(format!("{side} {} metatarsal bone", ord[k - 1]));
            foot_f.push(format!("BH:METATARSAL_{k}_{s}"));
        }
        let foot = push(&mut out, &format!("{side} foot"), foot_m, foot_f, ti, false)?;
        for (m, f) in &tarsal {
            push(&mut out, m, vec![m.clone()], vec![format!("BH:{f}_{s}")], foot, false)?;
        }
        let toes = ["big", "second", "third", "fourth", "little"];
        for k in 1..=5 {
            let n = format!("{side} {} metatarsal bone", ord[k - 1]);
            push(&mut out, &n, vec![n.clone()], vec![format!("BH:METATARSAL_{k}_{s}")], foot, true)?;
            // Erkek modelde olmayan parmak kemiği atlanır (en az biri olmalı).
            let ph: Vec<String> = ["proximal", "middle", "distal"]
                .iter()
                .map(|p| format!("{p} phalanx of {side} {} toe", toes[k - 1]))
                .filter(|n| male_fma(n).is_some())
                .collect();
            if ph.is_empty() {
                bail!("erkek modelde {side} {} toe kemiği yok", toes[k - 1]);
            }
            push(&mut out, &format!("{side} {} toe phalanges", toes[k - 1]), ph, vec![format!("BH:PHALANGE_FOOT_{k}_{s}")], foot, true)?;
        }
    }
    Ok(out)
}

/// VHF bacak setinde karşılığı olmayan alt ekstremite kasları (23 Ara 2026): ayak içi kasları, ayak sırtı kısa kasları, fibularis
/// brevis/tertius. Bunlar erkekten taşınır; VHF'de olanlar (`is_lower_limb` ve VHF listesi) atlanmaya devam eder.
pub fn vhf_eksik(name: &str) -> bool {
    const KEYS: &[&str] = &[
        "foot",
        " toe",
        "hallucis brevis",
        "digitorum brevis",
        "quadratus plantae",
        "abductor hallucis",
        "adductor hallucis",
        "fibularis brevis",
        "fibularis tertius",
        "lumbrical",
        "plantar inteross",
        "dorsal inteross",
    ];
    let n = name.to_lowercase();
    KEYS.iter().any(|k| n.contains(k))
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
    let (mut gated, mut far, mut scales, mut rolled) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let fills: Vec<&str> = anchors.iter().filter_map(|a| a.fill.as_deref()).collect();
    let missing: Vec<&str> = fills.iter().copied().filter(|k| female(k).is_none()).collect();
    println!(
        "uyarlama: görüş alanı dışı dolgu {}/{} çapada hedefe eklendi{}",
        fills.len() - missing.len(),
        fills.len(),
        if missing.is_empty() { String::new() } else { format!(" (yok: {})", missing.join(", ")) }
    );
    for a in anchors {
        let mp: Vec<&ObjPart> = a.male.iter().flat_map(|f| male(f)).collect();
        let fp: Vec<&ObjPart> = a
            .female
            .iter()
            .map(|k| female(k).ok_or_else(|| anyhow::anyhow!("kadında yok: {k} ({})", a.name)))
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .chain(a.fill.as_deref().and_then(female))
            .collect();
        if mp.is_empty() {
            bail!("erkek parçası yok: {}", a.name);
        }
        let src = sample(&mp, 6_000);
        let dst = sample(&fp, 40_000);
        let r = match a.parent {
            None => icp::icp(&src, dst.clone(), opts(0.2, 0.1)),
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
                    let alt = icp::icp_from(&src, dst.clone(), opts(0.2, 0.08), init);
                    if alt.rms < best.rms {
                        best = alt;
                    }
                }
                best
            }
        };
        let mut r = r;
        if a.parent.is_some() {
            // Ölçek kapısı: serbest ölçek kemiği küçültüp kadın kemiğinin bir parçasına sokabilir (tek yönlü rms bunu
            // ödüllendirir). Gövdenin ölçeğinden fazla saparsa ölçek aralıkta taranır: her değerde ölçek sabit
            // oturtulur, iki yönlü uzaklığı en küçük olan seçilir (sınıra sabitlemek kemiği şaft boyunca
            // kaydırıyordu: sağ ulna, 14 Ara 2026).
            let s_ref = out[0].0.scale;
            let (lo, hi) = (s_ref * (1.0 - SCALE_GATE), s_ref * (1.0 + SCALE_GATE));
            let s = r.transform.scale;
            if !(lo..=hi).contains(&s) {
                let free_c = centroid(&src.iter().map(|q| r.transform.apply(*q)).collect::<Vec<_>>());
                let cf = centroid(&dst);
                // Uzun kemikte üçüncü başlangıç: proksimal uçlar (ebeveyne yakın uç) çakışık.
                let parent_tip = if a.long {
                    let p = a.parent.expect("ebeveyn");
                    let pm: Vec<&ObjPart> = anchors[p].male.iter().flat_map(|f| male(f)).collect();
                    let cm = centroid(&sample(&pm, 2_000));
                    Some((cm, out[p].0.apply(cm)))
                } else {
                    None
                };
                let mut best: Option<(f64, IcpResult)> = None;
                for (k, start) in (0..SCALE_STEPS).flat_map(|k| (0..3).map(move |st| (k, st))) {
                    let c = lo + (hi - lo) * k as f64 / (SCALE_STEPS - 1) as f64;
                    let init = match (start, parent_tip) {
                        (2, Some((pm, pf))) => tip_aligned(&src, &dst, &r.transform, pm, pf, c),
                        (2, None) => continue,
                        _ => {
                            let target = if start == 0 { cf } else { free_c };
                            let mut init = Similarity {
                                scale: c,
                                ..r.transform
                            };
                            let cm = centroid(&src.iter().map(|q| init.apply(*q)).collect::<Vec<_>>());
                            init.trans = [0, 1, 2].map(|i| init.trans[i] + target[i] - cm[i]);
                            init
                        }
                    };
                    let fixed = icp_fixed_scale(&src, dst.clone(), opts(0.2, 0.08), init);
                    let (m2f, f2m) = two_way(&src, &dst, &fixed.transform);
                    if best.as_ref().is_none_or(|b| m2f + f2m < b.0) {
                        best = Some((m2f + f2m, fixed));
                    }
                }
                let (_, fixed) = best.expect("en az bir deneme");
                gated.push(format!("{} {:.2}->{:.2}", a.name, s / s_ref, fixed.transform.scale / s_ref));
                r = fixed;
            }
        }
        if a.long && a.parent.is_some() {
            // Dönme taraması: uzun kemiğin şaftı silindire yakın; ICP kendi ekseni etrafında yanlış bir yerel en iyiye
            // takılabiliyor (kadının humerusu omuzda döndürülünce sol humerus -30°, sol radius +150° daha iyiydi,
            // 14 Ara 2026). 30° adımla döndürüp ölçeği sabit oturt, iki yönlü uzaklığı en küçük olanı al.
            let moved: Vec<V3> = src.iter().map(|q| r.transform.apply(*q)).collect();
            let (cm, am) = pca(&moved);
            let (m0, f0) = two_way(&src, &dst, &r.transform);
            let mut best: (f64, Option<IcpResult>, i32) = (m0 + f0, None, 0);
            for k in 1..12 {
                let deg = 30 * k;
                let init = about(cm, rot_axis(am[0], (deg as f64).to_radians())).compose(&r.transform);
                let cand = icp_fixed_scale(&src, dst.clone(), opts(0.2, 0.08), init);
                let (m2f, f2m) = two_way(&src, &dst, &cand.transform);
                if m2f + f2m < best.0 - 2e-4 {
                    best = (m2f + f2m, Some(cand), deg);
                }
            }
            if let (cost, Some(cand), deg) = best {
                rolled.push(format!("{} {deg}° ({:.1}->{:.1} mm)", a.name, (m0 + f0) * 1000.0, cost * 1000.0));
                r = cand;
            }
        }
        let (m2f, f2m) = two_way(&src, &dst, &r.transform);
        if f2m > 0.006 {
            far.push(format!("{} {:.1}/{:.1}", a.name, m2f * 1000.0, f2m * 1000.0));
        }
        scales.push(r.transform.scale / out.first().map_or(r.transform.scale, |x| x.0.scale));
        report.push(format!("{} {:.1}", a.name, r.rms * 1000.0));
        out.push((r.transform, r));
    }
    scales.sort_by(f64::total_cmp);
    println!(
        "uyarlama: ölçek kapısı (gövdeye göre ±{:.0}%, {SCALE_STEPS} değer taranır): {} kemik yeniden oturtuldu{}; ölçek oranı min {:.2} ortanca {:.2} maks {:.2}",
        SCALE_GATE * 100.0,
        gated.len(),
        if gated.is_empty() { String::new() } else { format!(": {}", gated.join(", ")) },
        scales[0],
        scales[scales.len() / 2],
        scales[scales.len() - 1]
    );
    println!(
        "uyarlama: dönme taraması (uzun kemik, 30° adım; 0,2 mm'den iyiyse): {}",
        if rolled.is_empty() { "değişen yok".to_owned() } else { rolled.join(", ") }
    );
    println!(
        "uyarlama: kadından erkeğe ortalama > 6 mm olanlar (erkek->kadın/kadın->erkek mm): {}",
        if far.is_empty() { "yok".to_owned() } else { far.join(", ") }
    );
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

/// Çapa ölçeğinin gövde ölçeğinden en fazla bağıl sapması.
pub const SCALE_GATE: f64 = 0.15;
/// Kapıya takılan çapada taranan ölçek sayısı (aralığın iki ucu dahil, eşit aralıklı).
const SCALE_STEPS: usize = 7;

/// Ölçeği `init.scale`'de sabit tutan ICP: kaynak önceden ölçeklenir, ölçeksiz oturtulur, sonra birleştirilir.
pub(crate) fn icp_fixed_scale(src: &[V3], dst: Vec<V3>, o: IcpOptions, init: Similarity) -> IcpResult {
    let pre = Similarity {
        scale: init.scale,
        ..Similarity::IDENTITY
    };
    let scaled: Vec<V3> = src.iter().map(|p| pre.apply(*p)).collect();
    let mut r = icp::icp_from(
        &scaled,
        dst,
        IcpOptions {
            with_scale: false,
            ..o
        },
        Similarity { scale: 1.0, ..init },
    );
    r.transform = r.transform.compose(&pre);
    r
}

/// Uzun kemik için başlangıç: erkeğin proksimal ucu (erkek ebeveyn merkezi `parent_m`'ye yakın uç, son 15 mm)
/// kadının proksimal ucuna (taşınmış ebeveyn merkezi `parent_f`'ye yakın uç), erkeğin ekseni (şu anki
/// dönmeyle) kadının eksenine çakıştırılır; ölçek `scale`. Kesik kemikte merkez ya da serbest başlangıç erkek
/// kemiği kesik parçaya sokup dolguyu dışarıda bırakıyordu (sağ ulna, 14 Ara 2026).
fn tip_aligned(src: &[V3], dst: &[V3], cur: &Similarity, parent_m: V3, parent_f: V3, scale: f64) -> Similarity {
    let dotv = |a: V3, b: V3| (0..3).map(|i| a[i] * b[i]).sum::<f64>();
    let toward = |pts: &[V3], target: V3| {
        let (c, ax) = pca(pts);
        let a = ax[0];
        let a = if dotv(a, [0, 1, 2].map(|i| target[i] - c[i])) < 0.0 { a.map(|x| -x) } else { a };
        let t: Vec<f64> = pts.iter().map(|p| dotv([0, 1, 2].map(|i| p[i] - c[i]), a)).collect();
        let top = t.iter().cloned().fold(f64::MIN, f64::max);
        let tip: Vec<V3> = pts.iter().zip(&t).filter(|(_, x)| **x > top - 0.015).map(|(p, _)| *p).collect();
        (a, centroid(&tip))
    };
    let (am, tip_m) = toward(src, parent_m);
    let (af, tip_f) = toward(dst, parent_f);
    let r = cur.rot;
    let moved = [0, 1, 2].map(|i| dotv(r[i], am));
    let fix = rot_between(moved, af);
    let mut rot = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            rot[i][j] = (0..3).map(|k| fix[i][k] * r[k][j]).sum();
        }
    }
    let mut t = Similarity { scale, rot, trans: [0.0; 3] };
    let q = t.apply(tip_m);
    t.trans = [0, 1, 2].map(|i| tip_f[i] - q[i]);
    t
}

/// İki yönlü ortalama uzaklık (metre): (taşınmış erkek -> kadın, kadın -> taşınmış erkek). 5 cm'de kırpılır.
pub(crate) fn two_way(src: &[V3], dst: &[V3], t: &Similarity) -> (f64, f64) {
    const CAP: f64 = 0.05;
    let mean = |from: &[V3], to: &[V3]| {
        let grid = Grid::new(to.to_vec(), 0.008);
        let step = (from.len() / 4_000).max(1);
        let ds: Vec<f64> = from
            .iter()
            .step_by(step)
            .map(|p| grid.nearest(*p, CAP).map_or(CAP, |(_, d)| d.sqrt()))
            .collect();
        ds.iter().sum::<f64>() / ds.len().max(1) as f64
    };
    let moved: Vec<V3> = src.iter().map(|q| t.apply(*q)).collect();
    (mean(&moved, dst), mean(dst, &moved))
}

/// Erkek çerçevesindeki çapa noktaları (ağırlık hesabı için), çapa sırasıyla etiketli.
pub struct Skin {
    grid: Grid,
    labels: Vec<usize>,
    transforms: Vec<Similarity>,
    /// Çift kuaterniyonlu harmanlama (varsayılan, 14 Ara 2026: binme %19,0 -> %18,2); `ADAPT_DQS=0` doğrusal.
    pub dual: bool,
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
            dual: std::env::var("ADAPT_DQS").map_or(true, |v| v != "0"),
        }
    }

    /// İki çapanın dönmeleri arasındaki açı (derece); çapa adıyla.
    pub fn relative_angle(&self, a: usize, b: usize) -> f64 {
        let (ra, rb) = (&self.transforms[a].rot, &self.transforms[b].rot);
        // iz(Ra^T Rb) = Σ_ij Ra[i][j] Rb[i][j]
        let tr: f64 = (0..3).flat_map(|i| (0..3).map(move |j| (i, j))).map(|(i, j)| ra[i][j] * rb[i][j]).sum();
        ((tr - 1.0) / 2.0).clamp(-1.0, 1.0).acos().to_degrees()
    }

    /// Bir erkek köşesini kadına taşır: en yakın çapadan başlayıp yakın komşu çapalarla karışım.
    /// Ağırlık: 1 / (d² + 1 cm²)², en çok 3 çapa (her çapanın en yakın noktası). İkincisi: en büyük ağırlıklı çapa
    /// (yerel dönüşüm ölçüsü için).
    fn map_dominant(&self, p: V3) -> (V3, usize) {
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
            return (self.transforms[0].apply(p), 0);
        }
        let dominant = best[0].0;
        if self.dual {
            let ws: Vec<(usize, f64)> = best.iter().map(|(l, d2)| (*l, 1.0 / (d2 + 1e-4).powi(2))).collect();
            return (dq_blend(&self.transforms, &ws, p), dominant);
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
        (acc.map(|x| x / wsum), dominant)
    }
}

type Quat = [f64; 4];

fn qmul(a: Quat, b: Quat) -> Quat {
    [
        a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3],
        a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2],
        a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1],
        a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0],
    ]
}

fn qconj(a: Quat) -> Quat {
    [a[0], -a[1], -a[2], -a[3]]
}

fn qrotate(q: Quat, v: V3) -> V3 {
    let r = qmul(qmul(q, [0.0, v[0], v[1], v[2]]), qconj(q));
    [r[1], r[2], r[3]]
}

fn quat_from_rot(r: &[[f64; 3]; 3]) -> Quat {
    let t = r[0][0] + r[1][1] + r[2][2];
    let q = if t > 0.0 {
        let s = (t + 1.0).sqrt() * 2.0;
        [0.25 * s, (r[2][1] - r[1][2]) / s, (r[0][2] - r[2][0]) / s, (r[1][0] - r[0][1]) / s]
    } else if r[0][0] > r[1][1] && r[0][0] > r[2][2] {
        let s = (1.0 + r[0][0] - r[1][1] - r[2][2]).sqrt() * 2.0;
        [(r[2][1] - r[1][2]) / s, 0.25 * s, (r[0][1] + r[1][0]) / s, (r[0][2] + r[2][0]) / s]
    } else if r[1][1] > r[2][2] {
        let s = (1.0 + r[1][1] - r[0][0] - r[2][2]).sqrt() * 2.0;
        [(r[0][2] - r[2][0]) / s, (r[0][1] + r[1][0]) / s, 0.25 * s, (r[1][2] + r[2][1]) / s]
    } else {
        let s = (1.0 + r[2][2] - r[0][0] - r[1][1]).sqrt() * 2.0;
        [(r[1][0] - r[0][1]) / s, (r[0][2] + r[2][0]) / s, (r[1][2] + r[2][1]) / s, 0.25 * s]
    };
    let n = q.iter().map(|x| x * x).sum::<f64>().sqrt();
    q.map(|x| x / n)
}

/// Çift kuaterniyonlu harmanlama (Kavan 2008), ölçekli dönüşümler için: ölçek ağırlıklı ortalamayla önden
/// uygulanır; her çapanın ölçek farkı (s - s̄) R p ötelemesine katılır, böylece tek çapada sonuç dönüşümün
/// kendisi. Doğrusal harmanlamanın aksine büyük dönme farkında hacmi çökertmez.
pub(crate) fn dq_blend(transforms: &[Similarity], ws: &[(usize, f64)], p: V3) -> V3 {
    let wsum: f64 = ws.iter().map(|x| x.1).sum();
    let sbar: f64 = ws.iter().map(|(l, w)| w * transforms[*l].scale).sum::<f64>() / wsum;
    let x = p.map(|v| v * sbar);
    let (mut br, mut bd) = ([0.0; 4], [0.0; 4]);
    let mut first: Option<Quat> = None;
    for &(l, w) in ws {
        let s = &transforms[l];
        let mut qr = quat_from_rot(&s.rot);
        let ds = s.scale - sbar;
        let extra = [0, 1, 2].map(|i| (0..3).map(|j| s.rot[i][j] * ds * p[j]).sum::<f64>());
        let t = [0, 1, 2].map(|i| s.trans[i] + extra[i]);
        // Aynı yarım küre: q ile -q aynı dönme, toplamda birbirini silmesin.
        if let Some(f) = first {
            if (0..4).map(|i| f[i] * qr[i]).sum::<f64>() < 0.0 {
                qr = qr.map(|v| -v);
            }
        } else {
            first = Some(qr);
        }
        let qd = qmul([0.0, t[0], t[1], t[2]], qr).map(|v| 0.5 * v);
        for i in 0..4 {
            br[i] += w * qr[i];
            bd[i] += w * qd[i];
        }
    }
    let n = br.iter().map(|v| v * v).sum::<f64>().sqrt();
    let (br, bd) = (br.map(|v| v / n), bd.map(|v| v / n));
    let t = qmul(bd, qconj(br)).map(|v| 2.0 * v);
    let r = qrotate(br, x);
    [r[0] + t[1], r[1] + t[2], r[2] + t[3]]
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
/// Kayma alanı yumuşatma turu (13 Ara 2026). Komşu köşeler farklı çapa kümelerine düşünce (omuzda klavikula /
/// skapula / humerus) kayma aniden değişiyor, kas katlanıyor ve uçta testere dişi gibi yırtılıyordu (trapez). Kayma
/// (kadın - erkek konumu) kas ağı üzerinde komşu ortalamasıyla yumuşatılıp özgün erkek ağına eklenir: kasın kendi
/// pürüzsüz biçimi kalır, taşınma yumuşar. `ADAPT_SMOOTH` ortam değişkeni denemede bunu değiştirir.
pub const SMOOTH_ITERS: usize = 20;

pub fn smooth_iters() -> usize {
    std::env::var("ADAPT_SMOOTH")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(SMOOTH_ITERS)
}

/// Taşımanın bozduğu üçgenler, özgün erkek ağına göre (%).
#[derive(Debug, Default, Clone, Copy)]
pub struct TransferReport {
    /// Yönü, baskın çapanın döndürmesiyle beklenen yöne ters dönen üçgenler (katlanma).
    pub flipped_pct: f64,
    /// En uzun kenarı, baskın çapanın ölçeğiyle beklenenin 3 katından uzun olan üçgenler (yırtılma).
    pub stretched_pct: f64,
}

/// Aynı konumdaki köşeler (parça dikişleri) tek köşe sayılır: yumuşatma dikişte yarık açmasın.
fn welded(pos: &[[f32; 3]]) -> (Vec<usize>, usize) {
    let mut ids = std::collections::HashMap::new();
    let canon = pos
        .iter()
        .map(|p| {
            let n = ids.len();
            *ids.entry(p.map(f32::to_bits)).or_insert(n)
        })
        .collect();
    (canon, ids.len())
}

pub fn transfer_smoothed(skin: &Skin, part: &ObjPart, iters: usize) -> (ObjPart, TransferReport) {
    let orig: Vec<V3> = part.positions.iter().map(|p| p.map(f64::from)).collect();
    let mapped: Vec<(V3, usize)> = orig.iter().map(|p| skin.map_dominant(*p)).collect();
    let (canon, n) = welded(&part.positions);
    let mut disp = vec![[0.0; 3]; n];
    for (v, (q, _)) in mapped.iter().enumerate() {
        disp[canon[v]] = [0, 1, 2].map(|i| q[i] - orig[v][i]);
    }
    let mut nb: Vec<Vec<usize>> = vec![Vec::new(); n];
    for t in part.indices.as_chunks::<3>().0 {
        let c = t.map(|i| canon[i as usize]);
        for (a, b) in [(c[0], c[1]), (c[1], c[2]), (c[2], c[0])] {
            if a != b && !nb[a].contains(&b) {
                nb[a].push(b);
                nb[b].push(a);
            }
        }
    }
    for _ in 0..iters {
        let prev = disp.clone();
        for v in 0..n {
            let mut s = prev[v];
            for &u in &nb[v] {
                for i in 0..3 {
                    s[i] += prev[u][i];
                }
            }
            let k = nb[v].len() as f64 + 1.0;
            disp[v] = s.map(|x| x / k);
        }
    }
    let new: Vec<V3> = orig
        .iter()
        .enumerate()
        .map(|(v, p)| [0, 1, 2].map(|i| p[i] + disp[canon[v]][i]))
        .collect();
    let report = transfer_report(skin, &orig, &new, &mapped, &part.indices);
    let positions = new.iter().map(|p| p.map(|x| x as f32)).collect();
    (
        ObjPart {
            positions,
            indices: part.indices.clone(),
            ..Default::default()
        },
        report,
    )
}

fn transfer_report(
    skin: &Skin,
    orig: &[V3],
    new: &[V3],
    mapped: &[(V3, usize)],
    indices: &[u32],
) -> TransferReport {
    let sub = |a: V3, b: V3| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let cross = |u: V3, v: V3| {
        [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ]
    };
    let dot = |a: V3, b: V3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let longest = |p: &[V3], t: [usize; 3]| {
        [(0, 1), (1, 2), (2, 0)]
            .iter()
            .map(|&(i, j)| dot(sub(p[t[i]], p[t[j]]), sub(p[t[i]], p[t[j]])).sqrt())
            .fold(0.0, f64::max)
    };
    let (mut n, mut flipped, mut stretched) = (0usize, 0usize, 0usize);
    for t in indices.as_chunks::<3>().0 {
        let t = t.map(|i| i as usize);
        let no = cross(sub(orig[t[1]], orig[t[0]]), sub(orig[t[2]], orig[t[0]]));
        let nn = cross(sub(new[t[1]], new[t[0]]), sub(new[t[2]], new[t[0]]));
        if dot(no, no) < 1e-24 || dot(nn, nn) < 1e-24 {
            continue;
        }
        n += 1;
        let s = &skin.transforms[mapped[t[0]].1];
        let expect = [0, 1, 2].map(|i| dot(s.rot[i], no));
        flipped += usize::from(dot(expect, nn) < 0.0);
        stretched += usize::from(longest(new, t) > 3.0 * s.scale * longest(orig, t));
    }
    let pct = |k: usize| 100.0 * k as f64 / n.max(1) as f64;
    TransferReport {
        flipped_pct: pct(flipped),
        stretched_pct: pct(stretched),
    }
}

fn centroid(p: &[V3]) -> V3 {
    let n = p.len().max(1) as f64;
    p.iter()
        .fold([0.0; 3], |s, q| [0, 1, 2].map(|i| s[i] + q[i] / n))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Çift kuaterniyon: tek çapada (ya da aynı dönüşümlü iki çapada) sonuç dönüşümün kendisi; 180°'ye yakın
    /// dönme farkında doğrusal harmanlama noktayı eksene çökertir, çift kuaterniyon yarıçapı korur.
    #[test]
    fn dual_quaternion_blend() {
        let rz = |a: f64| [[a.cos(), -a.sin(), 0.0], [a.sin(), a.cos(), 0.0], [0.0, 0.0, 1.0]];
        let t = Similarity { scale: 0.9, rot: rz(0.7), trans: [0.1, -0.2, 0.3] };
        let p = [0.3, 0.5, -0.2];
        let one = dq_blend(&[t], &[(0, 1.0)], p);
        let two = dq_blend(&[t, t], &[(0, 0.3), (1, 0.7)], p);
        for q in [one, two] {
            assert!(icp::dist2(q, t.apply(p)).sqrt() < 1e-9, "{q:?}");
        }
        let a = Similarity { rot: rz(-1.4), ..Similarity::IDENTITY };
        let b = Similarity { rot: rz(1.4), ..Similarity::IDENTITY };
        let p = [0.1, 0.0, 0.0];
        let q = dq_blend(&[a, b], &[(0, 1.0), (1, 1.0)], p);
        let lin = [0, 1, 2].map(|i| (a.apply(p)[i] + b.apply(p)[i]) / 2.0);
        let r = |v: V3| v[0].hypot(v[1]);
        assert!((r(q) - 0.1).abs() < 1e-9 && r(lin) < 0.02, "{q:?} {lin:?}");
    }

    /// İki çapa: x < 0 kendinde kalır, x > 0 90° döner. Sınırdaki ince şerit ham taşımada yırtılır; yumuşatılmış
    /// taşımada bozuk üçgen azalır.
    #[test]
    fn smoothing_reduces_tearing() {
        let rot90 = Similarity {
            scale: 1.0,
            rot: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            trans: [0.0; 3],
        };
        let mut pts = Vec::new();
        let mut labels = Vec::new();
        for i in 0..40 {
            let y = i as f64 * 0.005 - 0.1;
            pts.push([-0.05, y, 0.0]);
            labels.push(0);
            pts.push([0.05, y, 0.0]);
            labels.push(1);
        }
        let skin = Skin {
            grid: Grid::new(pts, 0.01),
            labels,
            transforms: vec![Similarity::IDENTITY, rot90],
            dual: false,
        };
        // Şerit: x -0,04..0,04 m, y 0..0,01, 2 mm ızgara.
        let (nx, ny) = (41usize, 6usize);
        let mut positions = Vec::new();
        for j in 0..ny {
            for i in 0..nx {
                positions.push([-0.04 + i as f32 * 0.002, j as f32 * 0.002, 0.0]);
            }
        }
        let mut indices = Vec::new();
        for j in 0..ny - 1 {
            for i in 0..nx - 1 {
                let a = (j * nx + i) as u32;
                let (b, c, d) = (a + 1, a + nx as u32, a + nx as u32 + 1);
                indices.extend([a, b, c, b, d, c]);
            }
        }
        let part = ObjPart {
            positions,
            indices,
            ..Default::default()
        };
        let (_, raw) = transfer_smoothed(&skin, &part, 0);
        let (_, smooth) = transfer_smoothed(&skin, &part, 20);
        assert!(raw.stretched_pct + raw.flipped_pct > 0.0, "ham {raw:?}");
        assert!(
            smooth.stretched_pct + smooth.flipped_pct < raw.stretched_pct + raw.flipped_pct,
            "ham {raw:?} yumuşak {smooth:?}"
        );
    }

    #[test]
    fn welded_joins_seams() {
        let (c, n) = welded(&[[0.0; 3], [1.0, 0.0, 0.0], [0.0; 3]]);
        assert_eq!(n, 2);
        assert_eq!(c[0], c[2]);
    }
}

/// Kiriş (23 Ara 2026, kullanıcı: "kirişleri erkekten al"): VHF'nin uzun bacak kasları ayak bileğinde bitiyor, parmaklara kiriş yok.
/// Erkek kası (taşınmış) VHF kasının alt ucunun biraz üstünden kesilir, alt parçası "tendon of ..." olarak eklenir; kesik uç VHF kas
/// karnının içinde kalır. Döner: VHF kas adı (`VHF:<Yan>_Muscle_<ad>`).
pub fn kiris_vhf(name: &str) -> Option<&'static str> {
    let n = name.strip_prefix("left ").or_else(|| name.strip_prefix("right "))?;
    Some(match n {
        "tibialis anterior" => "TibialisAnterior",
        "tibialis posterior" => "TibialisPosterior",
        "extensor digitorum longus" => "ExtensorDigitorumLongus",
        "extensor hallucis longus" => "ExtensorHallucisLongus",
        "flexor digitorum longus" => "FlexorDigitorumLongus",
        "flexor hallucis longus" => "FlexorHallucisLongus",
        "fibularis longus" => "PeroneusLongus",
        _ => return None,
    })
}

/// Üçgenleri yalnız bütün köşeleri `y < kesim` olanlarla bırakır, kullanılmayan köşeleri atar.
pub fn alttan_kes(p: &ObjPart, kesim: f32) -> ObjPart {
    let mut yeni = vec![u32::MAX; p.positions.len()];
    let mut out = ObjPart::default();
    for t in p.indices.chunks_exact(3) {
        if t.iter().all(|&i| p.positions[i as usize][1] < kesim) {
            for &i in t {
                if yeni[i as usize] == u32::MAX {
                    yeni[i as usize] = out.positions.len() as u32;
                    out.positions.push(p.positions[i as usize]);
                }
                out.indices.push(yeni[i as usize]);
            }
        }
    }
    out
}
