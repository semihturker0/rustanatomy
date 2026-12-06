//! Köşe başına ortam gölgelemesi (ambient occlusion), saf Rust ışın izleme.
//!
//! Her köşeden normal yönündeki yarım küreye `samples` ışın atılır; `max_dist` içinde bir yüzeye
//! çarpanların oranı kapalılıktır. Girintiler (kemik çukurları, kas araları) kararır; çalışma anında
//! maliyeti yoktur (köşe rengi olarak glb'ye yazılır).
//!
//! Hızlandırma: üçgenler üzerinde BVH (sınır kutusu ağacı). Köşeler iş parçacıklarına bölünür.
//! Kapalılık yalnız aynı dosyadaki (sistemdeki) geometriden hesaplanır: sistemler ayrı açılıp
//! kapatıldığı için başka sistemin gölgesi yanlış olurdu.

use crate::obj::ObjPart;

type V3 = [f32; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: V3, k: f32) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn normalize(a: V3) -> V3 {
    let l = dot(a, a).sqrt();
    if l > 0.0 {
        mul(a, 1.0 / l)
    } else {
        [0.0, 1.0, 0.0]
    }
}

#[derive(Clone, Copy)]
struct Aabb {
    min: V3,
    max: V3,
}

impl Aabb {
    fn empty() -> Self {
        Aabb {
            min: [f32::INFINITY; 3],
            max: [f32::NEG_INFINITY; 3],
        }
    }
    fn grow(&mut self, p: V3) {
        for i in 0..3 {
            self.min[i] = self.min[i].min(p[i]);
            self.max[i] = self.max[i].max(p[i]);
        }
    }
    /// Işın kutuyu [0, tmax] içinde kesiyor mu (slab yöntemi). `inv` = 1 / yön.
    fn hit(&self, o: V3, inv: V3, tmax: f32) -> bool {
        let (mut t0, mut t1) = (0.0f32, tmax);
        for i in 0..3 {
            let a = (self.min[i] - o[i]) * inv[i];
            let b = (self.max[i] - o[i]) * inv[i];
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
            if t0 > t1 {
                return false;
            }
        }
        true
    }
}

struct Node {
    bounds: Aabb,
    /// Yaprakta: ilk üçgen; iç düğümde: sol çocuk (sağ = sol + 1 değil, `right`).
    first: u32,
    count: u32,
    right: u32,
}

/// Üçgenler üzerinde BVH.
pub struct Bvh {
    nodes: Vec<Node>,
    tris: Vec<[V3; 3]>,
}

const LEAF: usize = 4;

impl Bvh {
    pub fn build(mut tris: Vec<[V3; 3]>) -> Self {
        let mut nodes = Vec::with_capacity(tris.len() * 2 / LEAF + 1);
        if !tris.is_empty() {
            let n = tris.len();
            build_node(&mut tris, 0, n, &mut nodes);
        }
        Bvh { nodes, tris }
    }

    /// `o`dan `d` yönünde (birim) `tmax` içinde herhangi bir üçgene çarpılıyor mu.
    pub fn occluded(&self, o: V3, d: V3, tmax: f32) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let inv = d.map(|x| {
            if x.abs() > 1e-12 {
                1.0 / x
            } else {
                1e12f32.copysign(x)
            }
        });
        let mut stack = [0u32; 64];
        let mut sp = 1;
        while sp > 0 {
            sp -= 1;
            let node = &self.nodes[stack[sp] as usize];
            if !node.bounds.hit(o, inv, tmax) {
                continue;
            }
            if node.count > 0 {
                let s = node.first as usize;
                for t in &self.tris[s..s + node.count as usize] {
                    if ray_tri(o, d, t, tmax) {
                        return true;
                    }
                }
            } else if sp + 2 <= stack.len() {
                stack[sp] = node.first; // sol
                stack[sp + 1] = node.right;
                sp += 2;
            }
        }
        false
    }
}

