//! Kol dokusunda hacim koruyan yerleştirme (18 Ara 2026): `Frames::raw_to_placed` önüne konan sürekli bir ön kaydırma alanı.
//!
//! Neden: kemik dönüşümlerinin karışımı hacmi korumuyor. Ön kolun burulmasında (`Forearm::twist`) dönme açısı kesitte
//! ulnadan radiusa açısal konuma göre değişiyor, kesit alanı 1 + dθ/dφ katına çıkıyor: hat10'da (50 doğrudan yüzey) hacim
//! BT'ye göre ortanca 1,13 kat, fleksörler 1,5'e şişiyor, ekstansörler 0,75'e eziliyor; dirsek geçişi üst kolu 1,1-1,3
//! şişiriyor. Kas kas düzeltmek (17 Ara, ARAP) hacmi tutturdu ama komşu kaslar ayrı ayrı daralıp genişlediği için
//! aralarında yarık açtı, binmeyi artırdı: alınmadı.
//!
//! Yöntem: dokunun kendisi, kaslardan bağımsız, BT (ham) çerçevesinde bir ızgarada ele alınır. G = F ∘ C (F karışım, C
//! ön kaydırma) için yerel hacim oranı j = det dG / s³ (s kemik ölçeği) ölçülür; r = ln j kadar fazla/eksik doku, Neumann
//! sınırlı Poisson akışıyla (Δψ = -r, d = ∇ψ) şişen yerden ezilen yere taşınır: C ← C ∘ (id + d). Birkaç turda j -> 1.
//! Akış kesit içinde, kemiklerin yanından dolanarak ön yüzdeki fazlayı arka yüze verir; bütün kaslar aynı alanla taşındığı
//! için aralarında yarık açılmaz ve binme değişmez. Bölge: her kolda humerus, ulna, radius, scapula, clavicula örneklerine
//! `REACH` uzaklıktaki doku (el dışarıda); dışında C = kimlik. Kemik ağları alana girmez (kendi dönüşümleriyle); kemiğin içi
//! ve yüzeyinin `RING` yakını akışa kapalıdır, kemiğe yakın doku kaymaz (17 Ara denemesinde kemikten geçen akış sol anconeusu
//! olecranonun içine taşımıştı).
//!
//! Sınır: bölgenin toplam hacim farkı (Neumann'da akışla giderilemez) ortalaması çıkarılarak bırakılır; günlükte yazılır.

use crate::icp::{Grid, V3};

/// Izgara aralığı ve bölge (metre).
const STEP: f64 = 0.003;
const REACH: f64 = 0.035;
const ITERS: usize = 5;
/// Kayma alanına bitişte uygulanan komşu ortalaması turu (yüksek frekansı söndürür).
const SMOOTH: usize = 0;
/// Bölge kenarındaki inceltme bandı.
const TAPER: f64 = 0.010;
/// Kemik örneklerine bu kadar yakın düğüm kemik sayılır (örnek aralığı ortanca 3-4 mm, en çok ~10 mm).
const RING: f64 = 0.006;
/// Kemiğin akışa kapatıldığı dirsek yarıçapı (`Forearm::elbow` çevresi).
const ELBOW_R: f64 = 0.020;
/// Bir turda düzeltilen ln j sınırı (katlanma yakınında aşırı adım olmasın).
const R_MAX: f64 = 0.5;

pub struct VolField {
    origin: V3,
    dims: [usize; 3],
    /// Düğüm başına ön kaydırma (ham çerçeve, metre); bölge dışı 0.
    disp: Vec<[f32; 3]>,
    inside: Vec<bool>,
}

/// Kurulum ölçüleri (günlük için).
pub struct FieldReport {
    pub nodes: usize,
    /// |ln j| ortancası ve %95'i, ilk ve son turda.
    pub before: (f64, f64),
    pub after: (f64, f64),
    pub max_shift_mm: f64,
}

fn quant(mut v: Vec<f64>) -> (f64, f64) {
    if v.is_empty() {
        return (0.0, 0.0);
    }
    v.sort_by(f64::total_cmp);
    (v[v.len() / 2], v[v.len() * 95 / 100])
}

