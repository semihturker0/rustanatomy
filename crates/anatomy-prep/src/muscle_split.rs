//! NLM kadın kesitlerinde kas dokusunu tek tek kaslara böler (docs/veri-kaynaklari.md 3.7, üst gövde kasları).
//!
//! Önbilgi (atlas): erkekten uyarlanan kaslar (`MALE:` muscular, önbellek `female-parts.bin`) yerleştirilmiş ->
//! BT (`Frames::placed_to_ct_checked`) -> NLM ızgarası (küresel hizalamanın tersi) taşınıp voksele çevrilir.
//! Bölme: kas maskesinde (sınıf 2) çok etiketli Dijkstra (yarışmalı bölge büyütme). Tohumlar: aşındırılmış atlas
//! çekirdeklerinin yalnız bir kasa ait, kas maskesindeki vokselleri. Adım maliyeti: 1 + solukluk (fasya / yağ
//! çizgisi açık renkli) + renk farkı; kendi atlasının dışındaki her adıma ek ceza. Atlas dışında `max_out` adımdan
//! fazla ilerlenmez: oraya ulaşamayan kas vokseli etiketsiz (0) kalır. Kas maskesi dışına çıkılmaz.
//!
//! Biçimler (küçük uçlu): maske `RAMV` + u32 sürüm (1), w, h, nz, bin, n0 + w*h*nz bayt (x en hızlı; 0 dışarı,
//! 1 yağ, 2 kas, 3 kemik, 4 organ/diğer, 5 belirsiz). Etiket `RAML` + u32 sürüm (1), w, h, nz, bin, n0 + u32 L +
//! L x (u32 uzunluk + UTF-8 anahtar) + w*h*nz x u16 (0 etiketsiz; i -> i. anahtar, 1'den).

// Henüz hatta bağlı değil; yalnız testlerden çağrılıyor.
#![allow(dead_code)]

use crate::icp::{Similarity, V3};
use crate::nlm::Volume;
use anyhow::{ensure, Context, Result};
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::path::Path;

/// Kas sınıfı (maske).
pub const MUSCLE: u8 = 2;

/// Ortak ızgara boyutları (`Volume::read(root, 1001, 1909, 3)` ile aynı).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dims {
    pub w: usize,
    pub h: usize,
    pub nz: usize,
    pub bin: usize,
    pub n0: usize,
}

impl Dims {
    pub fn len(&self) -> usize {
        self.w * self.h * self.nz
    }
    pub fn idx(&self, x: usize, y: usize, z: usize) -> usize {
        x + self.w * (y + self.h * z)
    }
    pub fn xyz(&self, i: usize) -> [usize; 3] {
        [i % self.w, (i / self.w) % self.h, i / (self.w * self.h)]
    }
    pub fn of(v: &Volume) -> Dims {
        Dims {
            w: v.w,
            h: v.h,
            nz: v.nz,
            bin: v.bin,
            n0: v.n0,
        }
    }
    fn header(&self, magic: &[u8; 4]) -> Vec<u8> {
        let mut b = magic.to_vec();
        for v in [1, self.w, self.h, self.nz, self.bin, self.n0] {
            b.extend((v as u32).to_le_bytes());
        }
        b
    }
}

fn u32_at(b: &[u8], o: &mut usize) -> Result<u32> {
    ensure!(*o + 4 <= b.len(), "dosya kısa");
    let v = u32::from_le_bytes(b[*o..*o + 4].try_into()?);
    *o += 4;
    Ok(v)
}

fn read_header(b: &[u8], magic: &[u8; 4], o: &mut usize) -> Result<Dims> {
    ensure!(b.len() >= 28 && &b[..4] == magic, "biçim {magic:?} değil");
    *o = 4;
    ensure!(u32_at(b, o)? == 1, "sürüm 1 değil");
    let mut f = || -> Result<usize> { Ok(u32_at(b, o)? as usize) };
    Ok(Dims {
        w: f()?,
        h: f()?,
        nz: f()?,
        bin: f()?,
        n0: f()?,
    })
}

/// Geçici adla yazıp yeniden adlandırır.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).with_context(|| format!("yazılamadı: {}", tmp.display()))?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn write_mask(path: &Path, d: Dims, m: &[u8]) -> Result<()> {
    ensure!(m.len() == d.len());
    let mut b = d.header(b"RAMV");
    b.extend_from_slice(m);
    write_atomic(path, &b)
}

pub fn read_mask(path: &Path) -> Result<(Dims, Vec<u8>)> {
    let b = std::fs::read(path).with_context(|| format!("okunamadı: {}", path.display()))?;
    let mut o = 0;
    let d = read_header(&b, b"RAMV", &mut o)?;
    ensure!(b.len() == o + d.len(), "maske boyu tutmuyor");
    Ok((d, b[o..].to_vec()))
}

pub fn write_labels(path: &Path, d: Dims, keys: &[String], l: &[u16]) -> Result<()> {
    ensure!(l.len() == d.len() && keys.len() < u16::MAX as usize);
    let mut b = d.header(b"RAML");
    b.extend((keys.len() as u32).to_le_bytes());
    for k in keys {
        b.extend((k.len() as u32).to_le_bytes());
        b.extend(k.as_bytes());
    }
    b.reserve(l.len() * 2);
    for v in l {
        b.extend(v.to_le_bytes());
    }
    write_atomic(path, &b)
}

pub fn read_labels(path: &Path) -> Result<(Dims, Vec<String>, Vec<u16>)> {
    let b = std::fs::read(path).with_context(|| format!("okunamadı: {}", path.display()))?;
    let mut o = 0;
    let d = read_header(&b, b"RAML", &mut o)?;
    let n = u32_at(&b, &mut o)? as usize;
    let mut keys = Vec::with_capacity(n);
    for _ in 0..n {
        let l = u32_at(&b, &mut o)? as usize;
        ensure!(o + l <= b.len(), "dosya kısa");
        keys.push(String::from_utf8(b[o..o + l].to_vec())?);
        o += l;
    }
    ensure!(b.len() == o + 2 * d.len(), "etiket boyu tutmuyor");
    let l = b[o..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    Ok((d, keys, l))
}

/// `data/raw/nlm-vhf/derived/nlm-register.json`: NLM mm -> BT LPS mm.
pub fn read_register(path: &Path) -> Result<Similarity> {
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(path)?)?;
    let f = |x: &serde_json::Value| x.as_f64().context("sayı değil");
    let rot = v["rot"].as_array().context("rot")?;
    let mut r = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            r[i][j] = f(&rot[i][j])?;
        }
    }
    let t = v["trans"].as_array().context("trans")?;
    Ok(Similarity {
        scale: f(&v["scale"])?,
        rot: r,
        trans: [f(&t[0])?, f(&t[1])?, f(&t[2])?],
    })
}

/// Bir kasın atlası: ızgaradaki sınır kutusu ve kutu içi doluluk.
pub struct AtlasPart {
    pub key: String,
    pub lo: [usize; 3],
    pub dim: [usize; 3],
    pub bits: Vec<bool>,
    /// Gidiş-dönüşü toleransı aşan köşe sayısı / tüm köşeler.
    pub bad: usize,
    pub verts: usize,
}