fn build_node(tris: &mut [[V3; 3]], start: usize, end: usize, nodes: &mut Vec<Node>) -> u32 {
    let mut b = Aabb::empty();
    let mut cb = Aabb::empty(); // ağırlık merkezlerinin kutusu
    for t in &tris[start..end] {
        for p in t {
            b.grow(*p);
        }
        cb.grow(centroid(t));
    }
    let idx = nodes.len() as u32;
    nodes.push(Node {
        bounds: b,
        first: start as u32,
        count: (end - start) as u32,
        right: 0,
    });
    if end - start <= LEAF {
        return idx;
    }
    let ext = sub(cb.max, cb.min);
    let axis = if ext[0] >= ext[1] && ext[0] >= ext[2] {
        0
    } else if ext[1] >= ext[2] {
        1
    } else {
        2
    };
    if ext[axis] <= 0.0 {
        return idx; // hepsi aynı noktada: yaprak kalsın
    }
    // Ortanca bölme: dengeli ağaç, derinlik log2(n) (yığın 64 yeter).
    let mid = (start + end) / 2;
    tris[start..end].select_nth_unstable_by(mid - start, |a, b| {
        centroid(a)[axis].total_cmp(&centroid(b)[axis])
    });
    let left = build_node(tris, start, mid, nodes);
    let right = build_node(tris, mid, end, nodes);
    let n = &mut nodes[idx as usize];
    n.first = left;
    n.count = 0;
    n.right = right;
    idx
}

fn centroid(t: &[V3; 3]) -> V3 {
    mul(add(add(t[0], t[1]), t[2]), 1.0 / 3.0)
}

