use super::{Grid, Output, Request, Result, least_squares, map::validate_axis};

fn interval(axis: &[f64], x: f64) -> (usize, f64) {
    let i = axis.partition_point(|&n| n <= x).clamp(1, axis.len() - 1) - 1;
    (i, (x - axis[i]) / (axis[i + 1] - axis[i]))
}

fn outside(a: &[f64], x: f64) -> bool {
    let last = a[a.len() - 1];
    let eps = 16. * f64::EPSILON * 1_f64.max(a[0].abs()).max(last.abs());
    x < a[0] - eps || x > last + eps
}

fn linear(g: &Grid, x: f64, y: f64) -> f64 {
    let (c, u) = interval(&g.x, x);
    let z = &g.values;
    if g.y.is_empty() {
        return z[c] * (1. - u) + z[c + 1] * u;
    }
    let (r, v) = interval(&g.y, y);
    let w = g.x.len();
    let i = r * w + c;
    z[i] * (1. - u) * (1. - v)
        + z[i + 1] * u * (1. - v)
        + z[i + w] * (1. - u) * v
        + z[i + w + 1] * u * v
}

// PCHIP uses weighted harmonic slopes and limits one-sided endpoint derivatives.
fn pchip(a: &[f64], x: f64, value: impl Fn(usize) -> f64) -> f64 {
    let (i, t) = interval(a, x);
    let h = |k: usize| a[k + 1] - a[k];
    let m = |k: usize| (value(k + 1) - value(k)) / h(k);
    let endpoint = |k: usize, j: usize| {
        let v = ((2. * h(k) + h(j)) * m(k) - h(k) * m(j)) / (h(k) + h(j));
        if v.signum() != m(k).signum() || m(k) == 0. {
            0.
        } else if m(k).signum() != m(j).signum() && v.abs() > 3. * m(k).abs() {
            3. * m(k)
        } else {
            v
        }
    };
    let slope = |k: usize| {
        if k == 0 {
            return endpoint(0, 1);
        }
        if k == a.len() - 1 {
            return endpoint(k - 1, k - 2);
        }
        let (l, r) = (m(k - 1), m(k));
        if l == 0. || r == 0. || l.signum() != r.signum() {
            return 0.;
        }
        let (w1, w2) = (2. * h(k) + h(k - 1), h(k) + 2. * h(k - 1));
        (w1 + w2) / (w1 / l + w2 / r)
    };
    let u = 1. - t;
    u * u * ((1. + 2. * t) * value(i) + t * h(i) * slope(i))
        + t * t * ((1. + 2. * u) * value(i + 1) - u * h(i) * slope(i + 1))
}

fn near(a: &[f64], x: f64, global: bool) -> Vec<usize> {
    if global {
        return (0..a.len()).collect();
    }
    let i = a.partition_point(|&v| v < x);
    let mut candidates: Vec<_> = (i.saturating_sub(4)..(i + 4).min(a.len())).collect();
    candidates.sort_by(|&i, &j| (a[i] - x).abs().total_cmp(&(a[j] - x).abs()));
    candidates.truncate(4);
    candidates.sort_unstable();
    candidates
}

fn trend(g: &Grid, x: f64, y: f64, ax: f64, ay: f64, global: bool) -> Result<f64> {
    let cols = near(&g.x, ax, global);
    let rows = near(&g.y, ay, global);
    let sx = cols
        .iter()
        .map(|&i| (g.x[i] - ax).abs())
        .fold(f64::EPSILON, f64::max);
    let sy = rows
        .iter()
        .map(|&i| (g.y[i] - ay).abs())
        .fold(f64::EPSILON, f64::max);
    let points = rows.iter().flat_map(|&r| {
        cols.iter().map(move |&c| {
            let (nx, ny) = ((g.x[c] - ax) / sx, (g.y[r] - ay) / sy);
            let root = if global {
                1.
            } else {
                (1. + nx * nx + ny * ny).sqrt().recip()
            };
            (
                [root, nx * root, ny * root, nx * ny * root],
                g.values[r * g.x.len() + c] * root,
            )
        })
    });
    let [_, a, b, c] = least_squares(points)?;
    let (dx, dy) = ((x - ax) / sx, (y - ay) / sy);
    Ok(linear(g, ax, ay) + a * dx + b * dy + c * dx * dy)
}

pub(super) fn run(g: &Grid, input: &Grid, r: &Request) -> Result<Output> {
    let xs = if r.x.is_empty() { &input.x } else { &r.x };
    let ys = if r.y.is_empty() { &input.y } else { &r.y };
    let curve = g.y.is_empty();
    if curve != ys.is_empty() || xs.len().saturating_mul(ys.len().max(1)) > 65_536 {
        return Err("Choose valid target axis dimensions.".into());
    }
    validate_axis(xs, !curve || *xs == input.x)?;
    if !curve {
        validate_axis(ys, true)?;
    }
    let cubic = match r.method.as_str() {
        "pchip" => true,
        "" => false,
        "linear" if curve => false,
        "bilinear" if !curve => false,
        _ => return Err("Unsupported interpolation method.".into()),
    };
    if cubic && (g.x.len() < 4 || (!curve && g.y.len() < 4)) {
        return Err("PCHIP needs four distinct source points on each axis.".into());
    }
    let policy = match r.boundary.as_str() {
        "" => "hold",
        p @ ("hold" | "linear" | "disallow") => p,
        p @ ("trend" | "global_trend") if !curve => p,
        _ => return Err("Unsupported extrapolation policy.".into()),
    };
    let mut values = vec![];
    let mut marked = vec![];
    let rows = if curve { &[0.][..] } else { ys.as_slice() };
    for &y in rows {
        for &x in xs {
            let ax = x.clamp(g.x[0], g.x[g.x.len() - 1]);
            let ay = if curve {
                0.
            } else {
                y.clamp(g.y[0], g.y[g.y.len() - 1])
            };
            let out = outside(&g.x, x) || (!curve && outside(&g.y, y));
            if out {
                marked.push(values.len());
            }
            let v = match (out, policy) {
                (true, "disallow") => return Err("Target is outside the source range.".into()),
                (true, "trend" | "global_trend") => {
                    if policy == "global_trend"
                        && marked.len().saturating_mul(g.values.len()) > 8_000_000
                    {
                        return Err("Choose local trend for this many extrapolated points.".into());
                    }
                    trend(g, x, y, ax, ay, policy == "global_trend")?
                }
                (true, "linear") => linear(g, x, y),
                _ if cubic => {
                    let at = |r| pchip(&g.x, ax, |c| g.values[r * g.x.len() + c]);
                    if curve { at(0) } else { pchip(&g.y, ay, at) }
                }
                _ if policy == "hold" => linear(g, ax, ay),
                _ => linear(g, x, y),
            };
            if !v.is_finite() {
                return Err("Resample exceeds the numeric range.".into());
            }
            values.push(v);
        }
    }
    Ok(Output {
        values,
        marked,
        limited: vec![],
    })
}
