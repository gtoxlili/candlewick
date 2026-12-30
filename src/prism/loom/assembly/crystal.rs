//! A small cut of gold with nearest-neighbour bonds and scored edges.

use super::*;

// Cuboctahedral section through a face-centred cubic lattice. Integer
// coordinates count half a unit cell; neighbours differ by (±1,±1,0)
// or a permutation thereof.
fn in_cut([x, y, z]: [i32; 3], n: i32) -> bool {
    let d = x.abs() + y.abs() + z.abs();
    d % 2 == 0 && d <= 2 * n && x.abs().max(y.abs()).max(z.abs()) <= n
}
fn sites(n: i32) -> impl Iterator<Item = [i32; 3]> {
    (-n..=n)
        .flat_map(move |x| (-n..=n).flat_map(move |y| (-n..=n).map(move |z| [x, y, z])))
        .filter(move |&p| in_cut(p, n))
}
fn neighbours(a: [i32; 3], n: i32) -> impl Iterator<Item = [i32; 3]> {
    // The opposite six are emitted by the other end of each segment.
    [[-1, 1, 0], [-1, -1, 0], [-1, 0, 1], [-1, 0, -1], [0, -1, 1], [0, -1, -1]]
        .into_iter()
        .map(move |v| std::array::from_fn(|k| a[k] + v[k]))
        .filter(move |&p| in_cut(p, n))
}
pub(super) fn crystal(j: &mut Lathe) {
    const N: i32 = 4;
    let cell = 0.315 / N as f32;
    let p = |[x, y, z]: [i32; 3]| {
        V(x as f32, y as f32, z as f32).pitch((-0.225_f32).sin_cos()).yaw((0.152_f32).sin_cos())
            * cell
    };
    let metal = V(1., 0.53, 0.08);
    let leaf = V(1., 0.87, 0.49);
    for (i, a) in sites(N).enumerate() {
        let v = p(a);

        let boundary = a.iter().filter(|q| q.abs() == N).count();
        let skin = boundary > 0 || a.iter().map(|x| x.abs()).sum::<i32>() == N * 2;

        let gold = metal.blend(leaf, hash(i as u32 * 8391));
        for b in neighbours(a, N) {
            let t = p(b);
            let axis: [i32; 3] = std::array::from_fn(|k| (a[k] + b[k]).abs());
            let side = axis.contains(&(2 * N));
            let facet = axis.iter().sum::<i32>() == 4 * N;
            let edge = side || facet;
            let k = if side && facet {
                1.43
            } else if edge {
                0.19
            } else {
                0.023
            };
            j.wire(v, t, gold * k);
            if side && facet {
                let tangent = (v + t) * 0.5;
                for h in 0..18 {
                    let phase = h as f32 / 18.;
                    let pt = v.blend(t, phase);
                    j.wire(
                        pt,
                        pt + tangent * 0.034,
                        if h % 3 == 0 { leaf * 0.74 } else { GOLD * 0.21 },
                    );
                }
                j.wire(v * 1.041, t * 1.041, AQUA * 0.29);
            }
            if edge {
                for n in 0..19 {
                    let a = v.blend(t, n as f32 / 19.);
                    j.fleck(a * 1.045, leaf * 0.31);
                }
                j.wire(v * 0.92, t * 0.92, metal * 0.22);
            }
        }
        let glow = V(1., 0.47, 0.065);
        if skin {
            let rad = if boundary >= 2 { 0.0289 } else { 0.0125 };
            sphere(j, v, rad, glow);
        } else {
            j.dot(v, 0.012, gold * 0.21);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    #[test]
    fn the_four_shell_cut_has_309_sites_and_complete_interior_coordination() {
        let points: BTreeSet<_> = sites(4).collect();
        assert_eq!(points.len(), 309);
        let mut bonds = BTreeSet::new();
        let mut counts = BTreeMap::new();
        for a in points.iter().copied() {
            for b in neighbours(a, 4) {
                assert!(points.contains(&b));
                assert_eq!(a.iter().zip(b).map(|(x, y)| (x - y).pow(2)).sum::<i32>(), 2);
                assert!(bonds.insert((a.min(b), a.max(b))));
                *counts.entry(a).or_insert(0) += 1;
                *counts.entry(b).or_insert(0) += 1;
            }
        }
        for inner in sites(3) {
            assert_eq!(counts[&inner], 12);
        }
        assert_eq!(counts[&[0, 4, 4]], 5);
    }
}