impl VolField {
    fn index(&self, i: usize, j: usize, k: usize) -> usize {
        (k * self.dims[1] + j) * self.dims[0] + i
    }

    fn node(&self, i: usize, j: usize, k: usize) -> V3 {
        [
            self.origin[0] + i as f64 * STEP,
            self.origin[1] + j as f64 * STEP,
            self.origin[2] + k as f64 * STEP,
        ]
    }

    /// Ön kaydırma (üç doğrusal ara değer); ızgara dışı 0.
    /// Ön kaydırma: kübik B-spline (C2). Üç doğrusal ara değerin türevi her hücre sınırında (3 mm) kırılıyor, kas
    /// yüzeyinde ızgara izi gibi kıvrımlar bırakıyordu (18 Ara, kol-3). Izgara dışı 0.
    pub fn shift(&self, p: V3) -> V3 {
        let g = [0, 1, 2].map(|a| (p[a] - self.origin[a]) / STEP);
        if (0..3).any(|a| g[a] < 0.0 || g[a] >= (self.dims[a] - 1) as f64) {
            return [0.0; 3];
        }
        let b = g.map(|v| v.floor() as isize);
        let w = [0, 1, 2].map(|a| {
            let t = g[a] - b[a] as f64;
            [
                (1.0 - t).powi(3) / 6.0,
                (3.0 * t.powi(3) - 6.0 * t * t + 4.0) / 6.0,
                (-3.0 * t.powi(3) + 3.0 * t * t + 3.0 * t + 1.0) / 6.0,
                t.powi(3) / 6.0,
            ]
        });
        let at = |a: usize, o: usize| (b[a] + o as isize - 1).clamp(0, self.dims[a] as isize - 1) as usize;
        let mut out = [0.0; 3];
        for k in 0..4 {
            for j in 0..4 {
                for i in 0..4 {
                    let wt = w[0][i] * w[1][j] * w[2][k];
                    let d = self.disp[self.index(at(0, i), at(1, j), at(2, k))];
                    for a in 0..3 {
                        out[a] += wt * f64::from(d[a]);
                    }
                }
            }
        }
        out
    }

