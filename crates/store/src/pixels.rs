//! Compare unscaled sRGB samples. The mask stores categories, never UI colours.
use anyhow::{Result, ensure};
use image::{GrayImage, RgbaImage};
use testudo_core::storybook::Policy;

const COUNTED: u8 = 1;
const SMOOTHED: u8 = 2;
const COLOUR: u8 = 3;

pub struct Diff {
    pub mask: GrayImage,
    pub passed: bool,
    pub summary: String,
}

// Convert the shortest decimal spelling to a rational before applying the
// inclusive limit. A denominator beyond u128 cannot cover even one pixel.
fn within(count: u64, total: u64, percent: f64) -> bool {
    if count == 0 {
        return true;
    }
    let text = percent.to_string();
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let Some(scale) = 10u128.checked_pow(fraction.len() as u32) else {
        return false;
    };
    let numerator = format!("{whole}{fraction}").parse::<u128>().unwrap_or_default();
    (u128::from(count) * 100)
        .checked_mul(scale)
        .is_some_and(|n| n <= numerator * u128::from(total))
}

pub fn compare(a: &RgbaImage, b: &RgbaImage, policy: Policy) -> Result<Diff> {
    let (w, h) = (a.width().max(b.width()), a.height().max(b.height()));
    ensure!(
        u64::from(w) * u64::from(h) <= 32_000_000,
        "comparison canvas exceeds 32 megapixels"
    );
    let mut mask = GrayImage::new(w, h);
    let mut counts = [0u64; 4];
    let threshold = policy.colour_threshold.unwrap_or_default();
    for (x, y, out) in mask.enumerate_pixels_mut() {
        let category = match (a.get_pixel_checked(x, y), b.get_pixel_checked(x, y)) {
            (None, None) => continue,
            (Some(p), Some(q)) if p == q => 0,
            (Some(_), Some(_))
                if policy.ignore_antialiasing == Some(true) && (smoothed(a, b, x, y) || smoothed(b, a, x, y)) =>
            {
                SMOOTHED
            }
            (Some(p), Some(q)) if threshold > 0. && distance(p.0, q.0) <= threshold => COLOUR,
            _ => COUNTED,
        };
        out[0] = category;
        counts[category as usize] += 1;
    }
    let total = counts.iter().sum::<u64>();
    let [same, changed, aa, colour] = counts;
    let raw = total - same;
    let limit = policy.max_diff_percent.unwrap_or_default();
    let passed = a.dimensions() == b.dimensions() && within(changed, total, limit);
    let verdict = if !passed {
        "Fail"
    } else if raw > 0 {
        "Pass (within tolerance)"
    } else {
        "Pass"
    };
    let percent = 100. * changed as f64 / total as f64;
    let summary = format!(
        "{verdict} · {}×{} vs {}×{} · raw {raw} · ignored AA {aa}, colour {colour} · counted {changed}/{total} ({percent:.4}%, limit {limit}%)",
        a.width(),
        a.height(),
        b.width(),
        b.height()
    );
    Ok(Diff { mask, passed, summary })
}

fn neighbours(x: u32, y: u32) -> impl Iterator<Item = (u32, u32)> {
    (x.saturating_sub(1)..=x + 1)
        .flat_map(move |i| (y.saturating_sub(1)..=y + 1).map(move |j| (i, j)))
        .filter(move |p| *p != (x, y))
}

fn uniform(img: &RgbaImage, x: u32, y: u32) -> bool {
    let Some(p) = img.get_pixel_checked(x, y) else {
        return false;
    };
    neighbours(x, y)
        .filter(|&(i, j)| img.get_pixel_checked(i, j) == Some(p))
        .take(3)
        .count()
        == 3
}

fn brightness([r, g, b, a]: [u8; 4]) -> i64 {
    (299 * i64::from(r) + 587 * i64::from(g) + 114 * i64::from(b) - 255000) * i64::from(a)
}

// Intensity slope heuristic (Vyšniauskas, 2009): an intermediate edge pixel
// must have a nearby flat extreme in both renders.
fn smoothed(a: &RgbaImage, b: &RgbaImage, x: u32, y: u32) -> bool {
    let mid = brightness(a[(x, y)].0);
    let mut low = (mid, x, y);
    let mut high = low;
    let mut equal = 0;
    for (i, j) in neighbours(x, y) {
        let Some(p) = a.get_pixel_checked(i, j) else { continue };
        let value = brightness(p.0);
        if value == mid {
            equal += 1;
        }
        if value < low.0 {
            low = (value, i, j);
        }
        if value > high.0 {
            high = (value, i, j);
        }
    }
    equal <= 2
        && low.0 < mid
        && high.0 > mid
        && [low, high]
            .iter()
            .any(|&(_, i, j)| uniform(a, i, j) && uniform(b, i, j))
}

