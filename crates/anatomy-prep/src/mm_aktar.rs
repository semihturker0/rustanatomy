//! MuscleMap karşılaştırması için dışa aktarma (hazırlık aracı; hatta kullanılmaz).
//!
//! MuscleMap segmentasyonu kadının BT ızgarasında (673x670x1727, LPS mm = indeks * aralık; `ct.rs`). Karşılaştırmak için
//! iki kaynağı aynı çerçeveye getirir:
//! - NLM kas etiketleri (`labels.bin`) `nlm::NlmToCt` (`nlm-ince.json`) ile BT ızgarasına: her NLM vokseli 8 alt noktayla
//!   (±1/4 voksel) taşınır, düştüğü BT vokseline yazılır. Çıktı `nlm-ct.bin`: u16, x en hızlı, BT ızgarası; 0 yok,
//!   i -> `nlm-ct-anahtar.json`'daki i. anahtar (`labels.bin`'deki sırayla aynı).
//! - hat10 bitmiş kasları (`assets/debug/female-kaslar-son.bin`, yerleştirilmiş çerçeve) `frames::Frames::placed_to_ct`
//!   ile BT LPS mm'ye. Çıktı `hat10-ct.bin` (`cache::write_parts` biçimi; köşeler LPS mm, f32). Gidiş-dönüşü 2 mm'den
//!   kötü köşeler (`placed_to_ct_checked`) sayılır ve yine yazılır.
//!
//! Çalıştırma: `MM_CIKTI=<klasör> cargo test --release -p anatomy-prep mm_aktar -- --ignored --nocapture`

#[cfg(test)]
mod tests {
    use crate::{cache, frames, nlm, nlm_muscles};
    use std::path::Path;

    const CT: [usize; 3] = [673, 670, 1727];
    const ARALIK: [f64; 3] = [0.722656, 0.722656, 1.0];

