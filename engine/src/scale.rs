//! Parse definition math to slope and intercept. Never evaluate arbitrary code.

struct Parser<'a> {
    rest: &'a str,
    variable: Pair,
}

type Pair = (f64, f64);

impl Parser<'_> {
    fn take(&mut self, op: char) -> bool {
        self.rest = self.rest.trim_start();
        if let Some(tail) = self.rest.strip_prefix(op) {
            self.rest = tail;
            true
        } else {
            false
        }
    }

    fn sum(&mut self, depth: usize) -> Option<Pair> {
        let (mut a, mut b) = self.product(depth)?;
        loop {
            let sign = if self.take('+') {
                1.
            } else if self.take('-') {
                -1.
            } else {
                break;
            };
            let (c, d) = self.product(depth)?;
            a += sign * c;
            b += sign * d;
        }
        Some((a, b))
    }

    fn product(&mut self, depth: usize) -> Option<Pair> {
        let (mut a, mut b) = self.atom(depth)?;
        loop {
            if self.take('*') {
                let (c, d) = self.atom(depth)?;
                if a != 0. && c != 0. {
                    return None;
                }
                a = a * d + b * c;
                b *= d;
            } else if self.take('/') {
                let (c, d) = self.atom(depth)?;
                if c != 0. || d == 0. {
                    return None;
                }
                a /= d;
                b /= d;
            } else {
                break;
            }
        }
        Some((a, b))
    }

    fn atom(&mut self, depth: usize) -> Option<Pair> {
        if depth > 64 {
            return None;
        }
        if self.take('-') {
            let (a, b) = self.atom(depth + 1)?;
            return Some((-a, -b));
        }
        if self.take('+') {
            return self.atom(depth + 1);
        }
        if self.take('(') {
            let pair = self.sum(depth + 1)?;
            return self.take(')').then_some(pair);
        }
        if self.take('x') || self.take('X') {
            return Some(self.variable);
        }
        let number = if let Some(hex) = self
            .rest
            .strip_prefix("0x")
            .or_else(|| self.rest.strip_prefix("0X"))
        {
            let len = hex.bytes().take_while(u8::is_ascii_hexdigit).count();
            self.rest = &hex[len..];
            u64::from_str_radix(&hex[..len], 16).ok()? as f64
        } else {
            let bytes = self.rest.as_bytes();
            let mut n = bytes
                .iter()
                .take_while(|b| b.is_ascii_digit() || **b == b'.')
                .count();
            if matches!(bytes.get(n), Some(b'e' | b'E')) {
                n += 1;
                if matches!(bytes.get(n), Some(b'+' | b'-')) {
                    n += 1;
                }
                n += bytes[n..].iter().take_while(|b| b.is_ascii_digit()).count();
            }
            let value = self.rest[..n].parse().ok()?;
            self.rest = &self.rest[n..];
            value
        };
        Some((0., number))
    }
}

/// Return (step, bias) for an invertible affine expression of x.
pub fn affine(expression: &str) -> Result<(f64, f64), String> {
    let mut parser = Parser {
        rest: expression,
        variable: (1., 0.),
    };
    if let Some((a, b)) = parser.sum(0)
        && parser.rest.trim().is_empty()
        && a.is_finite()
        && a != 0.
        && b.is_finite()
    {
        return Ok((a, b));
    }
    Err("Expected a finite, invertible affine expression of x.".into())
}

/// Affine reduction loses the sign of an exact zero. Recover it once at load time
/// so that -(x-128) and 128-x keep their respective display strings at raw 128.
pub(crate) fn negative_zero(expression: &str, step: f64, bias: f64) -> bool {
    let root = -bias / step;
    if root.fract() != 0. {
        return false;
    }
    let mut parser = Parser {
        rest: expression,
        variable: (0., if root == 0. { 0. } else { root }),
    };
    parser
        .sum(0)
        .is_some_and(|(_, v)| v == 0. && v.is_sign_negative())
}
