//! The colour grade (wgpu renderer plan, checkpoint 13; three's lab post.ts `gradeColor` and
//! `buildGradingLut`): display colours, after tone mapping, given a gentle S-curve of contrast,
//! a saturation round their luma, and warmth (highlights toward amber, shadows a touch toward
//! blue). The output pass applies it through a 32³ table, as the lab's `lut3D` does. Pure, so the
//! table is held to the lab's own numbers without a GPU.

/// A grade's three settings (a render tier's `post.grading`). Neutral is 0, 0, 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grade {
    pub warmth: f64,
    pub contrast: f64,
    pub saturation: f64,
}

/// The grade's table's size on each axis (post.ts `LUT_SIZE`; output.wesl's `GRADE_SIZE`).
pub const GRADE_SIZE: u32 = 32;

/// Rec. 709 luma weights, for the grade's saturation and warmth.
const LUMA: [f64; 3] = [0.2126, 0.7152, 0.0722];

/// How the warmth moves each channel (post.ts's `warm`).
const WARM: [f64; 3] = [0.07, 0.02, -0.07];

fn smooth(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// One display colour (0 to 1) through the grade (post.ts `gradeColor`).
pub fn grade_color(rgb: [f64; 3], grade: &Grade) -> [f64; 3] {
    let curved = rgb.map(|x| x + grade.contrast * (x * x * (3.0 - 2.0 * x) - x));
    let luma = curved[0] * LUMA[0] + curved[1] * LUMA[1] + curved[2] * LUMA[2];
    let highlight = smooth(0.25, 1.0, luma);
    let mut out = [0.0; 3];
    for c in 0..3 {
        let saturated = luma + (curved[c] - luma) * grade.saturation;
        let shift = grade.warmth * WARM[c] * (highlight - 0.35 * (1.0 - highlight));
        out[c] = (saturated + shift).clamp(0.0, 1.0);
    }
    out
}

/// The grade as a `size`³ RGBA table, red fastest, then green, then blue, 8 bits a channel
/// (post.ts `buildGradingLut`).
pub fn grade_table(grade: &Grade, size: u32) -> Vec<u8> {
    let last = f64::from(size.max(2) - 1);
    let mut data = Vec::with_capacity((size * size * size * 4) as usize);
    for b in 0..size {
        for g in 0..size {
            for r in 0..size {
                let graded = grade_color(
                    [
                        f64::from(r) / last,
                        f64::from(g) / last,
                        f64::from(b) / last,
                    ],
                    grade,
                );
                // JavaScript's `Math.round`: halves round up.
                data.extend(graded.map(|v| (v * 255.0 + 0.5).floor() as u8));
                data.push(255);
            }
        }
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lab High's grade (content/render/lab-high.jsonc).
    const LAB_HIGH: Grade = Grade {
        warmth: 0.12,
        contrast: 0.08,
        saturation: 1.05,
    };

    #[test]
    fn colours_are_graded_as_the_lab_grades_them() {
        // From the lab's own `gradeColor`, run in Node.
        let cases = [
            ([0.0, 0.0, 0.0], [0.0, 0.0, 0.002_940_000_000_000_000_3]),
            ([1.0, 1.0, 1.0], [1.0, 1.0, 0.9916]),
            (
                [0.5, 0.25, 0.75],
                [
                    0.505_737_373_868_120_7,
                    0.237_177_553_248_034_5,
                    0.781_194_876_131_879_3,
                ],
            ),
            (
                [0.2, 0.6, 0.1],
                [
                    0.177_554_881_235_452,
                    0.609_938_904_352_986_3,
                    0.075_377_345_964_547_98,
                ],
            ),
        ];
        for (rgb, want) in cases {
            let ours = grade_color(rgb, &LAB_HIGH);
            for c in 0..3 {
                assert!(
                    (ours[c] - want[c]).abs() < 1e-15,
                    "{rgb:?}: {ours:?} vs {want:?}"
                );
            }
        }
        let neutral = Grade {
            warmth: 0.0,
            contrast: 0.0,
            saturation: 1.0,
        };
        assert_eq!(grade_color([0.3, 0.6, 0.9], &neutral), [0.3, 0.6, 0.9]);
    }

    #[test]
    fn the_table_is_the_labs_byte_for_byte() {
        let table = grade_table(&LAB_HIGH, GRADE_SIZE);
        assert_eq!(table.len(), 32 * 32 * 32 * 4);
        // The lab's `buildGradingLut` for Lab High, run in Node: its FNV-1a and three texels.
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for &byte in &table {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        assert_eq!(format!("{hash:016x}"), "65146ef13cc65f93");
        assert_eq!(&table[0..4], &[0, 0, 1, 255]);
        assert_eq!(&table[1000..1004], &[222, 54, 0, 255]);
        assert_eq!(&table[70000..70004], &[239, 12, 145, 255]);
    }
}
