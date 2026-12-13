//! Kadının tam BT'sinden (BoneHub, `bonehub-female-ct/02_Female.nii.gz`) BoneHub'ın segmente etmediği
//! yapıları çıkarır. Şimdilik: hyoid (docs/veri-kaynaklari.md 3.7).
//!
//! Dosyaya bakılarak doğrulanan (13 Ara 2026): NIfTI-1, uint16, 673 x 670 x 1727, sform
//! `diag(-0,722656, -0,722656, 1)`, öteleme 0 (RAS). Yani LPS mm = (i * 0,722656, j * 0,722656, k):
//! BoneHub STL'leriyle aynı çerçeve (mandibula, C2-C5 sınırları BT'deki kemiklerle çakışıyor).
//! Ham değer HU + 1024 gibi görünüyor (hava ~0, yumuşak doku ~1000-1100); doğrulanmadı, eşikler ham değerdir.

use crate::obj::ObjPart;
use anyhow::{bail, ensure, Context, Result};
use std::io::Read;
use std::path::Path;

/// BT'nin bir z dilim aralığı (bellekte yalnız o kadarı tutulur; tam hacim 1,5 GB).
pub struct Slab {
    pub nx: usize,
    pub ny: usize,
    /// İlk dilimin k indeksi.
    pub k0: usize,
    /// mm / voksel: (x, y, z).
    pub spacing: [f64; 3],
    pub data: Vec<u16>,
}

impl Slab {
    pub fn at(&self, i: usize, j: usize, k: usize) -> u16 {
        self.data[i + self.nx * (j + self.ny * (k - self.k0))]
    }
}