// Björn Ottosson's linear sRGB -> OKLab transform.
fn lab([r, g, b, a]: [u8; 4], background: f64) -> [f64; 3] {
    let alpha = f64::from(a) / 255.;
    let [r, g, b] = [r, g, b].map(|c| {
        let c = f64::from(c) / 255.;
        let linear = if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        };
        linear * alpha + background * (1. - alpha)
    });
    // Rounded matrix coefficients introduce a tiny chroma on the neutral
    // axis, which would put black-to-white just above the inclusive limit.
    if r == g && g == b {
        return [r.cbrt(), 0., 0.];
    }
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    [
        0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
    ]
}

fn distance(p: [u8; 4], q: [u8; 4]) -> f64 {
    let over = |bg| {
        let [l, a, b] = lab(p, bg);
        let [m, c, d] = lab(q, bg);
        (l - m).abs() + (a - c).hypot(b - d)
    };
    if p[3] == 255 && q[3] == 255 {
        over(0.)
    } else {
        over(0.).max(over(1.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn inclusive_limit_and_unmatched_edges() {
        let a = RgbaImage::new(320, 80);
        let mut b = a.clone();
        let policy = Policy {
            max_diff_percent: Some(0.1),
            ..Default::default()
        };
        for x in 0..25 {
            b[(x, 0)][0] = 1;
        }
        assert!(compare(&a, &b, policy).unwrap().passed);
        assert!(!compare(&a, &b, Policy::default()).unwrap().passed);
        b[(25, 0)][3] = 1;
        assert!(!compare(&a, &b, policy).unwrap().passed);
        assert!(within(10, 10000, 0.1));
        assert!(within(29, 10000, 0.29));
        let diff = compare(
            &a,
            &RgbaImage::new(321, 80),
            Policy {
                max_diff_percent: Some(100.),
                ..policy
            },
        )
        .unwrap();
        assert!(!diff.passed);
        assert_eq!(diff.mask.iter().filter(|&&v| v == COUNTED).count(), 80);
    }

    #[test]
    fn neutral_axis_and_solid_edges() {
        let black = Rgba([0, 0, 0, 255]);
        let white = Rgba([255; 4]);
        assert_eq!(distance(black.0, white.0), 1.);
        let left = RgbaImage::from_fn(8, 8, |x, _| if x < 4 { black } else { white });
        let right = RgbaImage::from_fn(8, 8, |x, _| if x < 5 { black } else { white });
        let policy = Policy {
            ignore_antialiasing: Some(true),
            ..Default::default()
        };
        for (limit, expected) in [(0., COUNTED), (0.999, COUNTED), (1., COLOUR)] {
            let diff = compare(
                &left,
                &right,
                Policy {
                    colour_threshold: Some(limit),
                    ..policy
                },
            )
            .unwrap();
            assert_eq!(diff.mask.iter().filter(|&&v| v == expected).count(), 8);
            assert_eq!(diff.passed, expected == COLOUR);
        }
    }

    #[test]
    fn classify_once_in_either_direction() {
        let a = RgbaImage::from_fn(7, 7, |x, _| Rgba([if x < 3 { 0 } else { 255 }, 0, 0, 255]));
        let mut b = a.clone();
        b[(3, 3)][0] = 250;
        b[(5, 4)][0] = 250;
        b[(5, 5)][3] = 0;
        let threshold = distance(a[(5, 4)].0, b[(5, 4)].0);
        let policy = Policy {
            colour_threshold: Some(threshold),
            ignore_antialiasing: Some(true),
            ..Default::default()
        };
        let diff = compare(&a, &b, policy).unwrap();
        assert_eq!(diff.mask, compare(&b, &a, policy).unwrap().mask);
        assert_eq!(diff.mask[(3, 3)][0], SMOOTHED);
        assert_eq!(diff.mask[(5, 4)][0], COLOUR);
        assert_eq!(diff.mask[(5, 5)][0], COUNTED);
        assert_eq!(distance([0; 4], [255, 0, 0, 0]), 0.);
    }
}