    #[test]
    #[ignore]
    fn mm_aktar() {
        let kok = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let cikti = std::path::PathBuf::from(std::env::var("MM_CIKTI").expect("MM_CIKTI ver"));
        std::fs::create_dir_all(&cikti).unwrap();
        let dir = kok.join("data/raw/nlm-vhf/derived");
        let dbg = kok.join("assets/debug");

        // 1) NLM etiketleri -> BT ızgarası (MM_ATLA_NLM=1 ise atlanır: önceki çıktı kullanılır)
        let t = std::time::Instant::now();
        if std::env::var("MM_ATLA_NLM").is_err() {
        let map = nlm::NlmToCt::read(&dir.join("nlm-ince.json")).unwrap();
        let mut lab = nlm_muscles::Labels::read(&dir.join("labels.bin")).unwrap();
        let dolan = lab.fill_empty_slices();
        eprintln!("NLM {}x{}x{} bin {} n0 {}; {} anahtar; doldurulan boş kesit {}", lab.w, lab.h, lab.nz, lab.bin,
                  lab.n0, lab.keys.len(), dolan.len());
        let lat = map.lattice([lab.w, lab.h, lab.nz], lab.bin, lab.n0, 4);
        let px = nlm::PIXEL_MM * lab.bin as f64;
        let mut ct = vec![0u16; CT[0] * CT[1] * CT[2]];
        let (mut yazilan, mut disari) = (0usize, 0usize);
        for z in 0..lab.nz {
            for y in 0..lab.h {
                for x in 0..lab.w {
                    let v = lab.data[x + lab.w * (y + lab.h * z)];
                    if v == 0 {
                        continue;
                    }
                    for k in 0..8usize {
                        let d = [k & 1, (k >> 1) & 1, (k >> 2) & 1].map(|b| if b == 1 { 0.25 } else { -0.25 });
                        let p = [(x as f64 + d[0]) * px, (y as f64 + d[1]) * px, (lab.n0 + z) as f64 + d[2]];
                        let q = lat.apply(p);
                        let i = [0, 1, 2].map(|a| (q[a] / ARALIK[a]).round());
                        if (0..3).any(|a| i[a] < 0.0 || i[a] >= CT[a] as f64) {
                            disari += 1;
                            continue;
                        }
                        let i = i.map(|v| v as usize);
                        ct[i[0] + CT[0] * (i[1] + CT[1] * i[2])] = v;
                        yazilan += 1;
                    }
                }
            }
        }
        let mut b = Vec::with_capacity(ct.len() * 2);
        for v in &ct {
            b.extend(v.to_le_bytes());
        }
        std::fs::write(cikti.join("nlm-ct.bin"), b).unwrap();
        std::fs::write(cikti.join("nlm-ct-anahtar.json"), serde_json::to_string_pretty(&lab.keys).unwrap()).unwrap();
        eprintln!("nlm-ct.bin: {yazilan} alt nokta yazıldı, {disari} ızgara dışı, {:.0} sn", t.elapsed().as_secs_f32());
        }

        // 2) hat10 kasları -> BT LPS mm
        let frames = frames::Frames::read(&dbg.join(cache::FRAMES)).unwrap();
        let parcalar = cache::read_parts(&dbg.join(cache::FINAL)).unwrap();
        let biten = std::sync::atomic::AtomicUsize::new(0);
        let kotu = std::sync::atomic::AtomicUsize::new(0);
        let top: usize = parcalar.iter().map(|p| p.positions.len()).sum();
        let t = std::time::Instant::now();
        let donmus: Vec<(String, String, Vec<[f32; 3]>, Vec<u32>)> = crate::par::map(
            &parcalar,
            |p| p.positions.len(),
            |p| {
                let pos: Vec<[f32; 3]> = p
                    .positions
                    .iter()
                    .map(|q| {
                        let q = q.map(f64::from);
                        let r = frames.placed_to_ct_checked(q, 2.0).unwrap_or_else(|| {
                            kotu.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            frames.placed_to_ct(q)
                        });
                        r.map(|v| v as f32)
                    })
                    .collect();
                let b = biten.fetch_add(pos.len(), std::sync::atomic::Ordering::Relaxed) + pos.len();
                eprintln!("  {} köşe / {top} ({:.0} sn)", b, t.elapsed().as_secs_f32());
                (p.key.clone(), p.system.clone(), pos, p.indices.clone())
            },
        );
        let kotu = kotu.into_inner();
        let n = cache::write_parts(
            &cikti.join("hat10-ct.bin"),
            donmus.iter().map(|(k, s, p, i)| (k.as_str(), s.as_str(), p.as_slice(), i.as_slice())),
        )
        .unwrap();
        eprintln!("hat10-ct.bin: {n} parça, {top} köşe, gidiş-dönüşü 2 mm'den kötü {kotu}");
    }