    /// `samples`: kolun kemik örnekleri (ham çerçeve). `place`: F (ham -> yerleştirilmiş), `scale`: kemik ölçeği.
    pub fn build(
        samples: &[V3],
        bones: &[(Vec<V3>, Vec<u32>)],
        elbow: Option<V3>,
        place: &(impl Fn(V3) -> V3 + Sync),
        scale: &(impl Fn(V3) -> f64 + Sync),
    ) -> (VolField, FieldReport) {
        // Deneme ayarları (ortam değişkeni, varsayılanlar yukarıdaki sabitler).
        let knob = |k: &str, d: f64| std::env::var(k).ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(d);
        let (reach, taper) = (knob("HACIM_REACH_MM", REACH * 1e3) / 1e3, knob("HACIM_TAPER_MM", TAPER * 1e3) / 1e3);
        let (iters, smooth) = (knob("HACIM_TUR", ITERS as f64) as usize, knob("HACIM_YUMUSAT", SMOOTH as f64) as usize);
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for p in samples {
            for a in 0..3 {
                lo[a] = lo[a].min(p[a] - reach - STEP);
                hi[a] = hi[a].max(p[a] + reach + STEP);
            }
        }
        let dims = [0, 1, 2].map(|a| ((hi[a] - lo[a]) / STEP).ceil() as usize + 1);
        let n = dims[0] * dims[1] * dims[2];
        let mut f = VolField { origin: lo, dims, disp: vec![[0.0; 3]; n], inside: vec![false; n] };
        let near = Grid::new(samples.to_vec(), 0.02);
        let all: Vec<(usize, usize, usize)> = (0..dims[2])
            .flat_map(|k| (0..dims[1]).flat_map(move |j| (0..dims[0]).map(move |i| (i, j, k))))
            .collect();
        let chunks: Vec<&[(usize, usize, usize)]> = all.chunks(4096).collect();
        // Kemiğe uzaklık: bölge ve kenar inceltmesi için.
        let nearest: Vec<Option<(V3, f64)>> = crate::par::map(&chunks, |c| c.len(), |c| {
            c.iter().map(|(i, j, k)| near.nearest(f.node(*i, *j, *k), reach)).collect::<Vec<_>>()
        })
        .into_iter()
        .flatten()
        .collect();
        let dist: Vec<f64> = nearest.iter().map(|x| x.map_or(f64::MAX, |x| x.1.sqrt())).collect();
        // Kemik (18 Ara akşam): kemik içi akışa kapatılmaz (kapatınca basamaklı sınır kayma alanında 3 mm'lik kırışıklar
        // bırakıyordu, kas yüzeyinde buruşukluk 5 kat); bunun yerine bitişte kayma kemiğe 3-12 mm'de kemiğe doğru bileşeninden
        // arındırılır, doku kemiğe girmez, yüzeyine teğet kayar. `HACIM_KEMIK=ag`: eski yol (kemik ağıyla kapatma).
        let tangent = !std::env::var("HACIM_KEMIK").is_ok_and(|v| v == "ag");
        // Dirsek eklemi (olecranon, epikondiller) çevresinde teğet kısıt yetmiyor: sol anconeus olecranonun içine giriyordu
        // (18 Ara, kol-5). Orada kemik içi ağdan taranıp akışa kapatılır; ön kolun geri kalanında teğet kısıt.
        let elbow_r = knob("HACIM_DIRSEK_MM", ELBOW_R * 1e3) / 1e3;
        let near_elbow = |p: V3| elbow.is_some_and(|e| crate::icp::dist2(p, e) < elbow_r * elbow_r);
        // Kemik: ağ verildiyse içi (tarama çizgisiyle), yoksa örneklerin `RING` yakını ile dışarıdan (kutu kenarından) bu
        // halkayı geçmeden ulaşılamayan düğümler. Bölgeden çıkarılır (Neumann): akış kemiğin içinden geçmez.
        let ring: Vec<bool> = if tangent {
            let mut m = vec![false; n];
            if elbow.is_some() && elbow_r > 0.0 {
                for (p, idx) in bones {
                    f.fill_inside(p, idx, &mut m);
                }
                for (i, v) in m.iter_mut().enumerate() {
                    *v = *v && near_elbow(f.node_of(i));
                }
            }
            m
        } else if bones.is_empty() {
            dist.iter().map(|d| *d < RING).collect()
        } else {
            let mut m = vec![false; n];
            for (p, idx) in bones {
                f.fill_inside(p, idx, &mut m);
            }
            m
        };
        let mut outside = vec![false; n];
        let mut stack: Vec<usize> = (0..n)
            .filter(|i| {
                let c = f.coords(*i);
                (0..3).any(|a| c[a] == 0 || c[a] + 1 == dims[a])
            })
            .collect();
        for i in &stack {
            outside[*i] = true;
        }
        let st = [1isize, dims[0] as isize, (dims[0] * dims[1]) as isize];
        while let Some(i) = stack.pop() {
            let c = f.coords(i);
            for a in 0..3 {
                for (ok, o) in [(c[a] > 0, -st[a]), (c[a] + 1 < dims[a], st[a])] {
                    let j = (i as isize + o) as usize;
                    if ok && !outside[j] && !ring[j] {
                        outside[j] = true;
                        stack.push(j);
                    }
                }
            }
        }
        f.inside = (0..n).map(|i| dist[i] < reach && outside[i]).collect();
        let ids: Vec<usize> = (0..n).filter(|i| f.inside[*i]).collect();
        let s3: Vec<f64> = {
            let c: Vec<&[usize]> = ids.chunks(4096).collect();
            crate::par::map(&c, |c| c.len(), |c| c.iter().map(|i| scale(f.node_of(*i)).powi(3)).collect::<Vec<_>>())
                .into_iter()
                .flatten()
                .collect()
        };
        // Komşular (bölge içi, 6 yön): dizin olarak `ids` içindeki sıra.
        let mut pos = vec![usize::MAX; n];
        for (q, i) in ids.iter().enumerate() {
            pos[*i] = q;
        }
        let strides = [1isize, dims[0] as isize, (dims[0] * dims[1]) as isize];
        let nb: Vec<[[usize; 2]; 3]> = ids
            .iter()
            .map(|&i| {
                let c = f.coords(i);
                [0, 1, 2].map(|a| {
                    let m = if c[a] > 0 { pos[(i as isize - strides[a]) as usize] } else { usize::MAX };
                    let p = if c[a] + 1 < dims[a] { pos[(i as isize + strides[a]) as usize] } else { usize::MAX };
                    [m, p]
                })
            })
            .collect();
        let m = ids.len();
        let mut rep = FieldReport { nodes: m, before: (0.0, 0.0), after: (0.0, 0.0), max_shift_mm: 0.0 };
        for it in 0..=iters {
            // G = F(p + D) düğümlerde.
            let c: Vec<&[usize]> = ids.chunks(2048).collect();
            let g: Vec<V3> = crate::par::map(&c, |c| c.len(), |c| {
                c.iter()
                    .map(|i| {
                        let (p, d) = (f.node_of(*i), f.disp[*i]);
                        place([0, 1, 2].map(|a| p[a] + f64::from(d[a])))
                    })
                    .collect::<Vec<_>>()
            })
            .into_iter()
            .flatten()
            .collect();
            // r = ln(det dG / s³), merkezi farkla; komşusu eksik düğümde 0.
            let r: Vec<f64> = (0..m)
                .map(|q| {
                    let mut jac = [[0.0; 3]; 3];
                    for a in 0..3 {
                        // Bölge/kemik sınırında tek yönlü fark (önce 0 sayılıyordu: sınırda yapay kaynak).
                        let [lo, hi] = nb[q][a];
                        let (u, v, h) = match (lo != usize::MAX, hi != usize::MAX) {
                            (true, true) => (lo, hi, 2.0 * STEP),
                            (true, false) => (lo, q, STEP),
                            (false, true) => (q, hi, STEP),
                            _ => return 0.0,
                        };
                        for b in 0..3 {
                            jac[b][a] = (g[v][b] - g[u][b]) / h;
                        }
                    }
                    let det = jac[0][0] * (jac[1][1] * jac[2][2] - jac[1][2] * jac[2][1])
                        - jac[0][1] * (jac[1][0] * jac[2][2] - jac[1][2] * jac[2][0])
                        + jac[0][2] * (jac[1][0] * jac[2][1] - jac[1][1] * jac[2][0]);
                    if det <= 0.0 { 0.0 } else { (det / s3[q]).ln() }
                })
                .collect();
            let stat = quant(r.iter().map(|v| v.abs()).collect());
            if it == 0 {
                rep.before = stat;
            }
            rep.after = stat;
            if it == iters {
                break;
            }
            // Δψ = -r (Neumann): Σ_j (ψ_i - ψ_j) = r_i h², ortalaması sıfırlanmış sağ yan.
            let mut rhs: Vec<f64> = r.iter().map(|v| v.clamp(-R_MAX, R_MAX) * STEP * STEP).collect();
            let mean = rhs.iter().sum::<f64>() / m.max(1) as f64;
            for v in &mut rhs {
                *v -= mean;
            }
            let psi = solve_neumann(&nb, &rhs);
            // d = ∇ψ; C' (p) = p + d + D(p + d).
            let d: Vec<V3> = (0..m)
                .map(|q| {
                    [0, 1, 2].map(|a| {
                        let [lo, hi] = nb[q][a];
                        match (lo != usize::MAX, hi != usize::MAX) {
                            (true, true) => (psi[hi] - psi[lo]) / (2.0 * STEP),
                            (true, false) => (psi[q] - psi[lo]) / STEP,
                            (false, true) => (psi[hi] - psi[q]) / STEP,
                            _ => 0.0,
                        }
                    })
                })
                .collect();
            // Yüksek frekans: adımın kendisi bölge içi komşu ortalamasıyla düzgünleştirilir (kemik ve bölge dışı komşu
            // sayılmaz); sonraki turlar kalan hacim farkını yine görür.
            let mut d = d;
            for _ in 0..smooth {
                d = (0..m)
                    .map(|q| {
                        let mut s = d[q];
                        let mut c = 1.0;
                        for j in nb[q].iter().flatten().filter(|j| **j != usize::MAX) {
                            for a in 0..3 {
                                s[a] += d[*j][a];
                            }
                            c += 1.0;
                        }
                        s.map(|v| v / c)
                    })
                    .collect();
            }
            f.extend_into(&ring, 3);
            let new: Vec<[f32; 3]> = ids
                .iter()
                .zip(&d)
                .map(|(i, dq)| {
                    let p = f.node_of(*i);
                    let moved = [0, 1, 2].map(|a| p[a] + dq[a]);
                    let old = f.shift(moved);
                    [0, 1, 2].map(|a| (dq[a] + old[a]) as f32)
                })
                .collect();
            for (i, v) in ids.iter().zip(new) {
                f.disp[*i] = v;
            }
        }
        f.extend_into(&ring, 3);
        // Bölge kenarında son `taper` içinde kayma sıfıra iner: dışarıdaki doku (C = kimlik) ile basamak olmasın.
        for i in &ids {
            let ss = |t: f64| {
                let t = t.clamp(0.0, 1.0);
                t * t * (3.0 - 2.0 * t)
            };
            // Kemik ağı yoksa kemiğe yakın doku da kemikle kalsın (`RING` + bir `RING` geçiş).
            let bone = if bones.is_empty() && !tangent { ss((dist[*i] - RING) / RING) } else { 1.0 };
            if tangent {
                // Kemiğe 3-12 mm: kemiğe doğru bileşen giderek silinir (doku kemiğe girmez, yüzeyine teğet kayar).
                let p = f.node_of(*i);
                // Kemik yüzeyine uzaklık ve dışa normal: en yakın kemik örneğinden. (Ağ köşe normaliyle denendi, 18 Ara:
                // olecranon çevresinde sol anconeusu 7,7 -> 3,4 cm³ ezdi, bırakıldı.)
                let hit: Option<(f64, V3)> = if near_elbow(p) { None } else { nearest[*i] }.map(|(q, d2)| {
                    let l = d2.sqrt().max(1e-9);
                    (l, [0, 1, 2].map(|a| (p[a] - q[a]) / l))
                });
                if let Some((l, nrm)) = hit {
                    let d = f.disp[*i].map(f64::from);
                    let dn = d[0] * nrm[0] + d[1] * nrm[1] + d[2] * nrm[2];
                    let keep = ss((l - 0.003) / 0.009);
                    // Kemiğe doğru bileşen hem yakında sönümlenir hem de kemiğe 3 mm'den yaklaştıramaz (17-18 Ara:
                    // sol anconeus olecranonun içine giriyordu).
                    let dn2 = if dn < 0.0 { (keep * dn).max(-(l - 0.003).max(0.0)) } else { dn };
                    f.disp[*i] = [0, 1, 2].map(|a| (d[a] + (dn2 - dn) * nrm[a]) as f32);
                }
            }
            let w = (ss((reach - dist[*i]) / taper) * bone) as f32;
            f.disp[*i] = f.disp[*i].map(|v| v * w);
        }
        // Teşhis dökümü: `RUSTANATOMY_HACIM_ALANI_DOKUM=<önek>` -> <önek>-<x>.bin (dims u32x3, origin f64x3, STEP f64, düğüm
        // başına iç u8, kemik u8, kemiğe uzaklık f32, kayma f32x3).
        if let Ok(pre) = std::env::var("RUSTANATOMY_HACIM_ALANI_DOKUM") {
            let mut b: Vec<u8> = Vec::new();
            for d in dims {
                b.extend((d as u32).to_le_bytes());
            }
            for o in f.origin.iter().chain(&[STEP]) {
                b.extend(o.to_le_bytes());
            }
            for i in 0..n {
                b.push(u8::from(f.inside[i]));
                b.push(u8::from(ring[i]));
                b.extend((dist[i].min(1.0) as f32).to_le_bytes());
                for v in f.disp[i] {
                    b.extend(v.to_le_bytes());
                }
            }
            let _ = std::fs::write(format!("{pre}-{:.0}.bin", f.origin[0] * 1000.0), b);
        }
        rep.max_shift_mm = f
            .disp
            .iter()
            .map(|d| d.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>().sqrt())
            .fold(0.0, f64::max)
            * 1000.0;
        (f, rep)
    }

