//! sRGB ↔ OKLab / OKLCH 的换算，公式照 CSS Color 4（Björn Ottosson 的矩阵）。
//! 只在主题加载时用（`oklch()`、`mix()`、区域色推导），画的时候只拿算好的 sRGB，所以用 f64 求准不求快。

/// OKLab 的 [L, a, b]。
pub type Lab = [f64; 3];

fn to_linear(c: f64) -> f64 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn to_gamma(c: f64) -> f64 {
    if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

/// sRGB 0–1 → OKLab。
pub fn from_srgb([r, g, b]: [f32; 3]) -> Lab {
    let [r, g, b] = [r, g, b].map(|c| to_linear(c as f64));
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    [
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    ]
}

/// OKLab → sRGB 0–1，不压色域（可能超出 0–1）。
fn to_srgb_raw([l0, a, b]: Lab) -> [f64; 3] {
    let l = (l0 + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m = (l0 - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s = (l0 - 0.0894841775 * a - 1.2914855480 * b).powi(3);
    [
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
    ]
    .map(to_gamma)
}

/// [L, C, H°] → OKLab。
pub fn from_lch([l, c, h]: [f64; 3]) -> Lab {
    let h = h.to_radians();
    [l, c * h.cos(), c * h.sin()]
}

/// OKLab → [L, C, H°]。
pub fn to_lch([l, a, b]: Lab) -> [f64; 3] {
    [l, a.hypot(b), b.atan2(a).to_degrees().rem_euclid(360.0)]
}

fn in_gamut(rgb: [f64; 3]) -> bool {
    rgb.iter().all(|c| (-1e-6..=1.0 + 1e-6).contains(c))
}

fn clip(rgb: [f64; 3]) -> [f64; 3] {
    rgb.map(|c| c.clamp(0.0, 1.0))
}

fn delta_e(a: Lab, b: Lab) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// OKLab → sRGB 0–1。超出 sRGB 的按 CSS Color 4 的色域映射：明度、色相不动，二分压彩度，
/// 直到"直接裁剪"和"压过的"差不到一个可察觉差（JND 0.02）就用裁剪的结果。
pub fn to_srgb(lab: Lab) -> [f32; 3] {
    const JND: f64 = 0.02;
    const EPS: f64 = 0.0001;
    let rgb = to_srgb_raw(lab);
    if in_gamut(rgb) {
        return clip(rgb).map(|c| c as f32);
    }
    let [l, c, h] = to_lch(lab);
    if l >= 1.0 {
        return [1.0; 3];
    }
    if l <= 0.0 {
        return [0.0; 3];
    }
    let clipped_of = |chroma: f64| {
        let cur = from_lch([l, chroma, h]);
        let clipped = clip(to_srgb_raw(cur));
        (cur, clipped)
    };
    let (cur, mut clipped) = clipped_of(c);
    if delta_e(from_srgb(clipped.map(|v| v as f32)), cur) < JND {
        return clipped.map(|v| v as f32);
    }
    let (mut min, mut max, mut min_in_gamut) = (0.0, c, true);
    while max - min > EPS {
        let chroma = (min + max) / 2.0;
        let cur = from_lch([l, chroma, h]);
        if min_in_gamut && in_gamut(to_srgb_raw(cur)) {
            min = chroma;
            continue;
        }
        clipped = clip(to_srgb_raw(cur));
        let e = delta_e(from_srgb(clipped.map(|v| v as f32)), cur);
        if e < JND {
            if JND - e < EPS {
                break;
            }
            min_in_gamut = false;
            min = chroma;
        } else {
            max = chroma;
        }
    }
    clipped.map(|v| v as f32)
}
