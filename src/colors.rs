//! colors: `color-mix()`, `color()`, `light-dark()` and color-space math (approximated to sRGB).

use crate::css::{Rgba, parse_color, split_function, split_top};

#[cfg(feature = "css-extra")]
#[path = "cssx_color.rs"]
pub mod cssx_color; // css-extra: relative colors

type M3 = [[f32; 3]; 3];

fn mul(m: &M3, v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

const SRGB_TO_XYZ: M3 = [[0.4123908, 0.3575843, 0.1804808], [0.2126390, 0.7151687, 0.0721923], [0.0193308, 0.1191948, 0.9505322]];
const XYZ_TO_SRGB: M3 = [[3.2409699, -1.5373832, -0.4986108], [-0.9692436, 1.8759675, 0.0415551], [0.0556301, -0.2039770, 1.0569715]];
const P3_TO_XYZ: M3 = [[0.4865709, 0.2656677, 0.1982173], [0.2289746, 0.6917385, 0.0792869], [0.0000000, 0.0451134, 1.0439444]];
const A98_TO_XYZ: M3 = [[0.5766690, 0.1855582, 0.1882286], [0.2973450, 0.6273636, 0.0752915], [0.0270314, 0.0706889, 0.9913375]];
const R2020_TO_XYZ: M3 = [[0.6369580, 0.1446169, 0.1688810], [0.2627002, 0.6779981, 0.0593017], [0.0000000, 0.0280727, 1.0609851]];
const D50_TO_D65: M3 = [[0.9554734, -0.0230985, 0.0632593], [-0.0283697, 1.0099955, 0.0210414], [0.0123140, -0.0205077, 1.3303659]];
const D65_TO_D50: M3 = [[1.0479298, 0.0229469, -0.0501923], [0.0296278, 0.9904344, -0.0170738], [-0.0092430, 0.0150552, 0.7518743]];

fn srgb_decode(c: f32) -> f32 {
    let a = c.abs();
    let l = if a <= 0.04045 { a / 12.92 } else { ((a + 0.055) / 1.055).powf(2.4) };
    l.copysign(c)
}

fn srgb_encode(c: f32) -> f32 {
    let a = c.abs();
    let e = if a <= 0.0031308 { a * 12.92 } else { 1.055 * a.powf(1.0 / 2.4) - 0.055 };
    e.copysign(c)
}

fn lin3(c: [f32; 3]) -> [f32; 3] {
    [srgb_decode(c[0]), srgb_decode(c[1]), srgb_decode(c[2])]
}
fn enc3(c: [f32; 3]) -> [f32; 3] {
    [srgb_encode(c[0]), srgb_encode(c[1]), srgb_encode(c[2])]
}

fn xyz_to_rgb(xyz: [f32; 3]) -> [f32; 3] {
    enc3(mul(&XYZ_TO_SRGB, xyz))
}

// ---- OKLab / Lab / LCH helpers (operate on linear sRGB or XYZ)

fn lin_to_oklab(c: [f32; 3]) -> [f32; 3] {
    let l = (0.4122214708 * c[0] + 0.5363325363 * c[1] + 0.0514459929 * c[2]).cbrt();
    let m = (0.2119034982 * c[0] + 0.6806995451 * c[1] + 0.1073969566 * c[2]).cbrt();
    let s = (0.0883024619 * c[0] + 0.2817188376 * c[1] + 0.6299787005 * c[2]).cbrt();
    [
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    ]
}

fn oklab_to_lin(c: [f32; 3]) -> [f32; 3] {
    let l = (c[0] + 0.3963377774 * c[1] + 0.2158037573 * c[2]).powi(3);
    let m = (c[0] - 0.1055613458 * c[1] - 0.0638541728 * c[2]).powi(3);
    let s = (c[0] - 0.0894841775 * c[1] - 1.2914855480 * c[2]).powi(3);
    [
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
    ]
}

const D50: [f32; 3] = [0.96422, 1.0, 0.82521];

fn xyz50_to_lab(x: [f32; 3]) -> [f32; 3] {
    let f = |t: f32| if t > 216.0 / 24389.0 { t.cbrt() } else { (24389.0 / 27.0 * t + 16.0) / 116.0 };
    let (fx, fy, fz) = (f(x[0] / D50[0]), f(x[1] / D50[1]), f(x[2] / D50[2]));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

fn lab_to_xyz50(l: [f32; 3]) -> [f32; 3] {
    let fy = (l[0] + 16.0) / 116.0;
    let fx = fy + l[1] / 500.0;
    let fz = fy - l[2] / 200.0;
    let inv = |f: f32| if f.powi(3) > 216.0 / 24389.0 { f.powi(3) } else { (116.0 * f - 16.0) / (24389.0 / 27.0) };
    [inv(fx) * D50[0], inv(fy) * D50[1], inv(fz) * D50[2]]
}

fn rgb_to_hsl(c: [f32; 3]) -> [f32; 3] {
    let (r, g, b) = (c[0], c[1], c[2]);
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let l = (mx + mn) / 2.0;
    let d = mx - mn;
    if d.abs() < 1e-6 {
        return [0.0, 0.0, l * 100.0];
    }
    let s = if l > 0.5 { d / (2.0 - mx - mn) } else { d / (mx + mn) };
    let h = if mx == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if mx == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    [h * 60.0, s * 100.0, l * 100.0]
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [f32; 3] {
    let (s, l) = (s / 100.0, l / 100.0);
    let h = h.rem_euclid(360.0);
    let f = |n: f32| {
        let k = (n + h / 30.0) % 12.0;
        l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    [f(0.0), f(8.0), f(4.0)]
}

fn rgb_to_hwb(c: [f32; 3]) -> [f32; 3] {
    let hsl = rgb_to_hsl(c);
    let w = c[0].min(c[1]).min(c[2]);
    let b = 1.0 - c[0].max(c[1]).max(c[2]);
    [hsl[0], w * 100.0, b * 100.0]
}

fn hwb_to_rgb(h: f32, w: f32, b: f32) -> [f32; 3] {
    let (mut w, mut b) = (w / 100.0, b / 100.0);
    if w + b >= 1.0 {
        let g = w / (w + b);
        return [g, g, g];
    }
    let _ = (&mut w, &mut b);
    let rgb = hsl_to_rgb(h, 100.0, 50.0);
    rgb.map(|c| c * (1.0 - w - b) + w)
}

#[derive(Clone, Copy, PartialEq)]
enum Space {
    Srgb,
    SrgbLinear,
    Hsl,
    Hwb,
    Lab,
    Lch,
    Oklab,
    Oklch,
    Xyz,
    Xyz50,
}

impl Space {
    fn parse(s: &str) -> Option<Space> {
        Some(match s {
            "srgb" | "display-p3" | "a98-rgb" | "rec2020" | "prophoto-rgb" => Space::Srgb,
            "srgb-linear" => Space::SrgbLinear,
            "hsl" => Space::Hsl,
            "hwb" => Space::Hwb,
            "lab" => Space::Lab,
            "lch" => Space::Lch,
            "oklab" => Space::Oklab,
            "oklch" => Space::Oklch,
            "xyz" | "xyz-d65" => Space::Xyz,
            "xyz-d50" => Space::Xyz50,
            _ => return None,
        })
    }
    fn polar(self) -> bool {
        matches!(self, Space::Hsl | Space::Hwb | Space::Lch | Space::Oklch)
    }
    /// Index of the hue component.
    fn hue_index(self) -> usize {
        match self {
            Space::Hsl | Space::Hwb => 0,
            _ => 2,
        }
    }
    fn from_rgb(self, c: [f32; 3]) -> [f32; 3] {
        match self {
            Space::Srgb => c,
            Space::SrgbLinear => lin3(c),
            Space::Hsl => rgb_to_hsl(c),
            Space::Hwb => rgb_to_hwb(c),
            Space::Oklab => lin_to_oklab(lin3(c)),
            Space::Oklch => to_polar(lin_to_oklab(lin3(c))),
            Space::Lab => xyz50_to_lab(mul(&D65_TO_D50, mul(&SRGB_TO_XYZ, lin3(c)))),
            Space::Lch => to_polar(xyz50_to_lab(mul(&D65_TO_D50, mul(&SRGB_TO_XYZ, lin3(c))))),
            Space::Xyz => mul(&SRGB_TO_XYZ, lin3(c)),
            Space::Xyz50 => mul(&D65_TO_D50, mul(&SRGB_TO_XYZ, lin3(c))),
        }
    }
    fn to_rgb(self, c: [f32; 3]) -> [f32; 3] {
        match self {
            Space::Srgb => c,
            Space::SrgbLinear => enc3(c),
            Space::Hsl => hsl_to_rgb(c[0], c[1], c[2]),
            Space::Hwb => hwb_to_rgb(c[0], c[1], c[2]),
            Space::Oklab => enc3(oklab_to_lin(c)),
            Space::Oklch => enc3(oklab_to_lin(from_polar(c))),
            Space::Lab => xyz_to_rgb(mul(&D50_TO_D65, lab_to_xyz50(c))),
            Space::Lch => xyz_to_rgb(mul(&D50_TO_D65, lab_to_xyz50(from_polar(c)))),
            Space::Xyz => xyz_to_rgb(c),
            Space::Xyz50 => xyz_to_rgb(mul(&D50_TO_D65, c)),
        }
    }
}

fn to_polar(c: [f32; 3]) -> [f32; 3] {
    let ch = (c[1] * c[1] + c[2] * c[2]).sqrt();
    let h = if ch < 1e-4 { 0.0 } else { c[2].atan2(c[1]).to_degrees().rem_euclid(360.0) };
    [c[0], ch, h]
}

fn from_polar(c: [f32; 3]) -> [f32; 3] {
    let h = c[2].to_radians();
    [c[0], c[1] * h.cos(), c[1] * h.sin()]
}

fn lerp_hue(a: f32, b: f32, t: f32, method: &str) -> f32 {
    let (mut a, mut b) = (a.rem_euclid(360.0), b.rem_euclid(360.0));
    let d = b - a;
    match method {
        "longer" => {
            if d > 0.0 && d < 180.0 {
                a += 360.0;
            } else if d > -180.0 && d <= 0.0 {
                b += 360.0;
            }
        }
        "increasing" => {
            if b < a {
                b += 360.0;
            }
        }
        "decreasing" => {
            if a < b {
                a += 360.0;
            }
        }
        _ => {
            if d > 180.0 {
                a += 360.0;
            } else if d < -180.0 {
                b += 360.0;
            }
        }
    }
    (a + (b - a) * t).rem_euclid(360.0)
}

fn color_mix(args: &str, current: Rgba) -> Option<Rgba> {
    let parts = split_top(args, ',');
    if parts.len() != 3 {
        return None;
    }
    let toks = split_top(parts[0], ' ');
    if toks.first()?.to_ascii_lowercase() != "in" {
        return None;
    }
    let space = Space::parse(&toks.get(1)?.to_ascii_lowercase())?;
    let hue_method = match toks.get(2) {
        Some(m) if toks.get(3).is_some_and(|h| h.eq_ignore_ascii_case("hue")) => m.to_ascii_lowercase(),
        _ => "shorter".to_string(),
    };
    let item = |s: &str| -> Option<(Rgba, Option<f32>)> {
        let t = split_top(s, ' ');
        let mut pct = None;
        let mut col = None;
        for x in t {
            if let Some(p) = x.strip_suffix('%') {
                pct = Some(p.parse::<f32>().ok()?);
            } else {
                col = Some(parse_color(x, current)?);
            }
        }
        Some((col?, pct))
    };
    let (c1, p1) = item(parts[1])?;
    let (c2, p2) = item(parts[2])?;
    let (mut w1, mut w2) = match (p1, p2) {
        (None, None) => (50.0, 50.0),
        (Some(a), None) => (a, 100.0 - a),
        (None, Some(b)) => (100.0 - b, b),
        (Some(a), Some(b)) => (a, b),
    };
    let sum = w1 + w2;
    if sum <= 0.0 {
        return None;
    }
    let alpha_mul = if sum < 100.0 { sum / 100.0 } else { 1.0 };
    w1 /= sum;
    w2 /= sum;
    let a = space.from_rgb([c1.r, c1.g, c1.b]);
    let b = space.from_rgb([c2.r, c2.g, c2.b]);
    let alpha = c1.a * w1 + c2.a * w2;
    let mut out = [0.0f32; 3];
    let hi = space.hue_index();
    for i in 0..3 {
        if space.polar() && i == hi {
            continue;
        }
        // premultiplied interpolation
        out[i] = if alpha > 0.0 { (a[i] * c1.a * w1 + b[i] * c2.a * w2) / alpha } else { 0.0 };
    }
    if space.polar() {
        // achromatic inputs keep the other color's hue
        let (ha, hb) = (a[hi], b[hi]);
        out[hi] = lerp_hue(ha, hb, w2, &hue_method);
    }
    let rgb = space.to_rgb(out);
    Some(Rgba { r: rgb[0].clamp(0.0, 1.0), g: rgb[1].clamp(0.0, 1.0), b: rgb[2].clamp(0.0, 1.0), a: (alpha * alpha_mul).clamp(0.0, 1.0) })
}

fn comp(s: &str, pct_scale: f32) -> Option<f32> {
    let s = s.trim();
    if s.eq_ignore_ascii_case("none") {
        return Some(0.0);
    }
    if let Some(p) = s.strip_suffix('%') {
        return p.parse::<f32>().ok().map(|v| v / 100.0 * pct_scale);
    }
    s.parse::<f32>().ok()
}

/// `color(<space> c1 c2 c3 [/ alpha])`
fn color_fn(args: &str) -> Option<Rgba> {
    let (main, alpha) = match args.split_once('/') {
        Some((a, b)) => (a, comp(b, 1.0)?),
        None => (args, 1.0),
    };
    let toks: Vec<&str> = main.split_whitespace().collect();
    if toks.len() != 4 {
        return None;
    }
    let space = toks[0].to_ascii_lowercase();
    let c = [comp(toks[1], 1.0)?, comp(toks[2], 1.0)?, comp(toks[3], 1.0)?];
    let rgb = match space.as_str() {
        "srgb" => c,
        "srgb-linear" => enc3(c),
        "display-p3" => xyz_to_rgb(mul(&P3_TO_XYZ, lin3(c))),
        "a98-rgb" => {
            let d = |v: f32| v.abs().powf(563.0 / 256.0).copysign(v);
            xyz_to_rgb(mul(&A98_TO_XYZ, [d(c[0]), d(c[1]), d(c[2])]))
        }
        "rec2020" => {
            let d = |v: f32| {
                let (alpha, beta) = (1.09929682680944f32, 0.018053968510807f32);
                if v.abs() < beta * 4.5 { v / 4.5 } else { ((v.abs() + alpha - 1.0) / alpha).powf(1.0 / 0.45).copysign(v) }
            };
            xyz_to_rgb(mul(&R2020_TO_XYZ, [d(c[0]), d(c[1]), d(c[2])]))
        }
        "xyz" | "xyz-d65" => xyz_to_rgb(c),
        "xyz-d50" => xyz_to_rgb(mul(&D50_TO_D65, c)),
        _ => return None,
    };
    Some(Rgba { r: rgb[0].clamp(0.0, 1.0), g: rgb[1].clamp(0.0, 1.0), b: rgb[2].clamp(0.0, 1.0), a: alpha.clamp(0.0, 1.0) })
}

/// Colors the base parser does not know. `None` = not ours (fall through to the base parser);
/// `Some(None)` = ours but invalid.
pub fn parse_ext(t: &str, current: Rgba) -> Option<Option<Rgba>> {
    if t.len() < 9 || !t.ends_with(')') {
        return None;
    }
    // css-extra: relative color syntax
    #[cfg(feature = "css-extra")]
    if let Some(r) = cssx_color::parse_relative(t, current) {
        return Some(r);
    }
    let (name, args) = split_function(t)?;
    match name.as_str() {
        "color-mix" => Some(color_mix(args, current)),
        "color" => Some(color_fn(args)),
        "light-dark" => {
            let p = split_top(args, ',');
            Some(p.first().and_then(|c| parse_color(c, current)))
        }
        _ => None,
    }
}