impl AtlasPart {
    pub fn contains(&self, p: [usize; 3]) -> bool {
        let mut o = [0; 3];
        for a in 0..3 {
            if p[a] < self.lo[a] || p[a] >= self.lo[a] + self.dim[a] {
                return false;
            }
            o[a] = p[a] - self.lo[a];
        }
        self.bits[o[0] + self.dim[0] * (o[1] + self.dim[1] * o[2])]
    }
    pub fn count(&self) -> usize {
        self.bits.iter().filter(|b| **b).count()
    }
    /// Kutu içi dolu vokseller (ızgara koordinatı).
    pub fn voxels(&self) -> impl Iterator<Item = [usize; 3]> + '_ {
        let [dx, dy, _] = self.dim;
        self.bits
            .iter()
            .enumerate()
            .filter(|b| *b.1)
            .map(move |(i, _)| {
                [
                    self.lo[0] + i % dx,
                    self.lo[1] + (i / dx) % dy,
                    self.lo[2] + i / (dx * dy),
                ]
            })
    }
    /// 6-komşu aşındırma, `r` kez.
    pub fn eroded(&self, r: usize) -> Vec<bool> {
        let [dx, dy, dz] = self.dim;
        let mut b = self.bits.clone();
        for _ in 0..r {
            let prev = b.clone();
            for z in 0..dz {
                for y in 0..dy {
                    for x in 0..dx {
                        let i = x + dx * (y + dy * z);
                        if !prev[i] {
                            continue;
                        }
                        let edge = x == 0
                            || y == 0
                            || z == 0
                            || x + 1 == dx
                            || y + 1 == dy
                            || z + 1 == dz
                            || !prev[i - 1]
                            || !prev[i + 1]
                            || !prev[i - dx]
                            || !prev[i + dx]
                            || !prev[i - dx * dy]
                            || !prev[i + dx * dy];
                        if edge {
                            b[i] = false;
                        }
                    }
                }
            }
        }
        b
    }
}

/// Kapalı ağ (köşeler yerel voksel koordinatında, voksel merkezi tam sayıda) -> `ax` ekseni boyunca ışın
/// paritesi. `costal::voxelize`'ın genelleştirilmiş kopyası: kesişimler sıralanır, çiftlerin arası içeri.
fn ray_parity(pos: &[V3], idx: &[u32], dim: [usize; 3], ax: usize) -> Vec<bool> {
    let (a1, a2) = ((ax + 1) % 3, (ax + 2) % 3);
    let mut hits: Vec<Vec<f64>> = vec![Vec::new(); dim[a1] * dim[a2]];
    let (j1, j2) = (1.3e-4, 2.7e-4);
    for t in idx.as_chunks::<3>().0 {
        let [a, b, c] = [0, 1, 2].map(|q| pos[t[q] as usize]);
        let lo = |q: usize| a[q].min(b[q]).min(c[q]);
        let hi = |q: usize| a[q].max(b[q]).max(c[q]);
        let i0 = lo(a1).ceil().max(0.0) as usize;
        let i1 = (hi(a1).floor() as i64).min(dim[a1] as i64 - 1);
        let k0 = lo(a2).ceil().max(0.0) as usize;
        let k1 = (hi(a2).floor() as i64).min(dim[a2] as i64 - 1);
        if i1 < 0 || k1 < 0 {
            continue;
        }
        let det = (b[a1] - a[a1]) * (c[a2] - a[a2]) - (c[a1] - a[a1]) * (b[a2] - a[a2]);
        if det.abs() < 1e-12 {
            continue;
        }
        for i in i0..=i1 as usize {
            for k in k0..=k1 as usize {
                let (x, y) = (i as f64 + j1, k as f64 + j2);
                let u = ((x - a[a1]) * (c[a2] - a[a2]) - (c[a1] - a[a1]) * (y - a[a2])) / det;
                let v = ((b[a1] - a[a1]) * (y - a[a2]) - (x - a[a1]) * (b[a2] - a[a2])) / det;
                if u < 0.0 || v < 0.0 || u + v > 1.0 {
                    continue;
                }
                hits[i + dim[a1] * k].push(a[ax] + u * (b[ax] - a[ax]) + v * (c[ax] - a[ax]));
            }
        }
    }
    let mut out = vec![false; dim[0] * dim[1] * dim[2]];
    for i in 0..dim[a1] {
        for k in 0..dim[a2] {
            let h = &mut hits[i + dim[a1] * k];
            h.sort_by(f64::total_cmp);
            for p in h.as_chunks::<2>().0 {
                let s0 = p[0].ceil().max(0.0) as usize;
                let s1 = (p[1].floor() as i64).min(dim[ax] as i64 - 1);
                for s in s0 as i64..=s1 {
                    let mut c = [0; 3];
                    c[ax] = s as usize;
                    c[a1] = i;
                    c[a2] = k;
                    out[c[0] + dim[0] * (c[1] + dim[1] * c[2])] = true;
                }
            }
        }
    }
    out
}

/// Ağı (ızgara voksel koordinatında) voksele çevirir: iki eksenli ışının ikisi de içeri derse içeri. Ağdaki
/// küçük açıklıklar tek eksende sütun boyu sızıntı yapar; ikinci eksen bunu keser.
pub fn voxelize(key: &str, pos: &[V3], idx: &[u32], d: Dims) -> Option<AtlasPart> {
    let gd = [d.w, d.h, d.nz];
    let mut lo = [0usize; 3];
    let mut dim = [0usize; 3];
    for a in 0..3 {
        let mn = pos.iter().map(|p| p[a]).fold(f64::INFINITY, f64::min);
        let mx = pos.iter().map(|p| p[a]).fold(f64::NEG_INFINITY, f64::max);
        let l = mn.ceil().max(0.0);
        let h = mx.floor().min(gd[a] as f64 - 1.0);
        // NaN'lı köşe de burada elenir.
        if h.is_nan() || l.is_nan() || h < l {
            return None;
        }
        lo[a] = l as usize;
        dim[a] = h as usize - lo[a] + 1;
    }
    let local: Vec<V3> = pos
        .iter()
        .map(|p| [0, 1, 2].map(|a| p[a] - lo[a] as f64))
        .collect();
    let z = ray_parity(&local, idx, dim, 2);
    let x = ray_parity(&local, idx, dim, 0);
    let bits: Vec<bool> = z.iter().zip(&x).map(|(a, b)| *a && *b).collect();
    Some(AtlasPart {
        key: key.to_owned(),
        lo,
        dim,
        bits,
        bad: 0,
        verts: pos.len(),
    })
}

/// Yerleştirilmiş uzayda vokselleme: 1 mm ızgara, eksi koordinatlar için `PLACED_OFF_MM` kaydırma.
pub(crate) const PLACED_OFF_MM: f64 = 1000.0;
pub(crate) const PLACED: Dims = Dims {
    w: 3000,
    h: 3000,
    nz: 3000,
    bin: 1,
    n0: 0,
};

/// Atlas için kullanılan parçalar: `MALE:` muscular ve boşaltım etiketleri (`is_sink`).
pub fn atlas_parts(parts: &[crate::cache::CachedPart]) -> Vec<&crate::cache::CachedPart> {
    parts
        .iter()
        .filter(|p| (p.system == "muscular" && p.key.starts_with("MALE:")) || is_sink(&p.key))
        .collect()
}

/// Boşaltım (sink) etiketi: bölmede atlas kası gibi yarışır ama çıktıya girmez. Kalça ve uyluk dokusu bu kadının
/// kendi kas ağlarına (Andreassen VHF seti, `VHF:<Taraf>_Muscle_<Ad>`) gider, en yakın gövde kasına akıp onu
/// şişirmez (13 Ara 2026). Bu ağlar bu kadının kendi kesitlerinden çıkarıldığı için `frames` gidiş-dönüş
/// toleransıyla elenmezler. `SINK:` ile başlayanlar geometriden kurulur (`far_sink`).
pub fn is_sink(key: &str) -> bool {
    (key.starts_with("VHF:") && key.contains("_Muscle_")) || key.starts_with("SINK:")
}

/// Genel boşaltım etiketinin anahtarı.
pub const FAR_SINK: &str = "SINK:far";

