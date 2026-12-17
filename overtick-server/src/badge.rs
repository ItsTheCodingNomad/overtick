use std::f64::consts::{FRAC_2_PI, PI};

use simd_json::{OwnedValue as Value, prelude::*};

const I26: &str = "\n                          ";
const I28: &str = "\n                            ";
const I31: &str = "\n                               ";
const I35: &str = "\n                                   ";

type Paths = (String, String);
type Calc = fn(f64) -> Paths;

/// `(calc, flip rotation)` for badge types 1..=24.
const BADGE_PATHS: [(Calc, u16); 24] = [
    (t1, 0),
    (t2, 0),
    (t3, 180),
    (t4, 90),
    (t5, 45),
    (t6, 90),
    (t7, 90),
    (t8, 90),
    (t9, 180),
    (t10, 90),
    (t11, 90),
    (t12, 180),
    (t13, 180),
    (t14, 180),
    (t15, 180),
    (t16, 0),
    (t17, 0),
    (t18, 180),
    (t19, 180),
    (t20, 90),
    (t21, 45),
    (t22, 45),
    (t23, 90),
    (t24, 180),
];

/// Renders official `getBadgeSvg(badge, border)` byte-for-byte.
pub(crate) fn badge_svg(badge: &Value, border: bool) -> String {
    let color = |key| badge_color(badge.get(key));
    let (rotate, path1, path2) = badge_paths(badge);
    let r = if border { 48 } else { 52 };
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128" viewBox="0 0 100 100" shape-rendering="geometricPrecision">
                            <defs>
                                <clipPath id="clip">
                                    <circle cx="50" cy="50" r="{r}" />
                                    <!--<rect x="0" y="0" width="100" height="100"/>-->
                                </clipPath>
                            </defs>
                            <g transform="rotate({rotate} 50 50)">
                            <rect x="0" y="0" width="100" height="100" fill="{}" clip-path="url(#clip)"/>"#,
        color("color1")
    );
    svg += &format!(
        r#"<path d="{}" fill="{}" clip-path="url(#clip)"/>"#,
        escape(&path1),
        color("color2")
    );
    if let Some(path2) = path2 {
        svg += &format!(
            r#"<path d="{}" fill="{}" clip-path="url(#clip)"/>"#,
            escape(&path2),
            color("color3")
        );
    }
    if border {
        svg += r##"<circle cx="50" cy="50" r="47.5" fill="transparent" stroke="#000" stroke-width="5"></circle>"##;
    }
    svg + "</g></svg>"
}

/// Returns `(rotate, path1, path2)`; `path2` is `None` when official would skip it as falsy.
fn badge_paths(badge: &Value) -> (u16, String, Option<String>) {
    let Some(kind) = badge.get("type") else { return (0, String::new(), None) };
    if !kind.is_number() {
        let path2 = kind.get("path2").filter(|v| js_truthy(Some(v))).map(js_string);
        return (0, kind.get("path1").map_or_else(String::new, js_string), path2);
    }
    let idx = kind.cast_f64().filter(|t| t.fract() == 0.0 && (1.0..=24.0).contains(t));
    let Some(&(calc, flip)) = idx.and_then(|t| BADGE_PATHS.get(t as usize - 1)) else {
        return (0, String::new(), None);
    };
    let (path1, path2) = calc(js_number(badge.get("param")));
    let rotate = if js_truthy(badge.get("flip")) { flip } else { 0 };
    (rotate, path1, Some(path2).filter(|p| !p.is_empty()))
}

fn badge_color(value: Option<&Value>) -> String {
    if let Some(s) = value.and_then(ValueAsScalar::as_str)
        && s.len() == 7
        && s.starts_with('#')
        && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
    {
        return s.to_owned();
    }
    value
        .filter(|v| TypedScalarValue::is_number(*v))
        .and_then(ValueAsScalar::cast_f64)
        .filter(|n| *n >= 0.0 && n.fract() == 0.0 && *n < 80.0)
        .map_or_else(|| "#000000".to_owned(), |n| palette(n as usize))
}

fn palette(index: usize) -> String {
    const ROWS: [(f64, f64); 4] = [(0.6, 0.8), (0.7, 0.5), (0.4, 0.3), (0.5, 0.1)];
    let (s, l) = ROWS[(index / 20) % 4];
    match index % 20 {
        0 => hsl2rgb(0.0, 0.0, l),
        i => hsl2rgb((i - 1) as f64 * 360.0 / 19.0, s, l),
    }
}