    /// MuscleMap yüzeyleri (BT LPS mm, `scripts/musclemap/yerlesik_hazirla.py` -> `mm-ct.bin`) -> yerleştirilmiş çerçeve
    /// (`frames::Frames::ct_to_placed`, ileri dönüşüm; hızlı). Çıktı `mm-yerlesik.bin` (aynı biçim, köşeler metre).
    /// Çerçeve yalnız BoneHub kemiklerine dayanır (pelvis, femur, tibia, fibula YOK): kalça ve bacak için sonuç
    /// geçersizdir, orada `karsilastir_yerlesik.py` kemik ICP'si kullanır.
    /// Çalıştırma: `MM_CIKTI=<klasör> cargo test --release -p anatomy-prep mm_ileri -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn mm_ileri() {
        let kok = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let cikti = std::path::PathBuf::from(std::env::var("MM_CIKTI").expect("MM_CIKTI ver"));
        let frames = frames::Frames::read(&kok.join("assets/debug").join(cache::FRAMES)).unwrap();
        let parcalar = cache::read_parts(&cikti.join("mm-ct.bin")).unwrap();
        let t = std::time::Instant::now();
        let donmus: Vec<(String, String, Vec<[f32; 3]>, Vec<u32>)> = crate::par::map(
            &parcalar,
            |p| p.positions.len(),
            |p| {
                let pos = p
                    .positions
                    .iter()
                    .map(|q| frames.ct_to_placed(q.map(f64::from)).map(|v| v as f32))
                    .collect();
                (p.key.clone(), p.system.clone(), pos, p.indices.clone())
            },
        );
        let n = cache::write_parts(
            &cikti.join("mm-yerlesik.bin"),
            donmus.iter().map(|(k, s, p, i)| (k.as_str(), s.as_str(), p.as_slice(), i.as_slice())),
        )
        .unwrap();
        eprintln!("mm-yerlesik.bin: {n} parça, {:.0} sn", t.elapsed().as_secs_f32());
    }

    /// ALTYAPI (21 Ara 2026): MuscleMap hedefini (`scripts/musclemap/hedef_hazirla.py` -> `hedef-ct.bin`, BT ızgarası) hattın
    /// NLM etiket ızgarasına ÇEKER ve yeni bir NLM klasörü yazar; hat bu klasörle `RUSTANATOMY_NLM_DIR` üzerinden çalışır
    /// (hat kodu değişmez: erkek şablonu, `fit_template` ile bu etiketlerden çıkan yüzeye uydurulur).
    /// Her NLM vokselinin merkezi `NlmToCt` ileri dönüşümüyle (lattice) BT'ye taşınır, oradaki hedef okunur (ters çözüm yok):
    /// hedef > 0 -> o anahtar; hedef 0 ve eski etiket hedef anahtarlarından biri -> 0 (MuscleMap orayı o kas saymıyor);
    /// aksi hâlde eski etiket kalır. Hedef anahtarı labels.bin'de yoksa durur.
    /// Klasör: labels.bin (yeni) + kaynaktaki diğer dosyalar sembolik bağ; `nlm-yuzey/` hedef FMA'ları DIŞARIDA (yoksa hat
    /// doğrudan o yüzeyi kullanırdı). Hedef boşsa labels.bin kaynakla bayt bayt aynı olmalı (denetim yazdırılır).
    /// Çalıştırma: `MM_HEDEF=<hedef klasörü> MM_NLM_CIKTI=<yeni NLM klasörü> [MM_NLM_KAYNAK=<varsayılan data/raw/nlm-vhf/derived>]
    ///   cargo test --release -p anatomy-prep mm_hedef -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn mm_hedef() {
        let kok = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let hedef_dir = std::path::PathBuf::from(std::env::var("MM_HEDEF").expect("MM_HEDEF ver"));
        let out = std::path::PathBuf::from(std::env::var("MM_NLM_CIKTI").expect("MM_NLM_CIKTI ver"));
        let kaynak = std::env::var("MM_NLM_KAYNAK")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| kok.join("data/raw/nlm-vhf/derived"));
        assert!(out != kaynak, "çıktı kaynak klasör olamaz");
        let t = std::time::Instant::now();
        let hk: Vec<String> =
            serde_json::from_slice(&std::fs::read(hedef_dir.join("hedef-anahtar.json")).unwrap()).unwrap();
        let hb = std::fs::read(hedef_dir.join("hedef-ct.bin")).unwrap();
        assert_eq!(hb.len(), CT[0] * CT[1] * CT[2] * 2, "hedef-ct.bin boyutu BT ızgarası değil");
        let hedef = |i: usize| u16::from_le_bytes([hb[2 * i], hb[2 * i + 1]]);
        let map = nlm::NlmToCt::read(&kaynak.join("nlm-ince.json")).unwrap();
        let mut lab = nlm_muscles::Labels::read(&kaynak.join("labels.bin")).unwrap();
        let kaynak_bayt = std::fs::read(kaynak.join("labels.bin")).unwrap();
        // hedef değeri -> labels.bin etiket numarası
        let no: Vec<u16> = std::iter::once(0)
            .chain(hk.iter().map(|k| {
                let i = lab.keys.iter().position(|x| x == k).unwrap_or_else(|| panic!("labels.bin'de anahtar yok: {k}"));
                (i + 1) as u16
            }))
            .collect();
        let secili: std::collections::BTreeSet<u16> = no[1..].iter().copied().collect();
        let lat = map.lattice([lab.w, lab.h, lab.nz], lab.bin, lab.n0, 4);
        let px = nlm::PIXEL_MM * lab.bin as f64;
        let (w, h) = (lab.w, lab.h);
        let n0 = lab.n0;
        let mut sayac = [0usize; 3]; // [atanan, silinen, ızgara dışı]
        let yeni: Vec<u16> = {
            let data = &lab.data;
            let parcalar: Vec<usize> = (0..lab.nz).collect();
            let sonuc = crate::par::map(&parcalar, |_| 1, |&z| {
                let mut s = vec![0u16; w * h];
                let mut c = [0usize; 3];
                for y in 0..h {
                    for x in 0..w {
                        let i = x + w * y;
                        let eski = data[i + w * h * z];
                        let q = lat.apply([x as f64 * px, y as f64 * px, (n0 + z) as f64]);
                        let ix = [0, 1, 2].map(|a| (q[a] / ARALIK[a]).round());
                        let hv = if (0..3).all(|a| ix[a] >= 0.0 && ix[a] < CT[a] as f64) {
                            let ix = ix.map(|v| v as usize);
                            hedef(ix[0] + CT[0] * (ix[1] + CT[1] * ix[2]))
                        } else {
                            c[2] += 1;
                            0
                        };
                        s[i] = if hv > 0 {
                            if no[hv as usize] != eski {
                                c[0] += 1;
                            }
                            no[hv as usize]
                        } else if secili.contains(&eski) {
                            c[1] += 1;
                            0
                        } else {
                            eski
                        };
                    }
                }
                (s, c)
            });
            let mut v = Vec::with_capacity(w * h * lab.nz);
            for (s, c) in sonuc {
                v.extend(s);
                for k in 0..3 {
                    sayac[k] += c[k];
                }
            }
            v
        };
        lab.data = yeni;
        std::fs::create_dir_all(&out).unwrap();
        lab.write(&out.join("labels.bin")).unwrap();
        let ayni = std::fs::read(out.join("labels.bin")).unwrap() == kaynak_bayt;
        // Diğer dosyalar: sembolik bağ; nlm-yuzey/ hedef FMA'ları hariç.
        let hedef_fma: std::collections::BTreeSet<String> =
            hk.iter().map(|k| nlm_muscles::fma_of(k).to_owned()).collect();
        for e in std::fs::read_dir(&kaynak).unwrap() {
            let e = e.unwrap();
            let ad = e.file_name();
            let hedefe = out.join(&ad);
            if ad == "labels.bin" || hedefe.exists() || std::fs::symlink_metadata(&hedefe).is_ok() {
                continue;
            }
            if ad == "nlm-yuzey" {
                std::fs::create_dir_all(&hedefe).unwrap();
                for f in std::fs::read_dir(e.path()).unwrap() {
                    let f = f.unwrap();
                    let stem = f.path().file_stem().unwrap().to_string_lossy().into_owned();
                    if !hedef_fma.contains(&stem) {
                        std::os::unix::fs::symlink(f.path(), hedefe.join(f.file_name())).unwrap();
                    } else {
                        eprintln!("nlm-yuzey/{stem}.stl hedef kas: bağlanmadı (şablon hedefe uydurulsun)");
                    }
                }
            } else {
                std::os::unix::fs::symlink(e.path(), &hedefe).unwrap();
            }
        }
        std::fs::write(out.join("MM-HEDEF.txt"), format!(
            "MuscleMap hedefli NLM klasörü (mm_aktar.rs::mm_hedef).\nkaynak: {}\nhedef: {}\nanahtarlar: {}\n",
            kaynak.display(), hedef_dir.display(), hk.join(","))).unwrap();
        eprintln!(
            "mm_hedef: {} anahtar; değişen voksel {} atanan + {} silinen; ızgara dışı {}; labels.bin kaynakla aynı: {}; {:.0} sn -> {}",
            hk.len(), sayac[0], sayac[1], sayac[2], ayni, t.elapsed().as_secs_f32(), out.display()
        );
    }
}