/// Kas maskesinde, her atlas parçasının birleşimine 6-komşu (şehir bloğu) uzaklığı; `cap`'te doyar. `seed`
/// true olan parçalar kaynak. İki geçişli pah (chamfer) dönüşümü.
fn block_distance(d: Dims, atlas: &[AtlasPart], seed: impl Fn(&AtlasPart) -> bool, cap: u8) -> Vec<u8> {
    let mut dist = vec![cap; d.len()];
    for a in atlas.iter().filter(|a| seed(a)) {
        for v in a.voxels() {
            dist[d.idx(v[0], v[1], v[2])] = 0;
        }
    }
    let (sx, sy) = (1, d.w);
    let sz = d.w * d.h;
    for i in 0..d.len() {
        let [x, y, z] = d.xyz(i);
        let mut m = dist[i];
        if x > 0 {
            m = m.min(dist[i - sx].saturating_add(1));
        }
        if y > 0 {
            m = m.min(dist[i - sy].saturating_add(1));
        }
        if z > 0 {
            m = m.min(dist[i - sz].saturating_add(1));
        }
        dist[i] = m;
    }
    for i in (0..d.len()).rev() {
        let [x, y, z] = d.xyz(i);
        let mut m = dist[i];
        if x + 1 < d.w {
            m = m.min(dist[i + sx].saturating_add(1));
        }
        if y + 1 < d.h {
            m = m.min(dist[i + sy].saturating_add(1));
        }
        if z + 1 < d.nz {
            m = m.min(dist[i + sz].saturating_add(1));
        }
        dist[i] = m;
    }
    dist
}

/// Genel boşaltım (13 Ara 2026): atlasta karşılığı olmayan kas dokusu (dil, yüz, eksik karın duvarı ve derin bel
/// kasları) en yakın küçük kasa akıp onu şişirmesin diye, hiçbir atlas kasına `far` vokselden (şehir bloğu)
/// yakın olmayan kas vokselleri tek bir boşaltım parçası olur (`FAR_SINK`). Bölmede öbür kaslar gibi yarışır: ara
/// bandı renge ve fasyaya göre paylaşırlar. `keep_out` parçalarının (ön kol / el: `frames` orada güvenilmez,
/// atlas kayıyor) `margin` voksel çevresine boşaltım konmaz, oradaki gerçek kası yutmasın. Boşaltım yoksa None.
pub fn far_sink(
    d: Dims,
    mask: &[u8],
    atlas: &[AtlasPart],
    keep_out: impl Fn(&AtlasPart) -> bool,
    far: u8,
    margin: u8,
) -> Option<AtlasPart> {
    let near = block_distance(d, atlas, |a| !is_sink(&a.key), far);
    let excl = block_distance(d, atlas, |a| !is_sink(&a.key) && keep_out(a), margin);
    let on = |i: usize| mask[i] == MUSCLE && near[i] >= far && excl[i] >= margin;
    let (mut lo, mut hi) = ([usize::MAX; 3], [0usize; 3]);
    for i in (0..d.len()).filter(|i| on(*i)) {
        let p = d.xyz(i);
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    if lo[0] == usize::MAX {
        return None;
    }
    let dim = [0, 1, 2].map(|a| hi[a] - lo[a] + 1);
    let mut bits = vec![false; dim[0] * dim[1] * dim[2]];
    for z in 0..dim[2] {
        for y in 0..dim[1] {
            for x in 0..dim[0] {
                bits[x + dim[0] * (y + dim[1] * z)] = on(d.idx(lo[0] + x, lo[1] + y, lo[2] + z));
            }
        }
    }
    Some(AtlasPart {
        key: FAR_SINK.into(),
        lo,
        dim,
        bits,
        bad: 0,
        verts: 1,
    })
}

/// Atlas ("çekme" yöntemi): kaslar yerleştirilmiş uzayda 1 mm'de voksellenir; NLM ızgarasının her gövde vokseli
/// (`body[i] != 0`) hizalamayla BT'ye, `Frames::ct_to_placed` ile yerleştirilmiş uzaya taşınıp hangi kasın içinde
/// olduğuna bakılır. İleri eşleme (ağırlıklı karışım) ucuz, ters yön (`placed_to_ct`, köşe başına Newton) çok
/// yavaş olduğu için böyle. İleri eşleme `step` vokselde bir hesaplanıp üç doğrusal ara değerlenir.
/// `bad`: kas başına en çok 24 köşe örneğinde `placed_to_ct_checked(tol_mm)` başarısızlık oranı x köşe sayısı.
#[allow(clippy::too_many_arguments)]
pub fn build_atlas(
    jobs: &[&crate::cache::CachedPart],
    frames: &crate::frames::Frames,
    reg: &(dyn Fn(V3) -> V3 + Sync),
    d: Dims,
    body: &[u8],
    step: usize,
    tol_mm: f64,
    threads: usize,
) -> Vec<AtlasPart> {
    let par = |n: usize, f: &(dyn Fn(usize) + Sync)| {
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= n {
                        break;
                    }
                    f(i);
                });
            }
        });
    };
    // 1) Yerleştirilmiş uzayda vokselleme + güvenilmez köşe tahmini.
    let placed = std::sync::Mutex::new(
        (0..jobs.len())
            .map(|_| None)
            .collect::<Vec<Option<AtlasPart>>>(),
    );
    par(jobs.len(), &|i| {
        let p = jobs[i];
        let pos: Vec<V3> = p
            .positions
            .iter()
            .map(|q| q.map(|v| v as f64 * 1000.0 + PLACED_OFF_MM))
            .collect();
        let Some(mut a) = voxelize(&p.key, &pos, &p.indices, PLACED) else {
            return;
        };
        let k = p.positions.len().div_ceil(24).max(1);
        let (mut n, mut bad) = (0, 0);
        for q in p.positions.iter().step_by(k) {
            n += 1;
            bad += usize::from(
                frames
                    .placed_to_ct_checked(q.map(f64::from), tol_mm)
                    .is_none(),
            );
        }
        a.bad = (bad * p.positions.len()).div_ceil(n.max(1));
        placed.lock().unwrap()[i] = Some(a);
    });
    let placed: Vec<AtlasPart> = placed.into_inner().unwrap().into_iter().flatten().collect();
    // 2) İleri eşleme kafesi: NLM voksel (a*step, b*step, c*step) -> yerleştirilmiş mm (+ kaydırma).
    let f = [d.w, d.h, d.nz].map(|n| (n - 1) / step + 2);
    let fwd = std::sync::Mutex::new(vec![[0.0; 3]; f[0] * f[1] * f[2]]);
    par(f[2], &|c| {
        let mut row = Vec::with_capacity(f[0] * f[1]);
        for b in 0..f[1] {
            for a in 0..f[0] {
                let nlm = mm_at(d, [a * step, b * step, c * step].map(|v| v as f64));
                let q = frames.ct_to_placed(reg(nlm));
                row.push(q.map(|v| v * 1000.0 + PLACED_OFF_MM));
            }
        }
        fwd.lock().unwrap()[c * f[0] * f[1]..(c + 1) * f[0] * f[1]].copy_from_slice(&row);
    });
    let fwd = fwd.into_inner().unwrap();
    // 3) Kaba kova dizini (yerleştirilmiş, 16 mm): kova -> kutusu değen kaslar.
    const B: usize = 16;
    let mut buckets: std::collections::HashMap<[usize; 3], Vec<u16>> = Default::default();
    for (m, a) in placed.iter().enumerate() {
        for z in a.lo[2] / B..=(a.lo[2] + a.dim[2]) / B {
            for y in a.lo[1] / B..=(a.lo[1] + a.dim[1]) / B {
                for x in a.lo[0] / B..=(a.lo[0] + a.dim[0]) / B {
                    buckets.entry([x, y, z]).or_default().push(m as u16);
                }
            }
        }
    }
    // 4) Gövde vokselleri: ara değerli yerleştirilmiş konum hangi kasların içinde.
    let hits = std::sync::Mutex::new(vec![Vec::<u32>::new(); placed.len()]);
    par(d.nz, &|z| {
        let mut local: Vec<(u16, u32)> = Vec::new();
        let (c, tz) = (z / step, (z % step) as f64 / step as f64);
        for y in 0..d.h {
            let (b, ty) = (y / step, (y % step) as f64 / step as f64);
            for x in 0..d.w {
                let i = d.idx(x, y, z);
                if body[i] == 0 {
                    continue;
                }
                let (a, tx) = (x / step, (x % step) as f64 / step as f64);
                let mut q = [0.0; 3];
                for k in 0..8 {
                    let o = [k & 1, (k >> 1) & 1, (k >> 2) & 1];
                    let w = [tx, ty, tz]
                        .iter()
                        .zip(o)
                        .map(|(t, o)| if o == 1 { *t } else { 1.0 - t })
                        .product::<f64>();
                    let v = fwd[a + o[0] + f[0] * (b + o[1] + f[1] * (c + o[2]))];
                    for e in 0..3 {
                        q[e] += w * v[e];
                    }
                }
                if q.iter().any(|v| *v < 0.0 || *v >= 3000.0) {
                    continue;
                }
                let qi = q.map(|v| v.round() as usize);
                if let Some(ms) = buckets.get(&qi.map(|v| v / B)) {
                    for m in ms {
                        if placed[*m as usize].contains(qi) {
                            local.push((*m, i as u32));
                        }
                    }
                }
            }
        }
        let mut h = hits.lock().unwrap();
        for (m, i) in local {
            h[m as usize].push(i);
        }
    });
    // 5) NLM ızgarasında kutu + doluluk.
    hits.into_inner()
        .unwrap()
        .into_iter()
        .zip(&placed)
        .filter(|(h, _)| !h.is_empty())
        .map(|(h, p)| {
            let v: Vec<[usize; 3]> = h.iter().map(|i| d.xyz(*i as usize)).collect();
            let lo = [0, 1, 2].map(|a| v.iter().map(|p| p[a]).min().unwrap());
            let hi = [0, 1, 2].map(|a| v.iter().map(|p| p[a]).max().unwrap());
            let dim = [0, 1, 2].map(|a| hi[a] - lo[a] + 1);
            let mut bits = vec![false; dim[0] * dim[1] * dim[2]];
            for p in v {
                bits[p[0] - lo[0] + dim[0] * (p[1] - lo[1] + dim[1] * (p[2] - lo[2]))] = true;
            }
            AtlasPart {
                key: p.key.clone(),
                lo,
                dim,
                bits,
                bad: p.bad,
                verts: p.verts,
            }
        })
        .collect()
}

