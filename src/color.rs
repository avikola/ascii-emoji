//! Conversions between sRGB and Oklab. Averaging in Oklab keeps blends
//! perceptually even, so red and yellow meet at orange rather than brown.
use glam::Vec3;

fn to_linear(c: u8) -> f32 {
    static TABLE: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        std::array::from_fn(|i| {
            let c = i as f32 / 255.;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        })
    })[usize::from(c)]
}

fn to_srgb(c: f32) -> u8 {
    let c = c.clamp(0., 1.);
    let c = if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1. / 2.4) - 0.055
    };
    (c * 255.).round() as u8
}

/// Convert an sRGB colour to Oklab lightness and opponent axes.
pub fn oklab([r, g, b]: [u8; 3]) -> Vec3 {
    let [r, g, b] = [r, g, b].map(to_linear);
    let l = (0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    Vec3::new(
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    )
}

/// Convert Oklab back to sRGB, clipping colours outside the sRGB gamut.
pub fn srgb(lab: Vec3) -> [u8; 3] {
    let l = lab.x + 0.396_337_78 * lab.y + 0.215_803_76 * lab.z;
    let m = lab.x - 0.105_561_346 * lab.y - 0.063_854_17 * lab.z;
    let s = lab.x - 0.089_484_18 * lab.y - 1.291_485_5 * lab.z;
    let [l, m, s] = [l, m, s].map(|v| v * v * v);
    [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ]
    .map(to_srgb)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_blends_perceptually() {
        for c in [[0, 0, 0], [255, 255, 255], [244, 144, 12], [30, 200, 90]] {
            let back = srgb(oklab(c));
            assert!(c.iter().zip(back).all(|(&a, b)| a.abs_diff(b) <= 1));
        }
        let [r, g, b] = srgb((oklab([255, 0, 0]) + oklab([255, 255, 0])) / 2.);
        assert!(r > 240 && (120..200).contains(&g) && b < 40);
    }
}