/// Möller-Trumbore; 0 < t < tmax kesişimi (iki yüzlü).
fn ray_tri(o: V3, d: V3, t: &[V3; 3], tmax: f32) -> bool {
    let e1 = sub(t[1], t[0]);
    let e2 = sub(t[2], t[0]);
    let p = cross(d, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-12 {
        return false;
    }
    let inv = 1.0 / det;
    let s = sub(o, t[0]);
    let u = dot(s, p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let q = cross(s, e1);
    let v = dot(d, q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return false;
    }
    let tt = dot(e2, q) * inv;
    tt > 0.0 && tt < tmax
}

/// Kosinüs ağırlıklı yarım küre örnekleri (yerel z = normal), tabakalı ve sabit: sonuç her çalıştırmada aynı.
fn hemisphere(samples: usize) -> Vec<V3> {
    let golden = std::f32::consts::PI * (3.0 - 5f32.sqrt());
    (0..samples)
        .map(|i| {
            let r = ((i as f32 + 0.5) / samples as f32).sqrt();
            let phi = i as f32 * golden;
            let z = (1.0 - r * r).max(0.0).sqrt();
            [r * phi.cos(), r * phi.sin(), z]
        })
        .collect()
}

/// Normal etrafında dik taban.
fn basis(n: V3) -> (V3, V3) {
    let a = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let t = normalize(cross(a, n));
    (t, cross(n, t))
}

/// Her parçanın her köşesi için görünürlük (1 = açık, 0 = tamamen kapalı).
/// `parts`ın normalleri hazır olmalı (weld + normals sonrası).
pub fn bake(parts: &[&ObjPart], samples: usize, max_dist: f32) -> Vec<Vec<f32>> {
    let tris: Vec<[V3; 3]> = parts
        .iter()
        .flat_map(|p| {
            p.indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(move |t| [0, 1, 2].map(|k| p.positions[t[k] as usize]))
        })
        .collect();
    let bvh = Bvh::build(tris);
    let dirs = hemisphere(samples);
    // Işın başlangıcını yüzeyden biraz kaldır: kendi üçgenine çarpmasın.
    let eps = max_dist * 0.002;

    let jobs: Vec<(usize, usize)> = parts
        .iter()
        .enumerate()
        .flat_map(|(pi, p)| (0..p.positions.len()).map(move |vi| (pi, vi)))
        .collect();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let chunk = jobs.len().div_ceil(threads).max(1);
    let results: Vec<Vec<f32>> = std::thread::scope(|s| {
        let handles: Vec<_> = jobs
            .chunks(chunk)
            .map(|js| {
                let (bvh, dirs) = (&bvh, &dirs);
                s.spawn(move || {
                    js.iter()
                        .map(|&(pi, vi)| {
                            let p = parts[pi];
                            let n = normalize(p.normals[vi]);
                            let (t, b) = basis(n);
                            // Köşeye göre döndür: aynı desen her yerde aynı çizgileri üretmesin.
                            let rot = (vi as f32 * 2.399_963).sin_cos();
                            let o = add(p.positions[vi], mul(n, eps));
                            let hits = dirs
                                .iter()
                                .filter(|d| {
                                    let (x, y) =
                                        (d[0] * rot.1 - d[1] * rot.0, d[0] * rot.0 + d[1] * rot.1);
                                    let dir =
                                        normalize(add(add(mul(t, x), mul(b, y)), mul(n, d[2])));
                                    bvh.occluded(o, dir, max_dist)
                                })
                                .count();
                            1.0 - hits as f32 / dirs.len() as f32
                        })
                        .collect::<Vec<f32>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("ao iş parçacığı"))
            .collect()
    });

    let flat: Vec<f32> = results.into_iter().flatten().collect();
    let mut out = Vec::with_capacity(parts.len());
    let mut k = 0;
    for p in parts {
        out.push(flat[k..k + p.positions.len()].to_vec());
        k += p.positions.len();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(z: f32, size: f32) -> Vec<[V3; 3]> {
        let (a, b, c, d) = (
            [-size, -size, z],
            [size, -size, z],
            [size, size, z],
            [-size, size, z],
        );
        vec![[a, b, c], [a, c, d]]
    }

    #[test]
    fn bvh_matches_brute_force() {
        // Rastgele ama belirli üçgenler; BVH ile kaba kuvvet aynı cevabı vermeli.
        let mut seed = 12345u32;
        let mut rnd = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed as f32 / u32::MAX as f32) * 2.0 - 1.0
        };
        let tris: Vec<[V3; 3]> = (0..300)
            .map(|_| {
                let c = [rnd(), rnd(), rnd()];
                [0, 1, 2].map(|_| add(c, [rnd() * 0.1, rnd() * 0.1, rnd() * 0.1]))
            })
            .collect();
        let bvh = Bvh::build(tris.clone());
        for _ in 0..500 {
            let o = [rnd(), rnd(), rnd()];
            let d = normalize([rnd(), rnd(), rnd()]);
            let brute = tris.iter().any(|t| ray_tri(o, d, t, 0.7));
            assert_eq!(bvh.occluded(o, d, 0.7), brute);
        }
    }

    #[test]
    fn open_plane_is_lit_and_covered_plane_is_dark() {
        let make = |tris: Vec<[V3; 3]>| {
            let mut p = ObjPart::default();
            for t in tris {
                let base = p.positions.len() as u32;
                p.positions.extend(t);
                p.normals.extend([[0.0, 0.0, 1.0]; 3]);
                p.indices.extend([base, base + 1, base + 2]);
            }
            p
        };
        // Tek düzlem: üstü açık -> görünürlük 1.
        let floor = make(quad(0.0, 1.0));
        let ao = bake(&[&floor], 32, 0.5);
        assert!(ao[0].iter().all(|&v| v > 0.99), "{:?}", ao[0]);

        // Üstüne 1 cm yükseklikte geniş bir kapak: yarım kürenin çoğu kapalı.
        let mut covered = make(quad(0.0, 0.2));
        covered
            .normals
            .iter_mut()
            .for_each(|n| *n = [0.0, 0.0, 1.0]);
        let lid = make(quad(0.01, 2.0));
        let ao = bake(&[&covered, &lid], 32, 0.5);
        assert!(ao[0].iter().all(|&v| v < 0.2), "{:?}", ao[0]);
    }
}