/// Izgara voksel koordinatı -> NLM mm (`Volume::mm` ile aynı).
fn mm_at(d: Dims, p: V3) -> V3 {
    let px = crate::nlm::PIXEL_MM * d.bin as f64;
    [p[0] * px, p[1] * px, p[2] + d.n0 as f64]
}

/// Bölme ayarları.
#[derive(Clone, Copy, Debug)]
pub struct SplitParams {
    /// Solukluk (g/r yüksek: fasya, yağ çizgisi) katsayısı.
    pub pale: f32,
    /// Komşu renk farkı katsayısı.
    pub grad: f32,
    /// Kendi atlasının dışındaki adım cezası.
    pub out: f32,
    /// Atlas dışında en çok bu kadar ardışık adım (~mm).
    pub max_out: u8,
    /// Tohum çekirdeği için atlas aşındırma (voksel); çekirdek çok küçülürse azaltılır.
    pub erode: usize,
}

impl Default for SplitParams {
    fn default() -> Self {
        SplitParams {
            pale: 6.0,
            grad: 3.0,
            out: 1.5,
            max_out: 15,
            erode: 3,
        }
    }
}

/// Solukluk 0..1: kasta g/r ~0,3, fasyada ~0,8.
pub fn paleness(c: [u8; 3]) -> f32 {
    let r = c[0].max(1) as f32;
    ((c[1] as f32 / r - 0.42) / 0.3).clamp(0.0, 1.0)
}

fn color_diff(a: [u8; 3], b: [u8; 3]) -> f32 {
    let d: i32 = (0..3).map(|i| (a[i] as i32 - b[i] as i32).abs()).sum();
    ((d as f32 / 3.0 - 8.0) / 40.0).clamp(0.0, 1.0)
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Item {
    cost: Reverse<u32>,
    vox: u32,
    label: u16,
    out: u8,
}

/// Çok etiketli Dijkstra. `rgb`: w*h*nz*3 (x en hızlı); `mask`: sınıflar; atlas sırası etiket (1'den).
/// Dönüş: w*h*nz etiket.
pub fn split(d: Dims, rgb: &[u8], mask: &[u8], atlas: &[AtlasPart], p: SplitParams) -> Vec<u16> {
    let n = d.len();
    assert!(rgb.len() == 3 * n && mask.len() == n && n < u32::MAX as usize);
    let col = |i: usize| [rgb[3 * i], rgb[3 * i + 1], rgb[3 * i + 2]];
    // Atlas kaplama sayısı (1'den çok ise tohum değil).
    let mut cover = vec![0u8; n];
    for a in atlas {
        for v in a.voxels() {
            let i = d.idx(v[0], v[1], v[2]);
            cover[i] = cover[i].saturating_add(1);
        }
    }
    let mut best = vec![f32::INFINITY; n];
    let mut label = vec![0u16; n];
    let mut heap = BinaryHeap::new();
    for (li, a) in atlas.iter().enumerate() {
        let total = a.count();
        let mut r = p.erode;
        let core = loop {
            let c = a.eroded(r);
            if r == 0 || c.iter().filter(|b| **b).count() * 4 >= total {
                break c;
            }
            r -= 1;
        };
        let [dx, dy, _] = a.dim;
        for (k, _) in core.iter().enumerate().filter(|c| *c.1) {
            let v = [
                a.lo[0] + k % dx,
                a.lo[1] + (k / dx) % dy,
                a.lo[2] + k / (dx * dy),
            ];
            let i = d.idx(v[0], v[1], v[2]);
            if mask[i] == MUSCLE && cover[i] == 1 && best[i] > 0.0 && paleness(col(i)) < 0.5 {
                best[i] = 0.0;
                heap.push(Item {
                    cost: Reverse(0),
                    vox: i as u32,
                    label: li as u16 + 1,
                    out: 0,
                });
            }
        }
    }
    drop(cover);
    while let Some(Item {
        cost: Reverse(cb),
        vox,
        label: l,
        out,
    }) = heap.pop()
    {
        let i = vox as usize;
        if label[i] != 0 {
            continue;
        }
        label[i] = l;
        let c = f32::from_bits(cb);
        let [x, y, z] = d.xyz(i);
        let ci = col(i);
        let a = &atlas[l as usize - 1];
        let nb = [
            (x > 0).then(|| i - 1),
            (x + 1 < d.w).then(|| i + 1),
            (y > 0).then(|| i - d.w),
            (y + 1 < d.h).then(|| i + d.w),
            (z > 0).then(|| i - d.w * d.h),
            (z + 1 < d.nz).then(|| i + d.w * d.h),
        ];
        for j in nb.into_iter().flatten() {
            if mask[j] != MUSCLE || label[j] != 0 {
                continue;
            }
            let cj = col(j);
            let inside = a.contains(d.xyz(j));
            let o = if inside { 0 } else { out + 1 };
            if o > p.max_out {
                continue;
            }
            let step = 1.0
                + p.pale * paleness(cj)
                + p.grad * color_diff(ci, cj)
                + if inside { 0.0 } else { p.out };
            let nc = c + step;
            if nc < best[j] {
                best[j] = nc;
                heap.push(Item {
                    cost: Reverse(nc.to_bits()),
                    vox: j as u32,
                    label: l,
                    out: o,
                });
            }
        }
    }
    label
}

/// Kalite kapısı (13 Ara 2026): etiket hacmi atlas hacminin 0,5-2 katı ve atlasla örtüşme (Dice) >= 0,3 olan kas
/// geçer. Atlasta karşılığı olmayan doku (VHF kalça/uyluk kasları, BodyParts3D'da eksik karın duvarı kasları, kol
/// kayması) en yakın atlas kasına akıp onu şişiriyor; şişen kaslar güvenilmez sayılır. Boşaltım etiketleri
/// (`is_sink`) hiçbir zaman geçmez: dosyaya yazılmazlar.
pub fn quality_gate(st: &[Stat]) -> Vec<bool> {
    st.iter()
        .map(|s| {
            let ratio = s.labeled as f64 / s.atlas.max(1) as f64;
            !is_sink(&s.key) && (0.5..=2.0).contains(&ratio) && s.dice() >= 0.3
        })
        .collect()
}

/// Geçici kas maskesi (A'nınki gelene kadar): renk eşiği + BT (hizalamayla) yağ / kemik dışlama. `ct_at`: LPS mm ->
/// ham BT değeri (dışarıda None).
pub fn temp_mask(
    v: &Volume,
    reg: &Similarity,
    ct_at: impl Fn(V3) -> Option<u16> + Sync,
) -> Vec<u8> {
    let d = Dims::of(v);
    let mut m = vec![0u8; d.len()];
    let plane = d.w * d.h;
    let next = std::sync::atomic::AtomicUsize::new(0);
    let chunks = std::sync::Mutex::new(m.chunks_mut(plane).enumerate().collect::<Vec<_>>());
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| loop {
                let Some((z, out)) = chunks.lock().unwrap().pop() else {
                    break;
                };
                let _ = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                for y in 0..d.h {
                    for x in 0..d.w {
                        if !v.tissue(x, y, z) {
                            continue;
                        }
                        let [r, g, b] = v.at(x, y, z).map(i32::from);
                        let ct = ct_at(reg.apply(v.mm(x as f64, y as f64, z)));
                        let k = match ct {
                            Some(c) if c > 1250 => 3,
                            Some(c) if c < 985 => 1,
                            _ if r > 2 * g && r > 2 * b && r < 200 => MUSCLE,
                            _ if g * 10 > r * 6 => 1,
                            _ => 4,
                        };
                        out[y * d.w + x] = k;
                    }
                }
            });
        }
    });
    m
}