fn f32le(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn i16le(b: &[u8], o: usize) -> i16 {
    i16::from_le_bytes(b[o..o + 2].try_into().unwrap())
}

/// `.nii.gz` dosyasından `k0..k1` dilimlerini okur. Başlık bu modülün varsaydığı biçimde değilse hata.
pub fn read_slab(path: &Path, k0: usize, k1: usize) -> Result<Slab> {
    let f = std::fs::File::open(path).with_context(|| format!("açılamadı: {}", path.display()))?;
    let mut r = flate2::read::GzDecoder::new(std::io::BufReader::new(f));
    let mut h = [0u8; 352];
    r.read_exact(&mut h)?;
    ensure!(
        i32::from_le_bytes(h[0..4].try_into()?) == 348,
        "NIfTI-1 değil (sizeof_hdr)"
    );
    ensure!(i16le(&h, 70) == 512 && i16le(&h, 72) == 16, "uint16 değil");
    ensure!(f32le(&h, 108) == 352.0, "vox_offset 352 değil");
    let slope = f32le(&h, 112);
    ensure!(
        (slope == 0.0 || slope == 1.0) && f32le(&h, 116) == 0.0,
        "scl_slope/inter beklenmiyor"
    );
    let dim: Vec<usize> = (0..4).map(|i| i16le(&h, 40 + 2 * i) as usize).collect();
    ensure!(dim[0] == 3, "3 boyutlu değil");
    let (nx, ny, nz) = (dim[1], dim[2], dim[3]);
    ensure!(
        k0 < k1 && k1 <= nz,
        "dilim aralığı dışarıda: {k0}..{k1} / {nz}"
    );
    ensure!(i16le(&h, 254) > 0, "sform yok");
    let srow: Vec<[f32; 4]> = (0..3)
        .map(|r| std::array::from_fn(|c| f32le(&h, 280 + 16 * r + 4 * c)))
        .collect();
    // Beklenen: köşegen (-sx, -sy, +sz), öteleme 0 -> LPS = indeks * aralık.
    for (r, row) in srow.iter().enumerate() {
        for (c, v) in row.iter().enumerate() {
            let diag = r == c;
            let ok = if diag {
                (r < 2 && *v < 0.0) || (r == 2 && *v > 0.0)
            } else {
                *v == 0.0
            };
            ensure!(ok, "sform beklenen biçimde değil: {srow:?}");
        }
    }
    let spacing = [0, 1, 2].map(|i| srow[i][i].abs() as f64);
    let slice = nx * ny * 2;
    std::io::copy(
        &mut (&mut r).take((slice * k0) as u64),
        &mut std::io::sink(),
    )?;
    let mut raw = vec![0u8; slice * (k1 - k0)];
    r.read_exact(&mut raw).context("BT kısa")?;
    Ok(Slab {
        nx,
        ny,
        k0,
        spacing,
        data: raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect(),
    })
}

/// Hyoidin arandığı kutu (LPS mm). Kadının BT'sinde elle bakılarak (13 Ara 2026): hyoid C3 hizasında
/// (C3 z 1518-1539), mandibulanın altında; gövde + iki büyük boynuz z 1511-1532. Altındaki kireçlenmiş
/// tiroid kıkırdağı z 1480-1521 arasında, yani kutunun alt sınırını keser: onu dışarıda bırakan budur.
pub const HYOID_BOX: [[f64; 2]; 3] = [[195.0, 280.0], [165.0, 220.0], [1505.0, 1540.0]];
/// Kemik eşiği (ham değer). 1150-1300 arasında hyoid tiroid kıkırdağından ayrı kalıyor; 1250'de büyük
/// boynuz uçları gövdeye bağlı, 1300'de kopuyor.
pub const HYOID_THRESHOLD: u16 = 1250;

/// Hyoidi BT'den çıkarır: kutuda eşik üstü 26-komşulu bileşenlerden, tamamı kutunun içinde kalan en
/// büyüğü (tiroid kıkırdağı kutunun altından taşar, mandibula ve omurlar üstünden/arkasından). Yüzey
/// ham yoğunluğun eşik izoyüzeyi (`surface_nets`), bileşenin 1 voksel genişletilmiş maskesiyle sınırlı.
/// Çıktı LPS mm; hacmi mm³ olarak döner.
pub fn hyoid(ct: &Path) -> Result<(Vec<[f64; 3]>, Vec<u32>, f64)> {
    let [bx, by, bz] = HYOID_BOX;
    // Kutunun bir voksel dışına kadar oku: kutuya değen bileşeni tanımak için.
    let k0 = bz[0] as usize - 1;
    let k1 = bz[1] as usize + 2;
    let s = read_slab(ct, k0, k1)?;
    let vox = |mm: f64, a: usize| (mm / s.spacing[a]).round() as usize;
    let (i0, i1) = (vox(bx[0], 0) - 1, vox(bx[1], 0) + 1);
    let (j0, j1) = (vox(by[0], 1) - 1, vox(by[1], 1) + 1);
    let (w, h, d) = (i1 - i0 + 1, j1 - j0 + 1, k1 - k0);
    let idx = |i: usize, j: usize, k: usize| i + w * (j + h * k);
    let val = |i: usize, j: usize, k: usize| s.at(i0 + i, j0 + j, k0 + k);
    let on_border = |i: usize, j: usize, k: usize| {
        i == 0 || j == 0 || k == 0 || i == w - 1 || j == h - 1 || k == d - 1
    };

    // Bileşenler.
    let mut label = vec![0u32; w * h * d];
    let mut best: Option<(u32, usize)> = None;
    let mut next = 0;
    for k in 0..d {
        for j in 0..h {
            for i in 0..w {
                if label[idx(i, j, k)] != 0 || val(i, j, k) < HYOID_THRESHOLD {
                    continue;
                }
                next += 1;
                label[idx(i, j, k)] = next;
                let mut stack = vec![(i, j, k)];
                let (mut n, mut touches) = (0, false);
                while let Some((a, b, c)) = stack.pop() {
                    n += 1;
                    touches |= on_border(a, b, c);
                    for_neighbors(a, b, c, w, h, d, |x, y, z| {
                        if label[idx(x, y, z)] == 0 && val(x, y, z) >= HYOID_THRESHOLD {
                            label[idx(x, y, z)] = next;
                            stack.push((x, y, z));
                        }
                    });
                }
                if !touches && best.is_none_or(|b| n > b.1) {
                    best = Some((next, n));
                }
            }
        }
    }
    let (id, n) = best.context("hyoid bulunamadı: kutuda kenara değmeyen bileşen yok")?;
    let voxel_mm3 = s.spacing.iter().product::<f64>();
    let volume = n as f64 * voxel_mm3;
    ensure!(
        (500.0..4000.0).contains(&volume),
        "hyoid adayının hacmi beklenmiyor: {volume:.0} mm³"
    );

    // Alan: maskenin 1 voksel genişletilmişinde eşik - değer, dışında +1 (dışarı).
    let mut field = vec![1.0f32; w * h * d];
    for k in 0..d {
        for j in 0..h {
            for i in 0..w {
                if label[idx(i, j, k)] != id {
                    continue;
                }
                let mut set = |x: usize, y: usize, z: usize| {
                    field[idx(x, y, z)] = HYOID_THRESHOLD as f32 - val(x, y, z) as f32;
                };
                set(i, j, k);
                for_neighbors(i, j, k, w, h, d, &mut set);
            }
        }
    }
    let (pos, idxs) = surface_nets(&field, [w, h, d]);
    if pos.is_empty() {
        bail!("hyoid yüzeyi boş");
    }
    let pos = pos
        .into_iter()
        .map(|p| {
            [
                (i0 as f64 + p[0]) * s.spacing[0],
                (j0 as f64 + p[1]) * s.spacing[1],
                (k0 as f64 + p[2]) * s.spacing[2],
            ]
        })
        .collect();
    Ok((pos, idxs, volume))
}

fn for_neighbors(
    a: usize,
    b: usize,
    c: usize,
    w: usize,
    h: usize,
    d: usize,
    mut f: impl FnMut(usize, usize, usize),
) {
    for dz in -1i64..=1 {
        for dy in -1i64..=1 {
            for dx in -1i64..=1 {
                if dx == 0 && dy == 0 && dz == 0 {
                    continue;
                }
                let (x, y, z) = (a as i64 + dx, b as i64 + dy, c as i64 + dz);
                if x >= 0 && y >= 0 && z >= 0 && x < w as i64 && y < h as i64 && z < d as i64 {
                    f(x as usize, y as usize, z as usize);
                }
            }
        }
    }
}

/// Surface nets: `field < 0` içeri. Değerler voksel merkezlerinde; çıktı voksel indeks biriminde.
/// Her işaret değiştiren hücreye (2x2x2 voksel) bir köşe (kenar kesişimlerinin ortalaması), her işaret
/// değiştiren voksel kenarına bir dörtgen (o kenarı paylaşan 4 hücre). Sarım dışa bakar. Alanın kenar
/// vokselleri dışarıda olmalı (kapalı yüzey için).
pub fn surface_nets(field: &[f32], [w, h, d]: [usize; 3]) -> (Vec<[f64; 3]>, Vec<u32>) {
    let f = |i: usize, j: usize, k: usize| field[i + w * (j + h * k)];
    let (cw, ch) = (w - 1, h - 1);
    let cell = |i: usize, j: usize, k: usize| i + cw * (j + ch * k);
    let mut vert = vec![u32::MAX; cw * ch * (d - 1)];
    let mut pos = Vec::new();
    for k in 0..d - 1 {
        for j in 0..h - 1 {
            for i in 0..w - 1 {
                let corner = |c: usize| (i + (c & 1), j + ((c >> 1) & 1), k + (c >> 2));
                let v: [f32; 8] = std::array::from_fn(|c| {
                    let (x, y, z) = corner(c);
                    f(x, y, z)
                });
                let inside = v.iter().filter(|x| **x < 0.0).count();
                if inside == 0 || inside == 8 {
                    continue;
                }
                let (mut sum, mut n) = ([0.0f64; 3], 0.0);
                for a in 0..8 {
                    for bit in [1, 2, 4] {
                        let b = a | bit;
                        if b == a || (v[a] < 0.0) == (v[b] < 0.0) {
                            continue;
                        }
                        let t = (v[a] / (v[a] - v[b])) as f64;
                        let (pa, pb) = (corner(a), corner(b));
                        let pa = [pa.0 as f64, pa.1 as f64, pa.2 as f64];
                        let pb = [pb.0 as f64, pb.1 as f64, pb.2 as f64];
                        for q in 0..3 {
                            sum[q] += pa[q] + t * (pb[q] - pa[q]);
                        }
                        n += 1.0;
                    }
                }
                vert[cell(i, j, k)] = pos.len() as u32;
                pos.push(sum.map(|s| s / n));
            }
        }
    }
    let mut idx = Vec::new();
    for k in 1..d - 1 {
        for j in 1..h - 1 {
            for i in 1..w - 1 {
                let p = [i, j, k];
                let inside = f(i, j, k) < 0.0;
                for a in 0..3 {
                    let mut q = p;
                    q[a] += 1;
                    if q[a] >= [w, h, d][a] || (f(q[0], q[1], q[2]) < 0.0) == inside {
                        continue;
                    }
                    // Kenarı paylaşan hücreler, (b, c) düzleminde (-1,-1), (0,-1), (0,0), (-1,0):
                    // b x c = a olduğundan bu sıra +a yönüne bakar.
                    let (b, c) = ((a + 1) % 3, (a + 2) % 3);
                    let quad: [u32; 4] = [(1, 1), (0, 1), (0, 0), (1, 0)].map(|(db, dc)| {
                        let mut m = p;
                        m[b] -= db;
                        m[c] -= dc;
                        vert[cell(m[0], m[1], m[2])]
                    });
                    let [q0, q1, q2, q3] = if inside {
                        quad
                    } else {
                        [quad[3], quad[2], quad[1], quad[0]]
                    };
                    idx.extend([q0, q1, q2, q0, q2, q3]);
                }
            }
        }
    }
    (pos, idx)
}

/// LPS mm -> BoneHub ham çerçevesi (`bonehub::read_dir`: glTF eksenleri, metre).
pub fn lps_mm_to_raw(p: [f64; 3]) -> [f32; 3] {
    [
        (p[0] / 1000.0) as f32,
        (p[2] / 1000.0) as f32,
        (-p[1] / 1000.0) as f32,
    ]
}

/// BoneHub ham çerçevesi -> LPS mm (`lps_mm_to_raw`'ın tersi).
pub fn raw_to_lps_mm(p: [f64; 3]) -> [f64; 3] {
    [p[0] * 1000.0, -p[2] * 1000.0, p[1] * 1000.0]
}

/// `ObjPart` yapar (köşeler ham BoneHub çerçevesinde).
pub fn to_part(id: &str, pos: &[[f64; 3]], idx: Vec<u32>) -> ObjPart {
    ObjPart {
        file_id: id.to_owned(),
        positions: pos.iter().map(|p| lps_mm_to_raw(*p)).collect(),
        indices: idx,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_nets_sphere_is_closed_and_outward() {
        let n = 24;
        let r = 8.0f32;
        let c = (n as f32 - 1.0) / 2.0;
        let field: Vec<f32> = (0..n * n * n)
            .map(|x| {
                let (i, j, k) = (x % n, (x / n) % n, x / (n * n));
                let d = ((i as f32 - c).powi(2) + (j as f32 - c).powi(2) + (k as f32 - c).powi(2))
                    .sqrt();
                d - r
            })
            .collect();
        let (pos, idx) = surface_nets(&field, [n, n, n]);
        // Her kenar tam iki üçgende (kapalı, manifold).
        let mut edges = std::collections::BTreeMap::new();
        for t in idx.as_chunks::<3>().0 {
            for e in 0..3 {
                let (a, b) = (t[e], t[(e + 1) % 3]);
                *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
        }
        assert!(edges.values().all(|&c| c == 2));
        let p32: Vec<[f32; 3]> = pos.iter().map(|p| p.map(|x| x as f32)).collect();
        let v = crate::simplify::volume(&p32, &idx);
        let exact = 4.0 / 3.0 * std::f64::consts::PI * (r as f64).powi(3);
        assert!(v > 0.0, "sarım içe bakıyor");
        assert!((v - exact).abs() / exact < 0.03, "hacim {v} / {exact}");
    }

    #[test]
    fn lps_to_raw_keeps_orientation() {
        // (x, z, -y) bir dönme: determinant +1.
        let m = [
            lps_mm_to_raw([1000.0, 0.0, 0.0]),
            lps_mm_to_raw([0.0, 1000.0, 0.0]),
            lps_mm_to_raw([0.0, 0.0, 1000.0]),
        ]
        .map(|r| r.map(f64::from));
        let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
        assert_eq!(det, 1.0);
        let p = [12.5, -3.0, 1500.0];
        let back = raw_to_lps_mm(lps_mm_to_raw(p).map(f64::from));
        assert!((0..3).all(|i| (back[i] - p[i]).abs() < 1e-3));
    }

    /// Gerçek veriyle: `cargo test -p anatomy-prep -- --ignored hyoid` (BT `data/raw` altında olmalı).
    #[test]
    #[ignore]
    fn hyoid_from_real_ct() {
        let ct = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/raw")
            .join(crate::FEMALE_CT);
        let (pos, idx, vol) = hyoid(&ct).unwrap();
        let p32: Vec<[f32; 3]> = pos.iter().map(|p| p.map(|x| x as f32)).collect();
        let surf = crate::simplify::volume(&p32, &idx);
        let (lo, hi) = pos
            .iter()
            .fold(([f64::MAX; 3], [f64::MIN; 3]), |(lo, hi), p| {
                (
                    [0, 1, 2].map(|i| lo[i].min(p[i])),
                    [0, 1, 2].map(|i| hi[i].max(p[i])),
                )
            });
        println!(
            "voksel {vol:.0} mm3, yüzey {surf:.0} mm3, {} üçgen, {lo:.1?} - {hi:.1?}",
            idx.len() / 3
        );
        assert!(surf > 0.0);
    }
}