fn hsl2rgb(h: f64, s: f64, l: f64) -> String {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let h_ = h / 60.0;
    let x = c * (1.0 - ((h_ % 2.0) - 1.0).abs());
    let (r, g, b) = match h_ as u8 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let ch = |v: f64| ((v + m) * 255.0 + 0.5).floor() as u8;
    format!("#{:02x}{:02x}{:02x}", ch(r), ch(g), ch(b))
}

/// lodash `_.escape`.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\'' => out += "&#39;",
            // lodash 3 `_.escape`, which official backend uses, also escapes the backtick.
            '`' => out += "&#96;",
            _ => out.push(c),
        }
    }
    out
}

fn js_truthy(value: Option<&Value>) -> bool {
    match value {
        None => false,
        Some(v) if v.is_null() => false,
        Some(v) => match (v.as_bool(), v.as_str(), v.cast_f64()) {
            (Some(b), ..) => b,
            (_, Some(s), _) => !s.is_empty(),
            (.., Some(n)) => n != 0.0 && !n.is_nan(),
            _ => true,
        },
    }
}

/// JS `ToNumber` for the numeric operands official feeds `param` into; strings become NaN.
fn js_number(value: Option<&Value>) -> f64 {
    match value {
        None => f64::NAN,
        Some(v) if v.is_null() => 0.0,
        Some(v) => v.as_bool().map(f64::from).or_else(|| v.cast_f64()).unwrap_or(f64::NAN),
    }
}

/// lodash `toString` for custom path values (arrays/objects collapse to empty).
fn js_string(value: &Value) -> String {
    match (value.as_str(), value.as_bool(), value.cast_f64()) {
        (Some(s), ..) => s.to_owned(),
        (_, Some(b), _) => b.to_string(),
        (.., Some(n)) => num(n),
        _ => String::new(),
    }
}