/// `nlm::Volume::read` ile aynı (her n için `a` kesiti, `bin` x `bin` ortalama), ama `threads` iş parçacığıyla
/// (paylaşımlı makinede sınırlı) ve isteğe bağlı ham önbellekle (`cache`: w*h*3*nz bayt).
pub fn read_volume(
    root: &Path,
    n0: usize,
    n1: usize,
    bin: usize,
    threads: usize,
    cache: Option<&Path>,
) -> Result<Volume> {
    const W0: usize = 2048;
    const H0: usize = 1216;
    let (w, h, nz) = (W0 / bin, H0 / bin, n1 - n0 + 1);
    let plane = w * h * 3;
    let rgb = match cache.and_then(|c| std::fs::read(c).ok()) {
        Some(b) if b.len() == plane * nz => b,
        _ => {
            let mut rgb = vec![0u8; plane * nz];
            let jobs = std::sync::Mutex::new(rgb.chunks_mut(plane).enumerate().collect::<Vec<_>>());
            std::thread::scope(|s| -> Result<()> {
                let hs: Vec<_> = (0..threads)
                    .map(|_| {
                        s.spawn(|| -> Result<()> {
                            loop {
                                let Some((z, out)) = jobs.lock().unwrap().pop() else {
                                    return Ok(());
                                };
                                let n = n0 + z;
                                let Some(f) = ["head", "thorax", "abdomen"]
                                    .iter()
                                    .map(|r| root.join(r).join(format!("avf{n}a.png")))
                                    .find(|p| p.exists())
                                else {
                                    continue;
                                };
                                let dec = png::Decoder::new(std::io::BufReader::new(
                                    std::fs::File::open(&f)?,
                                ));
                                let mut r = dec.read_info()?;
                                let mut buf =
                                    vec![0u8; r.output_buffer_size().context("png boyutu")?];
                                let info = r.next_frame(&mut buf)?;
                                if (info.width as usize, info.height as usize) != (W0, H0)
                                    || info.color_type != png::ColorType::Rgb
                                {
                                    continue;
                                }
                                for y in 0..h {
                                    for x in 0..w {
                                        for c in 0..3 {
                                            let mut sum = 0u32;
                                            for dy in 0..bin {
                                                for dx in 0..bin {
                                                    sum += buf[((y * bin + dy) * W0 + x * bin + dx)
                                                        * 3
                                                        + c]
                                                        as u32;
                                                }
                                            }
                                            out[(y * w + x) * 3 + c] =
                                                (sum / (bin * bin) as u32) as u8;
                                        }
                                    }
                                }
                            }
                        })
                    })
                    .collect();
                for h in hs {
                    h.join().unwrap()?;
                }
                Ok(())
            })?;
            if let Some(c) = cache {
                write_atomic(c, &rgb)?;
            }
            rgb
        }
    };
    // Boş / eksik kesit: tek renk (okunamayanlar sıfır kaldı).
    let missing = (0..nz)
        .filter(|z| {
            let s = &rgb[z * plane..(z + 1) * plane];
            s.iter().all(|v| *v == s[0])
        })
        .map(|z| n0 + z)
        .collect();
    Ok(Volume {
        n0,
        nz,
        w,
        h,
        bin,
        rgb,
        missing,
    })
}

/// Etiket rengi (karışık, ayırt edilebilir).
pub fn label_color(l: u16) -> [u8; 3] {
    let mut h = (l as u32).wrapping_mul(2_654_435_761);
    h ^= h >> 15;
    [
        60 + (h & 0xff) as u8 % 196,
        60 + ((h >> 8) & 0xff) as u8 % 196,
        60 + ((h >> 16) & 0xff) as u8 % 196,
    ]
}

/// Kas başına ölçüm.
pub struct Stat {
    pub key: String,
    pub labeled: usize,
    pub atlas: usize,
    /// Atlasın kas maskesindeki kısmı.
    pub atlas_muscle: usize,
    /// |etiket ∩ atlas|
    pub both: usize,
}

impl Stat {
    pub fn dice(&self) -> f64 {
        2.0 * self.both as f64 / (self.labeled + self.atlas_muscle).max(1) as f64
    }
}