    /// Kemik içindeki (bölge dışı) düğümlere komşu bölge düğümlerinin ortalaması `layers` kat taşınır. Ara değer
    /// (B-spline, ±6 mm) kemiğe yakın dokuda kemik içindeki 0'ları karıştırıp kaymayı kemiğe doğru eğiyor, yüzeyde
    /// kırışık bırakıyordu (18 Ara).
    fn extend_into(&mut self, mask: &[bool], layers: usize) {
        let n = self.disp.len();
        let mut known: Vec<bool> = self.inside.clone();
        let st = [1isize, self.dims[0] as isize, (self.dims[0] * self.dims[1]) as isize];
        for _ in 0..layers {
            let mut upd = Vec::new();
            for i in (0..n).filter(|i| mask[*i] && !known[*i]) {
                let c = self.coords(i);
                let (mut s, mut k) = ([0.0f32; 3], 0.0f32);
                for a in 0..3 {
                    for (ok, o) in [(c[a] > 0, -st[a]), (c[a] + 1 < self.dims[a], st[a])] {
                        let j = (i as isize + o) as usize;
                        if ok && known[j] {
                            for b in 0..3 {
                                s[b] += self.disp[j][b];
                            }
                            k += 1.0;
                        }
                    }
                }
                if k > 0.0 {
                    upd.push((i, s.map(|v| v / k)));
                }
            }
            for (i, v) in upd {
                self.disp[i] = v;
                known[i] = true;
            }
        }
    }

