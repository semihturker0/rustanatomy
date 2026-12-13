//! Kas binmesi ölçüsü (adım 3c, 13 Ara 2026): kadının kesitlerine uydurulan kas (`NLM:`) komşu kaslarla ne kadar
//! çakışıyor. Ağlar yerleştirilmiş uzayda 1 mm'de voksellenir (`muscle_split::voxelize`, iki eksen ışın paritesi);
//! binme oranı = kasın başka bir kasın da içinde kalan voksel sayısı / kasın voksel sayısı.

use crate::icp::V3;
use crate::muscle_split::{voxelize, AtlasPart, PLACED, PLACED_OFF_MM};

/// Ağı (metre, yerleştirilmiş) 1 mm ızgarada voksellere çevirir; ağ ızgaraya düşmüyorsa None.
pub fn voxels(key: &str, positions: &[[f32; 3]], indices: &[u32]) -> Option<AtlasPart> {
    let pos: Vec<V3> = positions
        .iter()
        .map(|p| p.map(|v| v as f64 * 1000.0 + PLACED_OFF_MM))
        .collect();
    voxelize(key, &pos, indices, PLACED)
}

/// Bir ağ: anahtar, köşeler (metre), üçgenler.
pub type Mesh<'a> = (String, &'a [[f32; 3]], &'a [u32]);

/// Çok sayıda ağı paralel voksellere çevirir (sıra korunur).
pub fn voxels_all(meshes: &[Mesh], threads: usize) -> Vec<Option<AtlasPart>> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out = std::sync::Mutex::new((0..meshes.len()).map(|_| None).collect::<Vec<_>>());
    std::thread::scope(|s| {
        for _ in 0..threads.max(1) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if i >= meshes.len() {
                    break;
                }
                let (k, p, t) = &meshes[i];
                let v = voxels(k, p, t);
                out.lock().unwrap()[i] = v;
            });
        }
    });
    out.into_inner().unwrap()
}

pub struct Overlap {
    pub voxels: usize,
    /// Başka en az bir kasın da içinde kalan voksel.
    pub shared: usize,
    /// En çok çakışan komşu ve ortak voksel sayısı.
    pub top: Option<(String, usize)>,
}

impl Overlap {
    pub fn pct(&self) -> f64 {
        100.0 * self.shared as f64 / self.voxels.max(1) as f64
    }
}

fn boxes_meet(a: &AtlasPart, b: &AtlasPart) -> bool {
    (0..3).all(|i| a.lo[i] < b.lo[i] + b.dim[i] && b.lo[i] < a.lo[i] + a.dim[i])
}

/// `target`'ın `others` ile binmesi; aynı anahtarlı parça yok sayılır.
pub fn overlap(target: &AtlasPart, others: &[&AtlasPart]) -> Overlap {
    let near: Vec<&AtlasPart> = others
        .iter()
        .filter(|o| o.key != target.key && boxes_meet(target, o))
        .copied()
        .collect();
    let mut per = vec![0usize; near.len()];
    let (mut n, mut shared) = (0, 0);
    for v in target.voxels() {
        n += 1;
        let mut hit = false;
        for (k, o) in near.iter().enumerate() {
            if o.contains(v) {
                per[k] += 1;
                hit = true;
            }
        }
        shared += usize::from(hit);
    }
    let top = per
        .iter()
        .enumerate()
        .max_by_key(|(_, c)| **c)
        .filter(|(_, c)| **c > 0)
        .map(|(k, c)| (near[k].key.clone(), *c));
    Overlap {
        voxels: n,
        shared,
        top,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kapalı kutu ağı (metre), dışa bakan yüzler.
    fn cube(lo: [f32; 3], hi: [f32; 3]) -> (Vec<[f32; 3]>, Vec<u32>) {
        let p = (0..8)
            .map(|i| {
                [
                    if i & 1 == 0 { lo[0] } else { hi[0] },
                    if i & 2 == 0 { lo[1] } else { hi[1] },
                    if i & 4 == 0 { lo[2] } else { hi[2] },
                ]
            })
            .collect();
        let idx = vec![
            0, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7, 6, 0, 1, 4, 1, 5, 4, 2, 6, 3, 3, 6, 7, 0, 4, 2, 2, 4, 6,
            1, 3, 5, 3, 7, 5,
        ];
        (p, idx)
    }

    #[test]
    fn half_overlap() {
        // A: 20 mm küp; B: x'te yarısıyla bindiren küp; C: uzakta.
        let (pa, ia) = cube([0.0; 3], [0.02; 3]);
        let (pb, ib) = cube([0.01, 0.0, 0.0], [0.03, 0.02, 0.02]);
        let (pc, ic) = cube([0.1; 3], [0.12; 3]);
        let all = voxels_all(
            &[
                ("A".into(), &pa, &ia),
                ("B".into(), &pb, &ib),
                ("C".into(), &pc, &ic),
            ],
            2,
        );
        let [a, b, c] = [0, 1, 2].map(|i| all[i].as_ref().unwrap());
        let o = overlap(a, &[a, b, c]);
        assert!((o.pct() - 50.0).abs() < 6.0, "{}", o.pct());
        assert_eq!(o.top.as_ref().unwrap().0, "B");
        assert_eq!(overlap(c, &[a, b, c]).shared, 0);
    }
}