pub fn stats(d: Dims, mask: &[u8], atlas: &[AtlasPart], label: &[u16]) -> Vec<Stat> {
    let mut labeled = vec![0usize; atlas.len() + 1];
    for l in label {
        labeled[*l as usize] += 1;
    }
    atlas
        .iter()
        .enumerate()
        .map(|(li, a)| {
            let (mut n, mut m, mut both) = (0, 0, 0);
            for v in a.voxels() {
                let i = d.idx(v[0], v[1], v[2]);
                n += 1;
                if mask[i] == MUSCLE {
                    m += 1;
                }
                if label[i] as usize == li + 1 {
                    both += 1;
                }
            }
            Stat {
                key: a.key.clone(),
                labeled: labeled[li + 1],
                atlas: n,
                atlas_muscle: m,
                both,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dims(w: usize, h: usize, nz: usize) -> Dims {
        Dims {
            w,
            h,
            nz,
            bin: 3,
            n0: 1001,
        }
    }

    /// Kutu ağı (köşeler voksel koordinatında).
    fn cube(lo: V3, hi: V3) -> (Vec<V3>, Vec<u32>) {
        let p = |i: usize| {
            [
                if i & 1 == 0 { lo[0] } else { hi[0] },
                if i & 2 == 0 { lo[1] } else { hi[1] },
                if i & 4 == 0 { lo[2] } else { hi[2] },
            ]
        };
        let pos = (0..8).map(p).collect();
        // Her yüz iki üçgen (yön önemsiz: parite).
        let f = [
            [0, 1, 3, 2],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 3, 7, 6],
            [0, 2, 6, 4],
            [1, 3, 7, 5],
        ];
        let idx = f
            .iter()
            .flat_map(|q| [q[0], q[1], q[2], q[0], q[2], q[3]])
            .collect();
        (pos, idx)
    }

    #[test]
    fn voxelize_box() {
        let d = dims(20, 20, 20);
        let (pos, idx) = cube([2.5, 3.5, 4.5], [8.5, 9.5, 10.5]);
        let a = voxelize("k", &pos, &idx, d).unwrap();
        // x 3..=8, y 4..=9, z 5..=10: 6 x 6 x 6.
        assert_eq!(a.count(), 216);
        assert!(a.contains([3, 4, 5]) && a.contains([8, 9, 10]));
        assert!(!a.contains([2, 4, 5]) && !a.contains([9, 9, 10]));
        // Izgara dışında kalan ağ yok sayılır.
        let (pos, idx) = cube([30.0, 30.0, 30.0], [40.0, 40.0, 40.0]);
        assert!(voxelize("k", &pos, &idx, d).is_none());
    }

    #[test]
    fn erosion_shrinks() {
        let d = dims(20, 20, 20);
        let (pos, idx) = cube([2.5, 2.5, 2.5], [9.5, 9.5, 9.5]);
        let a = voxelize("k", &pos, &idx, d).unwrap();
        assert_eq!(a.count(), 343);
        assert_eq!(a.eroded(1).iter().filter(|b| **b).count(), 125);
    }

    #[test]
    fn labels_roundtrip() {
        let d = dims(3, 2, 2);
        let dir = std::env::temp_dir().join(format!("raml-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let keys = vec!["MALE:FMA1".to_owned(), "MALE:FMAğ".to_owned()];
        let l: Vec<u16> = (0..12).map(|i| i % 3).collect();
        write_labels(&dir.join("l.bin"), d, &keys, &l).unwrap();
        let (d2, k2, l2) = read_labels(&dir.join("l.bin")).unwrap();
        assert_eq!((d2, k2, l2), (d, keys, l));
        let m: Vec<u8> = (0..12).collect();
        write_mask(&dir.join("m.bin"), d, &m).unwrap();
        assert_eq!(read_mask(&dir.join("m.bin")).unwrap(), (d, m));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// İki kas yan yana, arada soluk (fasya) bir çizgi; atlaslar 2 voksel kaymış. Bölme fasyadan olmalı.
    #[test]
    fn split_follows_fascia() {
        let d = dims(30, 20, 20);
        let n = d.len();
        let mut rgb = vec![0u8; 3 * n];
        let mut mask = vec![MUSCLE; n];
        for i in 0..n {
            let [x, _, _] = d.xyz(i);
            let c = if x == 15 {
                [200, 180, 140]
            } else {
                [120, 40, 30]
            };
            rgb[3 * i..3 * i + 3].copy_from_slice(&c);
            if x == 29 {
                mask[i] = 0; // maske dışı: etiketlenmez
            }
        }
        // Atlas sınırı x=17'de (gerçek fasya 15).
        let (p1, i1) = cube([-0.5, -0.5, -0.5], [17.5, 19.5, 19.5]);
        let (p2, i2) = cube([17.5, -0.5, -0.5], [28.5, 19.5, 19.5]);
        let atlas = vec![
            voxelize("A", &p1, &i1, d).unwrap(),
            voxelize("B", &p2, &i2, d).unwrap(),
        ];
        let l = split(d, &rgb, &mask, &atlas, SplitParams::default());
        let at = |x: usize| l[d.idx(x, 10, 10)];
        assert_eq!((at(3), at(14), at(16), at(17), at(25)), (1, 1, 2, 2, 2));
        assert_eq!(at(29), 0);
        // Atlastan uzak kas: max_out aşınca etiketsiz.
        let p = SplitParams {
            max_out: 3,
            ..SplitParams::default()
        };
        let atlas1 = vec![voxelize("A", &p1, &i1, d).unwrap()];
        let l = split(d, &rgb, &mask, &atlas1, p);
        assert_eq!((l[d.idx(20, 10, 10)], l[d.idx(22, 10, 10)]), (1, 0));
    }

    /// Çekme atlası: tek kemik, birim dönüşüm (yerleştirilmiş = ham BT çerçevesi), birim hizalama. Ham z = -LPS y,
    /// bu yüzden küp ham z -15..-5 mm: LPS (ve NLM) y 5..15 mm.
    #[test]
    fn atlas_pull_cube() {
        let samples: Vec<V3> = (0..64)
            .map(|i| [i % 4, (i / 4) % 4, i / 16].map(|v| v as f64 * 0.01 - 0.01))
            .collect();
        let frames = crate::frames::Frames::new(
            vec![("BH:x".to_owned(), Similarity::IDENTITY, samples)],
            64,
        );
        let m = |v: f64| v / 1000.0;
        let (pos, idx) = cube([m(5.0), m(5.0), m(-15.0)], [m(15.0), m(15.0), m(-5.0)]);
        let part = crate::cache::CachedPart {
            key: "MALE:FMA1".to_owned(),
            system: "muscular".to_owned(),
            positions: pos.iter().map(|p| p.map(|v| v as f32)).collect(),
            indices: idx,
        };
        let d = Dims {
            w: 30,
            h: 30,
            nz: 30,
            bin: 3,
            n0: 0,
        };
        let body = vec![1u8; d.len()];
        let a = build_atlas(
            &[&part],
            &frames,
            &|p| p,
            d,
            &body,
            4,
            2.0,
            2,
        );
        assert_eq!(a.len(), 1);
        // NLM x, y 0,99 mm/voksel: 6..=15; z (n) 5..=15 (ara değer yuvarlamasıyla ±1).
        let n = a[0].count();
        assert!((800..=1500).contains(&n), "{n}");
        assert!(a[0].contains([10, 10, 10]) && !a[0].contains([20, 10, 10]));
        assert!(!a[0].contains([10, 10, 20]) && !a[0].contains([10, 2, 10]));
        assert_eq!(a[0].bad, 0);
    }

    #[test]
    fn color_terms() {
        assert_eq!(paleness([120, 40, 30]), 0.0);
        assert_eq!(paleness([200, 180, 140]), 1.0);
        assert_eq!(color_diff([120, 40, 30], [122, 42, 31]), 0.0);
        assert!(color_diff([120, 40, 30], [200, 180, 140]) > 0.9);
    }

    const RAW: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/raw");
    const DEBUG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/debug");
    const PARTS_JSON: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/parts.json");
    const DERIVED: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../data/raw/nlm-vhf/derived"
    );

    fn write_atlas_cache(p: &Path, a: &[AtlasPart]) {
        let mut b = Vec::new();
        let put = |b: &mut Vec<u8>, v: usize| b.extend((v as u32).to_le_bytes());
        put(&mut b, a.len());
        for x in a {
            put(&mut b, x.key.len());
            b.extend(x.key.as_bytes());
            for v in x.lo.iter().chain(&x.dim).chain([&x.bad, &x.verts]) {
                put(&mut b, *v);
            }
            b.extend(x.bits.iter().map(|v| *v as u8));
        }
        write_atomic(p, &b).unwrap();
    }

    fn read_atlas_cache(p: &Path) -> Option<Vec<AtlasPart>> {
        let b = std::fs::read(p).ok()?;
        let mut o = 0;
        let n = u32_at(&b, &mut o).ok()?;
        let mut out = Vec::new();
        for _ in 0..n {
            let l = u32_at(&b, &mut o).ok()? as usize;
            let key = String::from_utf8(b[o..o + l].to_vec()).ok()?;
            o += l;
            let mut v = [0usize; 8];
            for x in &mut v {
                *x = u32_at(&b, &mut o).ok()? as usize;
            }
            let len = v[3] * v[4] * v[5];
            let bits = b[o..o + len].iter().map(|x| *x != 0).collect();
            o += len;
            out.push(AtlasPart {
                key,
                lo: [v[0], v[1], v[2]],
                dim: [v[3], v[4], v[5]],
                bits,
                bad: v[6],
                verts: v[7],
            });
        }
        Some(out)
    }

    fn write_png(p: &Path, w: usize, h: usize, px: &[u8]) {
        let f = std::fs::File::create(p).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(f), w as u32, h as u32);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(px).unwrap();
    }

    /// Gerçek veriyle: `cargo test --release -p anatomy-prep -- --ignored muscle_split_real --nocapture`.
    /// Ortam: `MASK` (varsayılan: geçici maske, yoksa üretilir), `OUT` (varsayılan `derived/labels.bin`),
    /// `TAG` (görüntü / ölçüm adı eki).
    #[test]
    fn gate_rejects_swollen_and_misplaced() {
        let s = |labeled: usize, atlas: usize, atlas_muscle: usize, both: usize| Stat {
            key: String::new(),
            labeled,
            atlas,
            atlas_muscle,
            both,
        };
        let k = quality_gate(&[
            s(100, 100, 100, 80),
            s(300, 100, 100, 90),
            s(100, 100, 100, 5),
        ]);
        assert_eq!(k, [true, false, false]);
        // Boşaltım etiketi ölçüleri ne olursa olsun geçmez.
        let mut sink = s(100, 100, 100, 80);
        sink.key = "VHF:Left_Muscle_GluteusMaximus".into();
        assert_eq!(quality_gate(&[sink]), [false]);
        assert!(!is_sink("VHF:Left_Bone_Femur"));
        assert!(!is_sink("MALE:FMA9628"));
    }

    #[test]
    fn far_sink_skips_near_and_keep_out() {
        // Tek sıra kas, 60 voksel: A 0..5, ön kol F 50..55. far 10: her atlas kasına >= 10 (15..=40); margin 14:
        // F'ye ayrıca >= 14 (..=36).
        let d = dims(60, 1, 1);
        let mask = vec![MUSCLE; 60];
        let part = |key: &str, lo: usize, n: usize| AtlasPart {
            key: key.into(),
            lo: [lo, 0, 0],
            dim: [n, 1, 1],
            bits: vec![true; n],
            bad: 0,
            verts: 1,
        };
        let atlas = [part("MALE:A", 0, 6), part("MALE:F", 50, 6)];
        let s = far_sink(d, &mask, &atlas, |a| a.key == "MALE:F", 10, 14).unwrap();
        assert!(is_sink(&s.key));
        let on: Vec<usize> = (0..60).filter(|x| s.contains([*x, 0, 0])).collect();
        assert_eq!(on.first(), Some(&15));
        assert_eq!(on.last(), Some(&36));
        assert_eq!(on.len(), 22);
    }

    #[test]
    fn sink_absorbs_tissue_outside_atlas() {
        // Tek sıra kas: 0..10 kas A'nın atlası, 30..40 boşaltım atlası, arası atlassız. Boşaltım yokken A atlas
        // dışına `max_out` kadar taşar; varken ortadaki doku ikiye paylaşılır.
        let d = dims(40, 1, 1);
        let rgb = vec![150u8, 40, 40].repeat(40);
        let mask = vec![MUSCLE; 40];
        let part = |key: &str, lo: usize, n: usize| AtlasPart {
            key: key.into(),
            lo: [lo, 0, 0],
            dim: [n, 1, 1],
            bits: vec![true; n],
            bad: 0,
            verts: 1,
        };
        let p = SplitParams {
            erode: 0,
            ..SplitParams::default()
        };
        let a = part("MALE:FMA1", 0, 10);
        let alone = split(d, &rgb, &mask, std::slice::from_ref(&a), p);
        let grown = alone.iter().filter(|l| **l == 1).count();
        assert_eq!(grown, 10 + p.max_out as usize);
        let with = split(d, &rgb, &mask, &[a, part("VHF:Left_Muscle_X", 30, 10)], p);
        let grown = with.iter().filter(|l| **l == 1).count();
        assert!(grown < 10 + p.max_out as usize, "A {grown} voksel");
        assert!(with[39] == 2);
    }

    #[test]
    #[ignore]
    fn muscle_split_real() {
        let t = std::time::Instant::now();
        let el = || t.elapsed().as_secs_f32();
        let b = std::env::var_os("RUSTANATOMY_WORK")
            .map_or_else(std::env::temp_dir, std::path::PathBuf::from)
            .join("muscle-split");
        // Büyük ara dosyalar ve çıktı gerçek diskte (git dışı `derived/`).
        let big = Path::new(DERIVED).join("muscle-split-work");
        std::fs::create_dir_all(&big).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let tag = std::env::var("TAG").unwrap_or_default();
        let reg = read_register(&Path::new(DERIVED).join("nlm-register.json")).unwrap();
        // Ortak ızgara.
        let d = Dims {
            w: 682,
            h: 405,
            nz: 909,
            bin: 3,
            n0: 1001,
        };
        let raw = Path::new(RAW);
        let v = read_volume(
            &raw.join(crate::nlm::DIR),
            1001,
            1909,
            3,
            4,
            Some(&big.join("vol-1001-1909-b3.rgb")),
        )
        .unwrap();
        assert_eq!(Dims::of(&v), d);
        println!("{:.0} sn: hacim, boş {:?}", el(), v.missing);
        let mask_path = std::env::var("MASK")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| big.join("tissue-gecici.bin"));
        let mask = match read_mask(&mask_path) {
            Ok((md, m)) => {
                assert_eq!(md, d, "maske ızgarası farklı");
                m
            }
            Err(_) => {
                let s = crate::ct::read_slab(&raw.join(crate::FEMALE_CT), 700, 1727).unwrap();
                let ct_at = |p: V3| {
                    let (i, j, k) = (
                        (p[0] / s.spacing[0]).round(),
                        (p[1] / s.spacing[1]).round(),
                        p[2].round(),
                    );
                    (i >= 0.0
                        && j >= 0.0
                        && k >= s.k0 as f64
                        && (i as usize) < s.nx
                        && (j as usize) < s.ny
                        && (k as usize) < 1727)
                        .then(|| s.at(i as usize, j as usize, k as usize))
                };
                let m = temp_mask(&v, &reg, ct_at);
                write_mask(&mask_path, d, &m).unwrap();
                m
            }
        };
        let mut hist = [0usize; 6];
        for c in &mask {
            hist[(*c as usize).min(5)] += 1;
        }
        println!(
            "{:.0} sn: maske {} sınıflar {hist:?}",
            el(),
            mask_path.display()
        );
        // Atlas (önbellekli). Gövde: renk dokusu (maskeden bağımsız, önbellek her maskeyle geçerli).
        // v3: boşaltım etiketleri (VHF kalça/uyluk kasları) da atlasta. v4: uyarlanmış kaslar düzeltilmiş kemik
        // oturtmasıyla (ölçek kapısı, kol dolguları, uç hizalama; 14 Ara 2026). v5: dirsek menteşesi ve uzun kemik
        // dönme taraması. v6: NLM -> BT kemik başına hizalamayla (`nlm-ince.json` v2; önce yalnız küresel dönüşümdü,
        // gövde ve kollar 7-17 mm kayıktı; 15 Ara 2026) ve tam sağ kol kemikleriyle.
        let ac = big.join("atlas-v6.bin");
        let atlas = read_atlas_cache(&ac).unwrap_or_else(|| {
            let parts =
                crate::cache::read_parts(&Path::new(DEBUG).join(crate::cache::PARTS)).unwrap();
            let frames =
                crate::frames::Frames::read(&Path::new(DEBUG).join(crate::cache::FRAMES)).unwrap();
            let body: Vec<u8> = (0..d.len())
                .map(|i| {
                    let [x, y, z] = d.xyz(i);
                    u8::from(v.tissue(x, y, z))
                })
                .collect();
            let fine = crate::nlm::NlmToCt::read(&Path::new(DERIVED).join("nlm-ince.json"))
                .unwrap()
                .lattice([d.w, d.h, d.nz], d.bin, d.n0, 4);
            let a = build_atlas(&atlas_parts(&parts), &frames, &|p| fine.apply(p), d, &body, 4, 2.0, 4);
            write_atlas_cache(&ac, &a);
            a
        });
        println!("{:.0} sn: atlas {} kas", el(), atlas.len());
        // Güvenilmez köşesi çok olan kaslar dışarıda (boşaltım etiketleri hariç: bkz. `is_sink`).
        let (atlas, dropped): (Vec<_>, Vec<_>) = atlas
            .into_iter()
            .partition(|a| is_sink(&a.key) || a.bad * 10 < a.verts);
        println!(
            "boşaltım etiketi {}",
            atlas.iter().filter(|a| is_sink(&a.key)).count()
        );
        let names: std::collections::HashMap<String, String> = {
            let j: serde_json::Value =
                serde_json::from_slice(&std::fs::read(PARTS_JSON).unwrap()).unwrap();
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
                .get(k.trim_start_matches("MALE:"))
                .cloned()
                .unwrap_or_default()
        };
        for a in &dropped {
            println!(
                "dışarıda (köşe {}/{} güvenilmez): {} {}",
                a.bad,
                a.verts,
                a.key,
                name(&a.key)
            );
        }
        // Genel boşaltım (SINK_FAR=0 kapatır). Ön kol / el kasları ve çevresi dışarıda.
        let far: u8 = std::env::var("SINK_FAR")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(12);
        let margin: u8 = std::env::var("SINK_MARGIN")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(20);
        let mut atlas = atlas;
        if far > 0 {
            const FOREARM: [&str; 16] = [
                "carpi", "digit", "pollic", "palmar", "pronator", "supinator", "brachioradialis",
                "interosse", "lumbrical", "retinacul", "anconeus", "hand", "wrist", "indicis",
                "thenar", "forearm",
            ];
            let keep_out = |a: &AtlasPart| {
                let n = name(&a.key).to_lowercase();
                FOREARM.iter().any(|w| n.contains(w))
            };
            if let Some(s) = far_sink(d, &mask, &atlas, keep_out, far, margin) {
                println!(
                    "{:.0} sn: genel boşaltım {} voksel (far {far}, margin {margin})",
                    el(),
                    s.count()
                );
                atlas.push(s);
            }
        }
        // Parametre denemesi: SPLIT_MAX_OUT, SPLIT_ERODE, SPLIT_OUT, SPLIT_PALE, SPLIT_GRAD (yoksa varsayılan).
        let env = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<f32>().ok());
        let mut p = SplitParams::default();
        if let Some(v) = env("SPLIT_MAX_OUT") {
            p.max_out = v as u8;
        }
        if let Some(v) = env("SPLIT_ERODE") {
            p.erode = v as usize;
        }
        p.out = env("SPLIT_OUT").unwrap_or(p.out);
        p.pale = env("SPLIT_PALE").unwrap_or(p.pale);
        p.grad = env("SPLIT_GRAD").unwrap_or(p.grad);
        let label = split(d, &v.rgb, &mask, &atlas, p);
        println!("{:.0} sn: bölme bitti {p:?}", el());
        let keys: Vec<String> = atlas.iter().map(|a| a.key.clone()).collect();
        let out = std::env::var("OUT")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| Path::new(DERIVED).join("labels.bin"));
        // Kalite kapısı: tutarsız kaslar dosyaya yazılmaz (hatta erkekten uyarlanmış hali kalır).
        let keep = quality_gate(&stats(d, &mask, &atlas, &label));
        let gated: Vec<u16> = label
            .iter()
            .map(|l| {
                if *l != 0 && keep[*l as usize - 1] {
                    *l
                } else {
                    0
                }
            })
            .collect();
        println!(
            "kalite kapısı: {} / {} kas geçti",
            keep.iter().filter(|k| **k).count(),
            keep.len()
        );
        write_labels(&out, d, &keys, &gated).unwrap();
        // Ölçümler.
        let st = stats(d, &mask, &atlas, &label);
        let muscle = mask.iter().filter(|c| **c == MUSCLE).count();
        let lab = label.iter().filter(|l| **l != 0).count();
        let sunk = label
            .iter()
            .filter(|l| **l != 0 && is_sink(&atlas[**l as usize - 1].key))
            .count();
        println!("boşaltıma giden kas voksel {sunk}");
        println!(
            "kas voksel {muscle}, etiketli {lab}, etiketsiz kas oranı {:.1}%",
            100.0 * (muscle - lab) as f64 / muscle as f64
        );
        let mut tsv =
            String::from("anahtar\tad\tetiket\tatlas\tatlas_kas\toran\tdice\tkotu_kose\n");
        for (s, a) in st.iter().zip(&atlas) {
            tsv += &format!(
                "{}\t{}\t{}\t{}\t{}\t{:.2}\t{:.2}\t{}/{}\n",
                s.key,
                name(&s.key),
                s.labeled,
                s.atlas,
                s.atlas_muscle,
                s.labeled as f64 / s.atlas.max(1) as f64,
                s.dice(),
                a.bad,
                a.verts
            );
        }
        std::fs::write(b.join(format!("stats{tag}.tsv")), tsv).unwrap();
        let big: Vec<&Stat> = st
            .iter()
            .filter(|s| s.atlas_muscle >= 3000 && !is_sink(&s.key))
            .collect();
        let mut dices: Vec<f64> = big.iter().map(|s| s.dice()).collect();
        dices.sort_by(f64::total_cmp);
        println!(
            "büyük kas ({} adet, atlas∩kas >= 3000): Dice ortanca {:.2}, alt çeyrek {:.2}",
            big.len(),
            dices[dices.len() / 2],
            dices[dices.len() / 4]
        );
        let mut worst = big.clone();
        worst.sort_by(|a, b| a.dice().total_cmp(&b.dice()));
        for s in worst.iter().take(12) {
            println!(
                "  kötü: {} {} etiket {} atlas {} oran {:.2} dice {:.2}",
                s.key,
                name(&s.key),
                s.labeled,
                s.atlas,
                s.labeled as f64 / s.atlas.max(1) as f64,
                s.dice()
            );
        }
        let zero: Vec<String> = st
            .iter()
            .filter(|s| s.labeled == 0 && s.atlas > 0 && !is_sink(&s.key))
            .map(|s| name(&s.key))
            .collect();
        println!("hiç etiket almayan {}: {zero:?}", zero.len());
        // Görüntüler: kesit | atlas | etiket.
        for n in [1150usize, 1300, 1420, 1550, 1700] {
            let z = n - d.n0;
            let mut al = vec![0u16; d.w * d.h];
            for (li, a) in atlas.iter().enumerate() {
                if z < a.lo[2] || z >= a.lo[2] + a.dim[2] {
                    continue;
                }
                for y in a.lo[1]..a.lo[1] + a.dim[1] {
                    for x in a.lo[0]..a.lo[0] + a.dim[0] {
                        if a.contains([x, y, z]) {
                            let q = &mut al[y * d.w + x];
                            *q = if *q == 0 { li as u16 + 1 } else { u16::MAX };
                        }
                    }
                }
            }
            let w3 = 3 * d.w;
            let mut px = vec![0u8; w3 * d.h * 3];
            for y in 0..d.h {
                for x in 0..d.w {
                    let i = d.idx(x, y, z);
                    let o = (y * w3 + x) * 3;
                    px[o..o + 3].copy_from_slice(&v.at(x, y, z));
                    let base = match mask[i] {
                        0 => [0, 0, 0],
                        MUSCLE => [255, 255, 255],
                        _ => [45, 45, 45],
                    };
                    let a = match al[y * d.w + x] {
                        0 => base.map(|c| c / 3),
                        u16::MAX => [255, 0, 255],
                        l => label_color(l),
                    };
                    px[o + 3 * d.w..o + 3 * d.w + 3].copy_from_slice(&a);
                    let l = match label[i] {
                        0 => base,
                        l => label_color(l),
                    };
                    px[o + 6 * d.w..o + 6 * d.w + 3].copy_from_slice(&l);
                }
            }
            write_png(&b.join(format!("bolme{tag}-{n}.png")), w3, d.h, &px);
        }
        println!("{:.0} sn: bitti, {}", el(), out.display());
    }
}
