//! Smooth normals for a faceted model (moved from Rubirium's renderer, graphics library plan,
//! checkpoint 5; Rubirium's smooth look, smooth shading plan, checkpoint 3).
//!
//! A model written as a triangle soup has every triangle its own three corners, each carrying the
//! triangle's own normal, so a shader that lights by the vertex normal draws it faceted (Rubirium's
//! trees, shrubs, reef plants and whale bones). Here each corner takes the area-weighted
//! mean of the normals of the triangles that meet at its point instead, but only of those that bend
//! from its own triangle by no more than the crease angle (so the cut where a trunk meets its
//! crown stays sharp), and only within its own group (a leaf clump never rounds into the trunk or
//! into another clump, which collapse on their own as the leaves go).
//!
//! A model whose file already carries smooth normals keeps them: they were authored.

use std::collections::HashMap;

/// How close two corners must be to count as one point, in the model's units (a model is about
/// 1 tall): a rounding tolerance for corners written out separately, not a matter of taste.
const SAME_POINT: f64 = 1e-5;

/// Whether every triangle's three corners carry one normal (a faceted model).
pub fn is_faceted(normals: &[[f32; 3]]) -> bool {
    normals
        .chunks_exact(3)
        .all(|t| t[0] == t[1] && t[1] == t[2])
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

/// Each corner's smooth normal for the triangle soup `positions` (three corners a triangle) whose
/// corners carry `normals` (each triangle's own, which say which side is out), every corner in the
/// group `group(i)`, rounding bends up to `crease_deg`. A corner whose triangle has no area keeps
/// the normal it had. A model that isn't faceted keeps its own normals.
pub fn smooth_normals(
    positions: &[[f32; 3]],
    normals: &[[f32; 3]],
    group: impl Fn(usize) -> u32,
    crease_deg: f64,
) -> Vec<[f32; 3]> {
    debug_assert_eq!(positions.len(), normals.len());
    if !is_faceted(normals) || crease_deg <= 0.0 {
        return normals.to_vec();
    }
    let triangles = positions.len() / 3;
    // Each triangle's area-weighted normal (twice its area long), turned to the side its stored
    // normals say is out, and its unit normal.
    let weighted: Vec<[f64; 3]> = (0..triangles)
        .map(|t| {
            let p = |k: usize| positions[3 * t + k].map(f64::from);
            let n = cross(sub(p(1), p(0)), sub(p(2), p(0)));
            let stored = normals[3 * t].map(f64::from);
            if dot(n, stored) < 0.0 {
                n.map(|c| -c)
            } else {
                n
            }
        })
        .collect();
    let unit: Vec<Option<[f64; 3]>> = weighted
        .iter()
        .map(|&n| {
            let l = length(n);
            (l > 0.0).then(|| n.map(|c| c / l))
        })
        .collect();
    // The triangles meeting at each point of each group.
    let key = |i: usize| {
        let p = positions[i].map(|c| (f64::from(c) / SAME_POINT).round() as i64);
        (p, group(i))
    };
    let mut meeting: HashMap<([i64; 3], u32), Vec<usize>> = HashMap::new();
    for i in 0..triangles * 3 {
        meeting.entry(key(i)).or_default().push(i / 3);
    }
    let cos_crease = crease_deg.min(180.0).to_radians().cos();
    (0..positions.len())
        .map(|i| {
            let t = i / 3;
            let Some(own) = unit[t] else {
                return normals[i];
            };
            let mut sum = [0.0; 3];
            for &other in &meeting[&key(i)] {
                if let Some(n) = unit[other]
                    && (other == t || dot(own, n) >= cos_crease - 1e-9)
                {
                    sum = [
                        sum[0] + weighted[other][0],
                        sum[1] + weighted[other][1],
                        sum[2] + weighted[other][2],
                    ];
                }
            }
            let l = length(sum);
            if l > 0.0 {
                sum.map(|c| (c / l) as f32)
            } else {
                normals[i]
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A roof of two triangles meeting along a ridge at `angle_deg` from flat, each its own three
    /// corners with its own normal: corners 1 and 2 of each lie on the ridge.
    fn roof(angle_deg: f64) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
        let a = angle_deg.to_radians() / 2.0;
        let left = [-a.cos() as f32, a.sin() as f32, 0.0];
        let right = [a.cos() as f32, a.sin() as f32, 0.0];
        let ridge = |z: f32| [0.0, 0.0, z];
        let positions = vec![
            [left[0], -left[1], 0.0],
            ridge(1.0),
            ridge(0.0),
            [right[0], -right[1], 0.0],
            ridge(0.0),
            ridge(1.0),
        ];
        let mut normals = Vec::new();
        for t in positions.chunks_exact(3) {
            let p = |k: usize| t[k].map(f64::from);
            let mut n = cross(sub(p(1), p(0)), sub(p(2), p(0)));
            if n[1] < 0.0 {
                n = n.map(|c| -c);
            }
            let l = length(n);
            normals.extend([n.map(|c| (c / l) as f32); 3]);
        }
        (positions, normals)
    }

    #[test]
    fn a_gentle_ridge_rounds_and_a_sharp_one_stays() {
        let (positions, normals) = roof(30.0);
        let smooth = smooth_normals(&positions, &normals, |_| 0, 60.0);
        // The ridge's corners point straight up, shared by both sides; the outer corners keep
        // their own triangle's normal (only one triangle meets there).
        for i in [1, 2, 4, 5] {
            assert!((smooth[i][1] - 1.0).abs() < 1e-6, "{i}: {:?}", smooth[i]);
        }
        assert_eq!(smooth[0], normals[0]);
        assert_eq!(smooth[3], normals[3]);
        // Bent past the crease, the ridge stays sharp.
        let (positions, normals) = roof(100.0);
        assert_eq!(smooth_normals(&positions, &normals, |_| 0, 60.0), normals);
        // A crease of 0 keeps every edge sharp.
        let (positions, normals) = roof(30.0);
        assert_eq!(smooth_normals(&positions, &normals, |_| 0, 0.0), normals);
    }

    #[test]
    fn groups_never_round_into_each_other() {
        let (positions, normals) = roof(30.0);
        let apart = smooth_normals(&positions, &normals, |i| (i / 3) as u32, 60.0);
        assert_eq!(apart, normals, "each side its own group");
    }

    #[test]
    fn authored_smooth_normals_are_kept_and_the_side_is_the_stored_one() {
        let (positions, mut normals) = roof(30.0);
        normals[1] = [0.0, 1.0, 0.0];
        assert!(!is_faceted(&normals));
        assert_eq!(smooth_normals(&positions, &normals, |_| 0, 60.0), normals);
        // A model wound the other way round still comes out facing the side it says.
        let (mut positions, normals) = roof(30.0);
        positions.swap(1, 2);
        positions.swap(4, 5);
        let smooth = smooth_normals(&positions, &normals, |_| 0, 60.0);
        assert!(smooth.iter().all(|n| n[1] > 0.0));
        for n in smooth {
            let l = n.iter().map(|c| c * c).sum::<f32>().sqrt();
            assert!((l - 1.0).abs() < 1e-5);
        }
    }
}
