//! Kolun anatomik duruşu (15 Ara 2026): BT'deki kol (dirsek kıvrık, ön kol nötr, parmaklar kıvrık) HRA derisindeki
//! duruşa (anatomik: avuç önde, parmaklar açık) gerçek eklemlerle getirilir.
//!
//! Zincir: omuz (bilye) -> dirsek (epikondiller arası eksen) -> radiusun ulna etrafında dönmesi (radius başı - ulna
//! başı ekseni; pronasyon/supinasyon) -> bilek (iki eksen) -> parmaklar (boğum boğum). Önceki `arm::fit` ön kolu tek
//! parça çeviriyor, avuç yönünü işaretsiz bir düzlem normalinden buluyordu: sol el 180° ters duruyordu.
//! Hedef: derideki beş parmak ucu (bilekten uzaklığın yerel en büyükleri; baş parmak en yukarıdaki).

use crate::arm::{about, pca, rot_axis, rot_between, SkinField};
use crate::icp::{dist2, Similarity, V3};
use crate::obj::ObjPart;
use anyhow::{ensure, Context, Result};

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: V3, s: f64) -> V3 {
    a.map(|v| v * s)
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn norm(a: V3) -> V3 {
    mul(a, 1.0 / dot(a, a).sqrt().max(1e-12))
}
fn mean(p: &[V3]) -> V3 {
    mul(p.iter().fold([0.0; 3], |s, q| add(s, *q)), 1.0 / p.len().max(1) as f64)
}
fn matmul(a: [[f64; 3]; 3], b: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    [0, 1, 2].map(|i| [0, 1, 2].map(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}
/// Dönmenin yön vektörüne etkisi.
fn turn(t: &Similarity, v: V3) -> V3 {
    norm(sub(t.apply(v), t.apply([0.0; 3])))
}
/// Sütunları x, y, z olan dik matris.
fn basis(x: V3, y: V3) -> [[f64; 3]; 3] {
    let z = cross(x, y);
    [0, 1, 2].map(|i| [x[i], y[i], z[i]])
}
fn transpose(a: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    [0, 1, 2].map(|i| [a[0][i], a[1][i], a[2][i]])
}
/// `v`'nin `n`'ye dik bileşeni (birim).
fn flat(v: V3, n: V3) -> V3 {
    norm(sub(v, mul(n, dot(v, n))))
}

fn points(p: &ObjPart, t: &Similarity, n: usize) -> Vec<V3> {
    let step = p.positions.len().div_ceil(n).max(1);
    p.positions.iter().step_by(step).map(|q| t.apply(q.map(f64::from))).collect()
}

/// Eksen boyunca uçtaki `len` metrelik kısmın merkezi (`dir` yönündeki uç).
fn end_center(p: &[V3], dir: V3, len: f64) -> V3 {
    let m = p.iter().map(|q| dot(*q, dir)).fold(f64::NEG_INFINITY, f64::max);
    mean(&p.iter().copied().filter(|q| dot(*q, dir) > m - len).collect::<Vec<_>>())
}

/// Derideki parmak uçları: baş parmak, sonra işaretten serçeye.
pub fn fingertips(skin: &[V3], shoulder: V3, left: bool) -> Result<[V3; 5]> {
    let sg = if left { 1.0 } else { -1.0 };
    // Kol yana açık: omuzdan en uzak yan nokta bir parmak ucu.
    let side: Vec<V3> = skin
        .iter()
        .copied()
        .filter(|q| (q[0] - shoulder[0]) * sg > 0.13 && q[1] < shoulder[1] && dist2(*q, shoulder) < 0.9f64.powi(2))
        .collect();
    let far = *side
        .iter()
        .max_by(|a, b| dist2(**a, shoulder).total_cmp(&dist2(**b, shoulder)))
        .context("kol derisi yok")?;
    let d = norm(sub(shoulder, far));
    let wrist = mean(
        &side
            .iter()
            .copied()
            .filter(|q| {
                let v = sub(*q, far);
                let t = dot(v, d);
                (0.165..0.195).contains(&t) && dist2(v, mul(d, t)).sqrt() < 0.07
            })
            .collect::<Vec<_>>(),
    );
    let hand: Vec<(V3, f64)> = side
        .iter()
        .map(|q| (*q, dist2(*q, wrist).sqrt()))
        .filter(|(q, r)| (0.08..0.25).contains(r) && dot(sub(*q, wrist), d) < 0.0)
        .collect();
    let mut tips: Vec<V3> = Vec::new();
    let mut order: Vec<usize> = (0..hand.len()).collect();
    order.sort_by(|a, b| hand[*b].1.total_cmp(&hand[*a].1));
    for i in order {
        let (q, r) = hand[i];
        if tips.iter().all(|t| dist2(*t, q) > 0.014f64.powi(2))
            && side.iter().all(|p| dist2(*p, q) > 0.014f64.powi(2) || dist2(*p, wrist).sqrt() <= r + 1e-9)
        {
            tips.push(q);
        }
    }
    ensure!(tips.len() == 5, "deride {} parmak ucu bulundu: {tips:.3?}, bilek {wrist:.3?}, uç {far:.3?}, omuz {shoulder:.3?}", tips.len());
    tips.sort_by(|a, b| b[1].total_cmp(&a[1]));
    let thumb = tips.remove(0);
    tips.sort_by(|a, b| (b[0] * sg).total_cmp(&(a[0] * sg)));
    Ok([thumb, tips[0], tips[1], tips[2], tips[3]])
}

/// Kaynaklanmış ağda `start` köşelerinden kenar boyunca uzaklık.
fn geodesic(pos: &[V3], idx: &[u32], start: &[usize]) -> Vec<f64> {
    let mut nb: Vec<Vec<u32>> = vec![Vec::new(); pos.len()];
    for t in idx.chunks_exact(3) {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            nb[a as usize].push(b);
            nb[b as usize].push(a);
        }
    }
    let mut d = vec![f64::INFINITY; pos.len()];
    let mut heap = std::collections::BinaryHeap::new();
    for &s in start {
        d[s] = 0.0;
        heap.push((std::cmp::Reverse(0u64), s));
    }
    while let Some((std::cmp::Reverse(k), a)) = heap.pop() {
        let da = f64::from_bits(k);
        if da > d[a] {
            continue;
        }
        for &b in &nb[a] {
            let b = b as usize;
            let v = da + dist2(pos[a], pos[b]).sqrt();
            if v < d[b] {
                d[b] = v;
                heap.push((std::cmp::Reverse(v.to_bits()), b));
            }
        }
    }
    d
}

/// Tek ağ halindeki falankslar: boy boyunca uzaklık ve eklem merkezleri.
struct Finger {
    pos: Vec<V3>,
    along: Vec<f64>,
    /// Eklemlerin `along` değerleri (uçlar dahil) ve merkezleri.
    cuts: Vec<f64>,
    joints: Vec<V3>,
    length: f64,
}

fn finger(p: &ObjPart, base: &Similarity, head: V3, thumb: bool) -> Finger {
    let pos: Vec<V3> = p.positions.iter().map(|q| base.apply(q.map(f64::from))).collect();
    let mut near: Vec<usize> = (0..pos.len()).collect();
    near.sort_by(|a, b| dist2(pos[*a], head).total_cmp(&dist2(pos[*b], head)));
    let mut along = geodesic(&pos, &p.indices, &near[..(pos.len() / 100).max(1)]);
    let max = along.iter().copied().filter(|v| v.is_finite()).fold(0.0, f64::max);
    for v in &mut along {
        *v = v.min(max);
    }
    // Falanks boylarının yaklaşık oranı (orantılar genel anatomi; bu kadında ölçülmedi).
    let frac: &[f64] = if thumb { &[0.0, 0.56, 1.0] } else { &[0.0, 0.49, 0.78, 1.0] };
    let center = |g: f64| {
        let w = 0.04 * max;
        mean(
            &pos.iter()
                .zip(&along)
                .filter(|(_, a)| (**a - g).abs() < w)
                .map(|(q, _)| *q)
                .collect::<Vec<_>>(),
        )
    };
    let cuts: Vec<f64> = frac.iter().map(|f| f * max).collect();
    let joints: Vec<V3> = cuts.iter().map(|g| center(*g)).collect();
    let length = joints.windows(2).map(|j| dist2(j[0], j[1]).sqrt()).sum();
    Finger { pos, along, cuts, joints, length }
}

pub struct ArmPose {
    pub upper: Similarity,
    pub ulna: Similarity,
    pub radius: Similarity,
    pub hand: Similarity,
    /// Baş parmak metakarpı (karpometakarpal eklem etrafında ayrıca döner).
    pub thumb_mc: Similarity,
    /// Parmak 1-5: proksimal falanksın dönüşümü ve açılmış ağın köşeleri (yerleştirilmiş).
    pub fingers: Vec<(Similarity, Vec<V3>)>,
    pub report: String,
}

/// `hand`: (ad, kemik), ad ör. `METACARPAL_3_LEFT`. `base`: omuz kuşağının dönüşümü.
#[allow(clippy::too_many_arguments)]
pub fn solve(
    hum: &ObjPart,
    uln: &ObjPart,
    rad: &ObjPart,
    hand: &[(&str, &ObjPart)],
    skin: &ObjPart,
    field: &SkinField,
    base: Similarity,
    left: bool,
) -> Result<ArmPose> {
    let side = if left { "LEFT" } else { "RIGHT" };
    let sg = if left { 1.0 } else { -1.0 };
    let get = |n: &str| {
        let k = format!("{n}_{side}");
        hand.iter().find(|h| h.0 == k).map(|h| h.1).with_context(|| format!("el kemiği yok: {k}"))
    };
    let (h, u, r) = (points(hum, &base, 20_000), points(uln, &base, 20_000), points(rad, &base, 20_000));
    let (hc, uc) = (mean(&h), mean(&u));
    let orient = |a: V3, d: V3| if dot(a, d) < 0.0 { mul(a, -1.0) } else { a };
    let au = orient(pca(&h).1[0], sub(uc, hc));
    let head = {
        let lo = h.iter().map(|q| dot(sub(*q, hc), au)).fold(f64::INFINITY, f64::min);
        mean(&h.iter().copied().filter(|q| dot(sub(*q, hc), au) < lo + 0.04).collect::<Vec<_>>())
    };
    // Dirsek ekseni: humerusun alt ucunun en geniş yönü, içten dışa (radius tarafı).
    let elbow = end_center(&h, au, 0.018);
    let hmax = h.iter().map(|q| dot(*q, au)).fold(f64::NEG_INFINITY, f64::max);
    let cond: Vec<V3> = h.iter().copied().filter(|q| dot(*q, au) > hmax - 0.035).collect();
    let far = |p: &[V3], c: V3| norm(sub(mean(p), c));
    let rhead = end_center(&r, mul(orient(pca(&r).1[0], far(&r, elbow)), -1.0), 0.008);
    let uhead = end_center(&u, orient(pca(&u).1[0], far(&u, elbow)), 0.008);
    let uprox = end_center(&u, mul(orient(pca(&u).1[0], far(&u, elbow)), -1.0), 0.03);
    let hinge = {
        let a = pca(&cond).1[0];
        orient(flat(a, au), sub(rhead, uprox))
    };
    let pron = norm(sub(uhead, rhead));
    let wrist = mean(&[points(get("LUNATE")?, &base, 500), points(get("SCAPHOID")?, &base, 500)].concat());
    let mut heads = Vec::new();
    for k in 1..=5 {
        let m = points(get(&format!("METACARPAL_{k}"))?, &base, 3000);
        let f = *m.iter().max_by(|a, b| dist2(**a, wrist).total_cmp(&dist2(**b, wrist))).unwrap();
        heads.push(mean(&m.iter().copied().filter(|q| dist2(*q, f) < 0.011f64.powi(2)).collect::<Vec<_>>()));
    }
    let mut fingers = Vec::new();
    for k in 1..=5 {
        fingers.push(finger(get(&format!("PHALANGE_HAND_{k}"))?, &base, heads[k - 1], k == 1));
    }
    let skin_pts: Vec<V3> = skin.positions.iter().map(|q| q.map(f64::from)).collect();
    let tips = fingertips(&skin_pts, head, left)?;

    let lat_w = norm(sub(heads[1], heads[4]));
    let dist_w = sub(mean(&heads[1..]), wrist);
    let dev = norm(cross(lat_w, dist_w));
    // Başlangıç: humerus ekseni ele doğru, dirsek ekseni yana.
    let lateral = [sg, 0.0, 0.0];
    let gu = norm(sub(mean(&tips[1..]), head));
    let r0 = matmul(basis(gu, flat(lateral, gu)), transpose(basis(au, hinge)));
    let af = norm(sub(uhead, elbow));
    // Ön kolu humerusla aynı doğrultuya getiren menteşe açısı.
    let (pf, pu) = (flat(af, hinge), flat(au, hinge));
    let straight = dot(cross(pf, pu), hinge).atan2(dot(pf, pu)).to_degrees();

    // x: omuz (3, derece; r0'dan sapma), menteşe, pronasyon, bilek bükme, bilek yana,
    // kol boyu (yüzde; HRA derisinin kolu bu kadının kemiklerinden biraz kısa).
    type X = [f64; 8];
    let chain = |x: &X| -> [Similarity; 4] {
        let rv = |a: V3, d: f64| rot_axis(a, d.to_radians());
        let rs = matmul(
            rv([1.0, 0.0, 0.0], x[0]),
            matmul(rv([0.0, 1.0, 0.0], x[1]), matmul(rv([0.0, 0.0, 1.0], x[2]), r0)),
        );
        let mut s = about(head, rs);
        let k = 1.0 + x[7] / 100.0;
        s.scale = k;
        s.trans = [0, 1, 2].map(|i| head[i] - k * dot(rs[i], head));
        let f = s.compose(&about(elbow, rv(hinge, x[3])));
        let p = f.compose(&about(rhead, rv(pron, x[4])));
        let w = p
            .compose(&about(wrist, rv(lat_w, x[5])))
            .compose(&about(wrist, rv(dev, x[6])));
        [s, f, p, w]
    };
    let few = |p: &[V3], n: usize| -> Vec<V3> { p.iter().copied().step_by(p.len().div_ceil(n).max(1)).collect() };
    let (sh, su, sr) = (few(&h, 250), few(&u, 250), few(&r, 250));
    let mut sw: Vec<V3> = Vec::new();
    for (n, p) in hand {
        if !n.starts_with("PHALANGE") && !n.starts_with("METACARPAL_1") {
            sw.extend(points(p, &base, 40));
        }
    }
    let parts = |x: &X| -> (f64, f64, f64) {
        let [s, f, p, w] = chain(x);
        let mv = |t: &Similarity, q: &[V3]| q.iter().map(|v| t.apply(*v)).collect::<Vec<V3>>();
        let skin = field.cost(&mv(&s, &sh), 0.010)
            + 4.0 * field.cost(&mv(&f, &su), 0.004)
            + 4.0 * field.cost(&mv(&p, &sr), 0.005)
            + 2.0 * field.cost(&mv(&w, &sw), 0.004)
            // Metakarp başları (merkez) derinin ortasına yakın: avuçtan taşıyorlardı.
            + 1.5 * field.cost(&mv(&w, &heads[1..]), 0.011);
        let wp = w.apply(wrist);
        let mut lm = 0.0;
        for k in 1..5 {
            let goal = add(tips[k], mul(norm(sub(wp, tips[k])), fingers[k].length * (1.0 + x[7] / 100.0) + 0.003));
            lm += dist2(w.apply(heads[k]), goal) / 4.0;
        }
        // Dirsek ekseni yana baksın (anatomik duruş), dirsek geriye kırılmasın, bilek rahat dursun.
        let hx = turn(&s, hinge);
        let ax = turn(&s, au);
        let dev_h = dot(hx, flat(lateral, ax)).clamp(-1.0, 1.0).acos().to_degrees();
        let bend = straight - x[3]; // işareti aşağıda: 0 = düz
        let flexion = bend * straight.signum();
        let prior = 1e-4
            * ((dev_h / 25.0).powi(2)
                + (x[5] / 45.0).powi(2)
                + (x[6] / 15.0).powi(2)
                + ((-flexion).max(0.0) / 3.0).powi(2)
                + (x[7] / 2.0).powi(2)
                + (x[7] / 4.0).powi(8)
                + ((x[4].abs() - 95.0).max(0.0) / 5.0).powi(2));
        (skin, lm, prior)
    };
    let cost = |x: &X| {
        let (a, b, c) = parts(x);
        a + b + c
    };
    // Başlangıçlar birbirinden bağımsız, paralel; seçim aşağıda sırayla (eşitlikte ilk kazanır).
    let starts = [-90.0, -45.0, 0.0, 45.0, 90.0];
    let found: Vec<(f64, X)> = crate::par::map(&starts, |_| 1, |&start| {
        let mut x: X = [0.0, 0.0, 0.0, straight - 15.0 * straight.signum(), start, 0.0, 0.0, 0.0];
        let mut c = cost(&x);
        let mut step = 16.0;
        while step > 0.2 {
            let mut better = false;
            for i in 0..8 {
                for d in [step, -step] {
                    let mut y = x;
                    y[i] += if i == 7 { d / 8.0 } else { d };
                    let cy = cost(&y);
                    if cy < c {
                        (x, c, better) = (y, cy, true);
                        break;
                    }
                }
            }
            if !better {
                step *= 0.5;
            }
        }
        (c, x)
    });
    let mut best: Option<(f64, X)> = None;
    let mut seen = Vec::new();
    for (start, (c, x)) in starts.iter().zip(found) {
        seen.push(format!("{start:+.0}°->{:.0}° ({:.1})", x[4], c.sqrt() * 1000.0));
        if best.is_none_or(|b| c < b.0) {
            best = Some((c, x));
        }
    }
    let x = best.unwrap().1;
    let [ts, tf, tp, tw] = chain(&x);
    let (skin_c, lm_c, _) = parts(&x);

    // Baş parmak: metakarpı trapezium ekleminde, uca doğru.
    let mc1 = points(get("METACARPAL_1")?, &base, 3000);
    let trap = mean(&points(get("TRAPEZIUM")?, &base, 1000));
    let b1 = {
        let mut q = mc1.clone();
        q.sort_by(|a, b| dist2(*a, trap).total_cmp(&dist2(*b, trap)));
        mean(&q[..(q.len() / 10).max(1)])
    };
    let d1 = norm(sub(tips[0], tw.apply(b1)));
    let t1 = about(tw.apply(b1), rot_between(turn(&tw, sub(heads[0], b1)), d1)).compose(&tw);

    let mut out = Vec::new();
    let mut gaps = Vec::new();
    for (k, f) in fingers.iter().enumerate() {
        let carry = if k == 0 { &t1 } else { &tw };
        let start = carry.apply(f.joints[0]);
        // Tırnak ucu payı 4 mm; doğrultu ilk boğumdan uca. Sonra parmak kökü çevresinde deri içine küçük dönme.
        let mut d = norm(sub(tips[k], start));
        {
            let line = |d: V3| (1..=8).map(|i| add(start, mul(d, f.length * i as f64 / 9.0))).collect::<Vec<_>>();
            let (a, b) = (flat([0.0, 0.0, 1.0], d), norm(cross(d, flat([0.0, 0.0, 1.0], d))));
            let d0 = d;
            let mut best = f64::INFINITY;
            for i in -8..=8 {
                for j in -8..=8 {
                    let t = |v: i32| (v as f64 * 1.5).to_radians().tan();
                    let e = norm(add(d0, add(mul(a, t(i)), mul(b, t(j)))));
                    let c = field.cost(&line(e), 0.009) + 1e-9 * (i * i + j * j) as f64;
                    if c < best {
                        (best, d) = (c, e);
                    }
                }
            }
        }
        let mut at = start;
        let mut seg = Vec::new();
        for j in 0..f.joints.len() - 1 {
            let axis = sub(f.joints[j + 1], f.joints[j]);
            let r = rot_between(turn(carry, axis), d);
            let mut t = about(carry.apply(f.joints[j]), r).compose(carry);
            let m = sub(at, t.apply(f.joints[j]));
            t.trans = add(t.trans, m);
            at = t.apply(f.joints[j + 1]);
            seg.push(t);
        }
        gaps.push(dist2(at, tips[k]).sqrt() * 1000.0);
        let placed = f
            .pos
            .iter()
            .zip(&f.along)
            .map(|(q, a)| {
                // Boğumda +-2,5 mm yumuşak geçiş.
                let mut p = seg[0].apply(*q);
                for j in 1..seg.len() {
                    let t = ((a - f.cuts[j]) / 0.005 + 0.5).clamp(0.0, 1.0);
                    let t = t * t * (3.0 - 2.0 * t);
                    let n = seg[j].apply(*q);
                    p = add(mul(p, 1.0 - t), mul(n, t));
                }
                p
            })
            .collect();
        out.push((seg[0].compose(&base), placed));
    }
    let outside = |t: &Similarity, p: &[V3]| field.outside(&p.iter().map(|v| t.apply(*v)).collect::<Vec<_>>()) * 100.0;
    let palm = norm(cross(turn(&tw, dist_w), turn(&tw, lat_w)));
    let report = format!(
        "duruş: kol ölçeği {:.3}, dirsek {:.0}° açıldı (kalan bükülme {:.0}°), pronasyon dönmesi {:+.0}°, bilek {:+.0}°/{:+.0}°, dirsek ekseni yana {:.0}°; \
         el düzlemi z {:+.2}; parmak başı hatası {:.1} mm, deri cezası {:.1} mm; deri dışı %: humerus {:.0}, ulna {:.0}, radius {:.0}, el {:.0}, parmak {:.0}; \
         uçtan fark mm {:.0?}; başlangıçlar {}",
        1.0 + x[7] / 100.0,
        x[3].abs(),
        (straight - x[3]) * straight.signum(),
        x[4],
        x[5],
        x[6],
        dot(turn(&ts, hinge), flat(lateral, turn(&ts, au))).clamp(-1.0, 1.0).acos().to_degrees(),
        palm[2],
        lm_c.sqrt() * 1000.0,
        skin_c.sqrt() * 1000.0,
        outside(&ts, &h),
        outside(&tf, &u),
        outside(&tp, &r),
        outside(&tw, &sw),
        outside(&Similarity::IDENTITY, &out.iter().flat_map(|f: &(Similarity, Vec<V3>)| f.1.clone()).collect::<Vec<_>>()),
        gaps,
        seen.join(", ")
    );
    Ok(ArmPose {
        upper: ts.compose(&base),
        ulna: tf.compose(&base),
        radius: tp.compose(&base),
        hand: tw.compose(&base),
        thumb_mc: t1.compose(&base),
        fingers: out,
        report,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Gerçek kemik + deri: `cargo test --release -p anatomy-prep -- --ignored arm_pose_real --nocapture`.
    /// Omuz kuşağı son hattın `frames.json`'ından; sonuç (dönüşümler, parmak köşeleri) `$OUT`'a JSON.
    #[test]
    #[ignore]
    fn arm_pose_real() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let bones = crate::bonehub::read_dir(&root.join("data/raw/bonehub-female")).unwrap();
        let parts = crate::cache::read_parts(&root.join("assets/debug/female-parts.bin")).unwrap();
        let s = parts.iter().find(|p| p.key == "HRA:VH_F_skin").unwrap();
        let skin = ObjPart { positions: s.positions.clone(), indices: s.indices.clone(), ..Default::default() };
        let field = SkinField::new(&skin);
        let fr: crate::frames::FramesFile =
            serde_json::from_slice(&std::fs::read(root.join("assets/debug/frames.json")).unwrap()).unwrap();
        let mut out = serde_json::Map::new();
        for left in [false, true] {
            let side = if left { "LEFT" } else { "RIGHT" };
            let find = |n: &str| &bones.iter().find(|b| b.name == format!("{n}_{side}")).unwrap().part;
            let g = fr.bones.iter().find(|b| b.key == format!("BH:SCAPULA_{side}")).unwrap();
            let base = Similarity { scale: g.scale, rot: g.rot, trans: g.trans };
            let hand: Vec<(&str, &ObjPart)> = bones
                .iter()
                .filter(|b| b.region == format!("HAND_{side}"))
                .map(|b| (b.name.as_str(), &b.part))
                .collect();
            let p = solve(find("HUMERUS"), find("ULNA"), find("RADIUS"), &hand, &skin, &field, base, left).unwrap();
            println!("{side}: {}", p.report);
            let js = |t: &Similarity| serde_json::json!({"scale": t.scale, "rot": t.rot, "trans": t.trans});
            for (k, t) in [("HUMERUS", p.upper), ("ULNA", p.ulna), ("RADIUS", p.radius), ("HAND", p.hand), ("MC1", p.thumb_mc)] {
                out.insert(format!("{k}_{side}"), js(&t));
            }
            for (k, f) in p.fingers.iter().enumerate() {
                let idx = &find(&format!("PHALANGE_HAND_{}", k + 1)).indices;
                out.insert(format!("F{}_{side}", k + 1), serde_json::json!({"v": f.1, "f": idx}));
            }
        }
        if let Ok(f) = std::env::var("OUT") {
            std::fs::write(f, serde_json::to_vec(&out).unwrap()).unwrap();
        }
    }
}