/// JS `Number.prototype.toString()`.
fn num(n: f64) -> String {
    if n == 0.0 {
        return "0".to_owned();
    }
    if n.is_infinite() {
        return if n > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    let abs = n.abs();
    if abs.is_nan() || (1e-6..1e21).contains(&abs) {
        return n.to_string();
    }
    let exp = format!("{n:e}");
    match exp.split_once('e') {
        Some((m, e)) if !e.starts_with('-') => format!("{m}e+{e}"),
        _ => exp,
    }
}

/// fdlibm `sin`, as V8 ships it; libm results differ from `Math.sin` in the last ulp.
fn sin(x: f64) -> f64 {
    if high_word(x) <= 0x3fe9_21fb {
        return k_sin(x, 0.0, false);
    }
    match rem_pio2(x) {
        None => x.sin(),
        Some((n, y0, y1)) => match n & 3 {
            0 => k_sin(y0, y1, true),
            1 => k_cos(y0, y1),
            2 => -k_sin(y0, y1, true),
            _ => -k_cos(y0, y1),
        },
    }
}

/// fdlibm `cos`, as V8 ships it.
fn cos(x: f64) -> f64 {
    match rem_pio2(x) {
        None => x.cos(),
        Some((n, y0, y1)) => match n & 3 {
            0 => k_cos(y0, y1),
            1 => -k_sin(y0, y1, true),
            2 => -k_cos(y0, y1),
            _ => k_sin(y0, y1, true),
        },
    }
}

fn high_word(x: f64) -> u32 {
    (x.to_bits() >> 32) as u32 & 0x7fff_ffff
}

fn k_sin(x: f64, y: f64, iy: bool) -> f64 {
    const S: [f64; 6] = [
        -0.16666666666666632,
        0.00833333333332249,
        -0.0001984126982985795,
        2.7557313707070068e-06,
        -2.5050760253406863e-08,
        1.58969099521155e-10,
    ];
    if high_word(x) < 0x3e40_0000 && x as i32 == 0 {
        return x;
    }
    let z = x * x;
    let v = z * x;
    let r = S[1] + z * (S[2] + z * (S[3] + z * (S[4] + z * S[5])));
    if !iy {
        return x + v * (S[0] + z * r);
    }
    x - ((z * (0.5 * y - v * r) - y) - v * S[0])
}

fn k_cos(x: f64, y: f64) -> f64 {
    const C: [f64; 6] = [
        0.0416666666666666,
        -0.001388888888887411,
        2.480158728947673e-05,
        -2.7557314351390663e-07,
        2.087572321298175e-09,
        -1.1359647557788195e-11,
    ];
    let ix = high_word(x);
    if ix < 0x3e40_0000 && x as i32 == 0 {
        return 1.0;
    }
    let z = x * x;
    let r = z * (C[0] + z * (C[1] + z * (C[2] + z * (C[3] + z * (C[4] + z * C[5])))));
    if ix < 0x3fd3_3333 {
        return 1.0 - (0.5 * z - (z * r - x * y));
    }
    let qx =
        if ix > 0x3fe9_0000 { 0.281_25 } else { f64::from_bits(u64::from(ix - 0x0020_0000) << 32) };
    (1.0 - qx) - ((0.5 * z - qx) - (z * r - x * y))
}

const PIO2: [(f64, f64); 3] = [
    (1.5707963267341256, 6.077100506506192e-11),
    (6.077100506303966e-11, 2.0222662487959506e-21),
    (2.0222662487111665e-21, 8.4784276603689e-32),
];

/// fdlibm `__ieee754_rem_pio2` for `|x| <= 2^19·π/2`; `None` beyond, where callers fall back to libm.
fn rem_pio2(x: f64) -> Option<(i32, f64, f64)> {
    let ix = high_word(x);
    if ix <= 0x3fe9_21fb {
        return Some((0, x, 0.0));
    }
    if ix > 0x4139_21fb {
        return None;
    }
    let (n, y0, y1) =
        if ix < 0x4002_d97c { rem_pio2_small(x.abs(), ix) } else { rem_pio2_medium(x.abs(), ix) };
    Some(if x < 0.0 { (-n, -y0, -y1) } else { (n, y0, y1) })
}

fn rem_pio2_small(t: f64, ix: u32) -> (i32, f64, f64) {
    let (z, (_, tail)) = match ix {
        0x3ff9_21fb => (t - PIO2[0].0 - PIO2[1].0, PIO2[1]),
        _ => (t - PIO2[0].0, PIO2[0]),
    };
    let y0 = z - tail;
    (1, y0, (z - y0) - tail)
}

fn rem_pio2_medium(t: f64, ix: u32) -> (i32, f64, f64) {
    let n = (t * FRAC_2_PI + 0.5) as i32;
    let f = f64::from(n);
    let mut r = t - f * PIO2[0].0;
    let mut w = f * PIO2[0].1;
    let j = ix >> 20;
    for (step, limit) in [(PIO2[1], 16), (PIO2[2], 49)] {
        if j.saturating_sub((high_word(r - w) >> 20) & 0x7ff) <= limit {
            break;
        }
        let prev = r;
        r = prev - f * step.0;
        w = f * step.1 - ((prev - r) - f * step.0);
    }
    let y0 = r - w;
    (n, y0, (r - y0) - w)
}

fn t1(p: f64) -> Paths {
    let vert = if p > 0.0 { p * 30.0 / 100.0 } else { 0.0 };
    let hor = if p < 0.0 { -p * 30.0 / 100.0 } else { 0.0 };
    (
        format!("M 50 {} L {} 50 H {} Z", num(100.0 - vert), num(hor), num(100.0 - hor)),
        format!("M {} 50 H {} L 50 {} Z", num(hor), num(100.0 - hor), num(vert)),
    )
}

fn t2(p: f64) -> Paths {
    let x = if p > 0.0 { p * 30.0 / 100.0 } else { 0.0 };
    let y = if p < 0.0 { -p * 30.0 / 100.0 } else { 0.0 };
    let (x, y, x2, y2) = (num(x), num(y), num(100.0 - x), num(100.0 - y));
    (
        format!("M {x} {y} L 50 50 L {x2} {y} V -1 H -1 Z"),
        format!("M {x} {y2} L 50 50 L {x2} {y2} V 101 H -1 Z"),
    )
}

/// `M 50 50 L <polar(angle - half)> L <polar(angle + half)>` around (50, 50), radius 100.
fn wedge(angle: f64, half: f64) -> String {
    let (a, b) = (angle - half, angle + half);
    format!(
        "M 50 50 L {} {} L {} {}",
        num(50.0 + 100.0 * cos(a)),
        num(50.0 + 100.0 * sin(a)),
        num(50.0 + 100.0 * cos(b)),
        num(50.0 + 100.0 * sin(b))
    )
}

fn t3(p: f64) -> Paths {
    let angle = PI / 4.0 + PI / 4.0 * (p + 100.0) / 200.0;
    let half = angle / 2.0;
    (
        format!("{} Z", wedge(-PI / 2.0, half)),
        format!("{} Z{I26}{}", wedge(PI / 2.0 + PI / 3.0, half), wedge(PI / 2.0 - PI / 3.0, half)),
    )
}

fn t4(p: f64) -> Paths {
    let p = p + 100.0;
    let y1 = 50.0 - p * 30.0 / 200.0;
    let y2 = num(50.0 + p * 30.0 / 200.0);
    let path2 = if p > 0.0 { format!("M 0 {} H 100 V {y2} H 0 Z", num(y1)) } else { String::new() };
    (format!("M 0 {y2} H 100 V 100 H 0 Z"), path2)
}

fn t5(p: f64) -> Paths {
    let p = p + 100.0;
    let x1 = num(50.0 - p * 10.0 / 200.0 - 10.0);
    let x2 = num(50.0 + p * 10.0 / 200.0 + 10.0);
    (format!("M {x1} 0 H {x2} V 100 H {x1} Z"), format!("M 0 {x1} H 100 V {x2} H 0 Z"))
}

fn bar(x: f64, width: f64) -> String {
    format!("M {} 0 H {} V 100 H {}", num(x - width), num(x + width), num(x - width))
}

fn t6(p: f64) -> Paths {
    let width = 5.0 + (p + 100.0) * 8.0 / 200.0;
    (bar(50.0, width), format!("{} Z{I26}{} Z", bar(20.0, width), bar(80.0, width)))
}

fn t7(p: f64) -> Paths {
    let w = 20.0 + p * 10.0 / 100.0;
    let (a, b) = (num(50.0 - w), num(30.0 - w));
    let (c, d) = (num(50.0 + w), num(70.0 + w));
    (
        "M 0 50 Q 25 30 50 50 T 100 50 V 100 H 0 Z".to_owned(),
        format!("M 0 {a} Q 25 {b} 50 {a} T 100 {a}{I28}V {c} Q 75 {d} 50 {c} T 0 {c} Z"),
    )
}

fn t8(p: f64) -> Paths {
    let y = p * 20.0 / 100.0;
    (
        "M 0 50 H 100 V 100 H 0 Z".to_owned(),
        format!("M 0 50 Q 50 {} 100 50 Q 50 {} 0 50 Z", num(y), num(100.0 - y)),
    )
}

fn chevron(y: f64, h: f64) -> String {
    let (y, yh) = (num(y), num(y + h));
    format!("M 50 {y} L 100 {yh} V 101 H 0 V {yh} Z")
}

fn t9(p: f64) -> Paths {
    let h = 70.0;
    let y1 = if p > 0.0 { p / 100.0 * 20.0 } else { 0.0 };
    let y2 = if p < 0.0 { 50.0 + p / 100.0 * 30.0 } else { 50.0 };
    (chevron(y1, h), chevron(y1 + y2, h))
}

fn t10(p: f64) -> Paths {
    let r = if p > 0.0 { 30.0 + p * 50.0 / 100.0 } else { 30.0 };
    let d = if p < 0.0 { 7.0 - p * 20.0 / 100.0 } else { 7.0 };
    let (rs, top, bottom) = (num(r), num(50.0 - r), num(50.0 + r));
    let (right, left) = (num(50.0 + d + r), num(50.0 - d - r));
    (
        format!("M {right} {top} A {rs} {rs} 0 0 0 {right} {bottom} H 101 V {top} Z"),
        format!("M {left} {top} A {rs} {rs} 0 0 1 {left} {bottom} H -1 V {top} Z"),
    )
}

fn t11(p: f64) -> Paths {
    let a1 = if p > 0.0 { 30.0 + p * 25.0 / 100.0 } else { 30.0 };
    let a2 = match p {
        _ if p > 0.0 => 30.0 + p * 25.0 / 100.0,
        _ if p < 0.0 => 30.0 - p * 50.0 / 100.0,
        _ => 30.0,
    };
    let x = 50.0 - 50.0 * cos(PI / 4.0);
    let y = 50.0 - 50.0 * sin(PI / 4.0);
    let (xs, ys, xr, yb) = (num(x), num(y), num(100.0 - x), num(100.0 - y));
    let (a1l, a1r, a2t, a2b) = (num(a1), num(100.0 - a1), num(a2), num(100.0 - a2));
    (
        format!(
            "M {xs} {ys} Q {a1l} 50 {xs} {yb} H 0 V {ys} Z{I26}M {xr} {ys} Q {a1r} 50 {xr} {yb} H 100 V {ys} Z"
        ),
        format!(
            "M {xs} {ys} Q 50 {a2t} {xr} {ys} V 0 H {xs} Z{I26}M {xs} {yb} Q 50 {a2b} {xr} {yb} V 100 H {xs} Z"
        ),
    )
}

fn t12(p: f64) -> Paths {
    let a1 = num(if p > 0.0 { 30.0 + p * 30.0 / 100.0 } else { 30.0 });
    let a2 = if p < 0.0 { 35.0 + p * 15.0 / 100.0 } else { 35.0 };
    (
        format!("M 0 {a1} H 100 V 100 H 0 Z"),
        format!(
            "M 0 {a1} H {} V 100 H 0 Z{I26}M 100 {a1} H {} V 100 H 100 Z",
            num(a2),
            num(100.0 - a2)
        ),
    )
}

fn t13(p: f64) -> Paths {
    let r = if p > 0.0 { 30.0 + p * 50.0 / 100.0 } else { 30.0 };
    let d = if p < 0.0 { 0.0 - p * 20.0 / 100.0 } else { 0.0 };
    let (rs, left) = (num(r), num(50.0 - r));
    (
        "M 0 0 H 50 V 100 H 0 Z".to_owned(),
        format!(
            "M {left} {} A {rs} {rs} 0 0 0 {} {} V 0 H {left} Z",
            num(50.0 - d - r),
            num(50.0 + r),
            num(50.0 - r - d)
        ),
    )
}

fn t14(p: f64) -> Paths {
    let a = PI / 4.0 + p * PI / 4.0 / 100.0;
    let y = num(50.0 + 50.0 * sin(a));
    (
        format!("M 50 0 Q 50 50 {} {y} H 100 V 0 H 50 Z", num(50.0 + 50.0 * cos(a))),
        format!("M 50 0 Q 50 50 {} {y} H 0 V 0 H 50 Z", num(50.0 - 50.0 * cos(a))),
    )
}

fn arch(r: f64, w: f64) -> String {
    let (outer, inner) = (num(r + w), num(r - w));
    format!(
        "M {} 110 A {outer} {outer} 0 0 1 {} 110{I35}H {} A {inner} {inner} 0 1 0 {} 110",
        num(50.0 - r - w),
        num(50.0 + r + w),
        num(50.0 + r - w),
        num(50.0 - r + w)
    )
}

fn t15(p: f64) -> Paths {
    let w = 13.0 + p * 6.0 / 100.0;
    (arch(80.0, w), arch(45.0, w))
}

fn polar(r: f64, angle: f64) -> String {
    format!("{} {}", num(50.0 + r * cos(angle)), num(50.0 + r * sin(angle)))
}

fn blades16(a: f64, d: f64, offset: f64) -> String {
    (0..3)
        .map(|i| {
            let base = f64::from(i) * PI * 2.0 / 3.0;
            let (angle1, angle2) = (base + a / 2.0 + offset, base - a / 2.0 + offset);
            let ds = num(d);
            format!(
                "M {}{I31}L {}{I31}L {}{I31}A {ds} {ds} 0 0 1 {} Z",
                polar(100.0, angle1),
                polar(100.0, angle2),
                polar(d, angle2),
                polar(d, angle1)
            )
        })
        .collect()
}

fn t16(p: f64) -> Paths {
    let a = 30.0 * PI / 180.0;
    let a = if p > 0.0 { a + 30.0 * PI / 180.0 * p / 100.0 } else { a };
    let d = if p < 0.0 { 25.0 + p * 25.0 / 100.0 } else { 25.0 };
    (blades16(a, d, -PI / 2.0), blades16(a, d, PI / 2.0))
}

fn t17(p: f64) -> Paths {
    let w = if p > 0.0 { 35.0 + p * 20.0 / 100.0 } else { 35.0 };
    let h = if p < 0.0 { 45.0 - p * 30.0 / 100.0 } else { 45.0 };
    let (l, r) = (num(50.0 - w), num(50.0 + w));
    (format!("M 50 45 L {l} {} H {r} Z", num(h + 45.0)), format!("M 50 0 L {l} {} H {r} Z", num(h)))
}

fn blade18(a: f64, d: f64, i: u8) -> String {
    let base = PI * 2.0 / 3.0 * f64::from(i);
    let (angle1, angle2) = (base + a / 2.0 - PI / 2.0, base - a / 2.0 - PI / 2.0);
    format!(
        "M {}{I28}L {}{I28}L {} Z",
        polar(100.0, angle1),
        polar(100.0, angle2),
        polar(d, (angle1 + angle2) / 2.0)
    )
}

fn t18(p: f64) -> Paths {
    let a = 90.0 * PI / 180.0;
    let a = if p > 0.0 { a - 60.0 / 180.0 * PI * p / 100.0 } else { a };
    let d = if p < 0.0 { 10.0 - p * 15.0 / 100.0 } else { 10.0 };
    (blade18(a, d, 0), blade18(a, d, 1) + &blade18(a, d, 2))
}

fn t19(p: f64) -> Paths {
    let w1 = 60.0 + p * 20.0 / 100.0;
    let w2 = 20.0 + p * 20.0 / 100.0;
    let path2 = if w2 > 0.0 {
        format!("M 50 0 L {} 100 H {} Z", num(50.0 - w2), num(50.0 + w2))
    } else {
        String::new()
    };
    (format!("M 50 -10 L {} 100 H {} Z", num(50.0 - w1), num(50.0 + w1)), path2)
}

fn t20(p: f64) -> Paths {
    let w = if p > 0.0 { 10.0 + p * 20.0 / 100.0 } else { 10.0 };
    let h = if p < 0.0 { 20.0 + p * 40.0 / 100.0 } else { 20.0 };
    (
        format!("M 0 {} H {} V 100 H 0 Z", num(50.0 - h), num(50.0 - w)),
        format!("M {} 0 V {} H 100 V 0 Z", num(50.0 + w), num(50.0 + h)),
    )
}

fn t21(p: f64) -> Paths {
    let w = num(if p > 0.0 { 40.0 - p * 20.0 / 100.0 } else { 40.0 } + 50.0);
    let h = if p < 0.0 { 50.0 + p * 20.0 / 100.0 } else { 50.0 };
    let (hs, hr) = (num(h), num(100.0 - h));
    (
        format!("M 50 {hs} Q {w} 0 50 0 T 50 {hs} Z{I26}M 50 {hr} Q {w} 100 50 100 T 50 {hr} Z"),
        format!("M {hs} 50 Q 0 {w} 0 50 T {hs} 50 Z{I26}M {hr} 50 Q 100 {w} 100 50 T {hr} 50 Z"),
    )
}

fn t22(p: f64) -> Paths {
    let w = 20.0 + p * 10.0 / 100.0;
    let (lo, hi) = (num(50.0 - w), num(50.0 + w));
    let (neg, pos) = (num(-w * 2.0), num(w * 2.0));
    let path2 = (-4..4)
        .flat_map(|i| (-4..4).map(move |j| (i, j)))
        .map(|(i, j)| {
            let (x, y) = (f64::from(i), f64::from(j + (i + j) % 2));
            let (mx, my) = (num(50.0 - w - w * 2.0 * x), num(50.0 - w - w * 2.0 * y));
            format!("M {mx} {my} h {neg} v {pos} h {pos} Z")
        })
        .collect();
    (format!("M {lo} {lo} H {hi} V {hi} H {lo} Z"), path2)
}

fn zigzag(w: f64, h: f64, y: f64) -> String {
    let (ws, hs, nw, nh, ys) = (num(w), num(h), num(-w), num(-h), num(y));
    (-4..=4)
        .map(|i| {
            let x = num(50.0 - w * f64::from(i) * 2.0);
            format!("M {x} {ys} l {nw} {nh} l {nw} {hs} l {ws} {hs} Z")
        })
        .collect()
}

fn t23(p: f64) -> Paths {
    let w = if p > 0.0 { 17.0 + p * 35.0 / 100.0 } else { 17.0 };
    let h = if p < 0.0 { 25.0 - p * 23.0 / 100.0 } else { 25.0 };
    (zigzag(w, h, 50.0 - h), zigzag(w, h, 50.0 + h))
}

fn t24(p: f64) -> Paths {
    let w = if p > 0.0 { 50.0 + p * 60.0 / 100.0 } else { 50.0 };
    let h = num(if p < 0.0 { 45.0 + p * 30.0 / 100.0 } else { 45.0 });
    (
        format!("M 0 {h} L 50 70 L 100 {h} V 100 H 0 Z"),
        format!(
            "M 50 0 L {} 100 H 100 V {h} L 50 70 L 0 {h} V 100 H {} Z",
            num(50.0 + w),
            num(50.0 - w)
        ),
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::{
        io::Write,
        path::Path,
        process::{Command, Stdio},
    };

    use simd_json::{OwnedValue as Value, json, prelude::*};

    use super::badge_svg;

    const DEFAULT_BADGE_JS: &str = "/tmp/claude-1000/s/399187482690/scratchpad/official/screeps-backend-3.3.3/package/lib/game/api/badge.js";

    fn cases() -> Vec<(Value, bool)> {
        let mut cases = Vec::new();
        for kind in 1..=24 {
            for param in [-100.0, -73.3, -37.0, 0.0, 1.0, 12.25, 55.0, 100.0] {
                for (flip, border) in [(false, false), (true, true), (true, false)] {
                    let badge = json!({
                        "type": kind, "color1": "#AbCdEf", "color2": kind * 3, "color3": 79,
                        "param": param, "flip": flip,
                    });
                    cases.push((badge, border));
                }
            }
        }
        cases.push((
            json!({"type": 7, "param": 13.7, "color1": 80, "color2": 1.5, "color3": "#12345g"}),
            false,
        ));
        cases.push((
            json!({"type": 20, "param": -0.4, "flip": 1, "color1": -1, "color2": 0, "color3": 40}),
            true,
        ));
        cases.push((
            json!({"type": {"path1": "M 0 0 <&\"'`>", "path2": "M 1 1"}, "color1": 20, "color2": 60, "color3": 59, "flip": true}),
            true,
        ));
        cases.push((json!({"type": {"path1": 12.5, "path2": ""}, "color1": 21}), false));
        cases
    }

    #[test]
    fn badge_svg_matches_official_get_badge_svg() {
        let badge_js =
            std::env::var("OVERTICK_BADGE_JS").unwrap_or_else(|_| DEFAULT_BADGE_JS.to_owned());
        if !Path::new(&badge_js).exists() {
            eprintln!("skipping: official badge.js not found at {badge_js}; set OVERTICK_BADGE_JS");
            return;
        }
        let node_modules = Path::new(env!("CARGO_MANIFEST_DIR")).join("../oracle/node_modules");
        let cases = cases();
        let input: Vec<Value> =
            cases.iter().map(|(b, border)| json!([b.clone(), *border])).collect();
        let script = format!(
            "const {{getBadgeSvg}} = require({badge_js:?}); let s = ''; process.stdin.on('data', d => s += d); \
             process.stdin.on('end', () => process.stdout.write(JSON.stringify(JSON.parse(s).map(([b, br]) => getBadgeSvg(b, br)))));"
        );
        let mut child = Command::new("node")
            .args(["-e", &script])
            .env("NODE_PATH", node_modules)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("spawn node");
        child.stdin.take().unwrap().write_all(Value::from(input).encode().as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "node: {}", String::from_utf8_lossy(&out.stderr));
        let mut stdout = out.stdout;
        let expected = simd_json::to_owned_value(&mut stdout).unwrap();
        let expected = expected.as_array().unwrap();
        assert_eq!(expected.len(), cases.len());
        for ((badge, border), want) in cases.iter().zip(expected) {
            assert_eq!(
                badge_svg(badge, *border),
                want.as_str().unwrap(),
                "badge {badge:?} border {border}"
            );
        }
    }
}