    fn coords(&self, i: usize) -> [usize; 3] {
        [i % self.dims[0], (i / self.dims[0]) % self.dims[1], i / (self.dims[0] * self.dims[1])]
    }

    fn node_of(&self, i: usize) -> V3 {
        let c = self.coords(i);
        self.node(c[0], c[1], c[2])
    }

    /// Kapalı bir ağın içindeki düğümleri işaretler: x yönünde tarama, kesişmeler çiftler halinde.
    fn fill_inside(&self, p: &[V3], idx: &[u32], mask: &mut [bool]) {
        let mut rows: std::collections::HashMap<(usize, usize), Vec<f64>> = std::collections::HashMap::new();
        for t in idx.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| p[i as usize]);
            let g = |v: V3, ax: usize| (v[ax] - self.origin[ax]) / STEP;
            let (ylo, yhi) = ([a, b, c].iter().map(|v| g(*v, 1)).fold(f64::MAX, f64::min), [a, b, c].iter().map(|v| g(*v, 1)).fold(f64::MIN, f64::max));
            let (zlo, zhi) = ([a, b, c].iter().map(|v| g(*v, 2)).fold(f64::MAX, f64::min), [a, b, c].iter().map(|v| g(*v, 2)).fold(f64::MIN, f64::max));
            for j in ylo.ceil().max(0.0) as usize..=(yhi.floor().min((self.dims[1] - 1) as f64)).max(-1.0) as usize {
                for k in zlo.ceil().max(0.0) as usize..=(zhi.floor().min((self.dims[2] - 1) as f64)).max(-1.0) as usize {
                    let (y, z) = (self.origin[1] + j as f64 * STEP, self.origin[2] + k as f64 * STEP);
                    // (y, z) noktası üçgenin yz izdüşümünde mi; ağırlık merkezi koordinatlarıyla.
                    let d = (b[1] - a[1]) * (c[2] - a[2]) - (c[1] - a[1]) * (b[2] - a[2]);
                    if d.abs() < 1e-18 {
                        continue;
                    }
                    let u = ((y - a[1]) * (c[2] - a[2]) - (c[1] - a[1]) * (z - a[2])) / d;
                    let v = ((b[1] - a[1]) * (z - a[2]) - (y - a[1]) * (b[2] - a[2])) / d;
                    if u < 0.0 || v < 0.0 || u + v > 1.0 {
                        continue;
                    }
                    rows.entry((j, k)).or_default().push(a[0] + u * (b[0] - a[0]) + v * (c[0] - a[0]));
                }
            }
        }
        for ((j, k), mut xs) in rows {
            xs.sort_by(f64::total_cmp);
            for pair in xs.chunks(2) {
                let [x0, x1] = [pair[0], *pair.get(1).unwrap_or(&pair[0])];
                let (i0, i1) = (((x0 - self.origin[0]) / STEP).ceil().max(0.0) as usize, ((x1 - self.origin[0]) / STEP).floor());
                if i1 < 0.0 {
                    continue;
                }
                for i in i0..=(i1 as usize).min(self.dims[0] - 1) {
                    mask[self.index(i, j, k)] = true;
                }
            }
        }
    }

    pub fn contains(&self, p: V3) -> bool {
        let g = [0, 1, 2].map(|a| ((p[a] - self.origin[a]) / STEP).round());
        if (0..3).any(|a| g[a] < 0.0 || g[a] >= self.dims[a] as f64) {
            return false;
        }
        self.inside[self.index(g[0] as usize, g[1] as usize, g[2] as usize)]
    }
}

/// Grafik Laplace'ı L ψ = b (Neumann, ortalama sıfır), eşlenik gradyan.
fn solve_neumann(nb: &[[[usize; 2]; 3]], b: &[f64]) -> Vec<f64> {
    let m = b.len();
    let deg: Vec<f64> = nb.iter().map(|n| n.iter().flatten().filter(|j| **j != usize::MAX).count() as f64).collect();
    let apply = |v: &[f64], out: &mut [f64]| {
        for q in 0..m {
            let s: f64 = nb[q].iter().flatten().filter(|j| **j != usize::MAX).map(|j| v[*j]).sum();
            out[q] = deg[q] * v[q] - s;
        }
    };
    let mut x = vec![0.0; m];
    let mut r = b.to_vec();
    let mut p = r.clone();
    let mut rr: f64 = r.iter().map(|v| v * v).sum();
    let bn = rr.max(1e-300);
    let mut ap = vec![0.0; m];
    for _ in 0..3000 {
        if rr < 1e-12 * bn {
            break;
        }
        apply(&p, &mut ap);
        let pap: f64 = p.iter().zip(&ap).map(|(a, b)| a * b).sum();
        if pap <= 0.0 {
            break;
        }
        let a = rr / pap;
        for q in 0..m {
            x[q] += a * p[q];
            r[q] -= a * ap[q];
        }
        let rr2: f64 = r.iter().map(|v| v * v).sum();
        let beta = rr2 / rr;
        rr = rr2;
        for q in 0..m {
            p[q] = r[q] + beta * p[q];
        }
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bir yarısı yana açılan (x > 0'da 1,3 kat) "karışım": alan, hacim oranını 1'e yaklaştırır ve sürekli kalır.
    #[test]
    fn evens_out_half_stretch() {
        let samples: Vec<V3> = (0..40).map(|i| [0.0, 0.0, i as f64 * 0.005]).collect();
        let place = |p: V3| [if p[0] > 0.0 { p[0] * (1.0 + 0.3 * (p[0] / 0.01).tanh()) } else { p[0] }, p[1], p[2]];
        let (f, rep) = VolField::build(&samples, &[], None, &place, &|_| 1.0);
        assert!(rep.before.1 > 0.2, "örnek bozulmamış: {:?}", rep.before);
        // Toplam fark (ortalama, bu örnekte ~0,1) akışla giderilemez; dağılımın ucu daralır (sınır düğümleri de sayılır).
        assert!(rep.after.1 < rep.before.1 * 0.6, "{:?} -> {:?}", rep.before, rep.after);
        // Alan sürekli: yakın iki noktanın kayması yakın.
        let (a, b) = (f.shift([0.01, 0.0, 0.1]), f.shift([0.0105, 0.0, 0.1]));
        assert!((0..3).all(|i| (a[i] - b[i]).abs() < 0.001), "{a:?} {b:?}");
    }
}
