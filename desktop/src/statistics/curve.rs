//! Monotone cubic curves (Fritsch and Carlson) through a chart's points, as T3
//! draws its usage lines: smooth, yet never above or below the values a line
//! passes through, so a quiet day still reads as zero.

/// Points drawn per segment between two periods.
const STEPS: u8 = 8;

fn slope(a: [f32; 2], b: [f32; 2]) -> f32 {
    let dx = b[0] - a[0];
    if dx.abs() < f32::EPSILON {
        0.
    } else {
        (b[1] - a[1]) / dx
    }
}

/// The tangent at each point: the mean of its neighbouring slopes, flat at a
/// peak or valley, then limited so no segment overshoots.
fn tangents(points: &[[f32; 2]]) -> Vec<f32> {
    let slopes: Vec<f32> = points
        .windows(2)
        .map(|w| match w {
            [a, b] => slope(*a, *b),
            _ => 0.,
        })
        .collect();
    let mut out: Vec<f32> = (0..points.len())
        .map(|i| {
            let before = i.checked_sub(1).and_then(|j| slopes.get(j)).copied();
            match (before, slopes.get(i).copied()) {
                (Some(a), Some(b)) if a * b > 0. => a.midpoint(b),
                (Some(_), Some(_)) | (None, None) => 0.,
                (Some(a), None) => a,
                (None, Some(b)) => b,
            }
        })
        .collect();
    for (i, s) in slopes.iter().enumerate() {
        let next = i.saturating_add(1);
        let (Some(&t0), Some(&t1)) = (out.get(i), out.get(next)) else {
            continue;
        };
        let (t0, t1) = if s.abs() < f32::EPSILON {
            (0., 0.)
        } else {
            let (a, b) = (t0 / s, t1 / s);
            let size = a.mul_add(a, b * b);
            if size > 9. {
                let k = 3. / size.sqrt();
                (k * a * s, k * b * s)
            } else {
                (t0, t1)
            }
        };
        if let Some(t) = out.get_mut(i) {
            *t = t0;
        }
        if let Some(t) = out.get_mut(next) {
            *t = t1;
        }
    }
    out
}

/// The curve through `points`, flattened for drawing. Points run left to right.
pub fn smooth(points: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let tangents = tangents(points);
    let mut out = Vec::with_capacity(points.len().saturating_mul(usize::from(STEPS)));
    out.extend(points.first().copied());
    let pairs = points.windows(2).zip(tangents.windows(2));
    for (p, t) in pairs {
        let ([a, b], [ta, tb]) = (p, t) else { continue };
        let third = (b[0] - a[0]) / 3.;
        let c1 = [a[0] + third, ta.mul_add(third, a[1])];
        let c2 = [b[0] - third, (-tb).mul_add(third, b[1])];
        for step in 1..=STEPS {
            let t = f32::from(step) / f32::from(STEPS);
            let u = 1. - t;
            let (w0, w1, w2, w3) = (u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t);
            let at = |k: usize| {
                let pick = |q: [f32; 2]| q.get(k).copied().unwrap_or_default();
                w0 * pick(*a) + w1 * pick(c1) + w2 * pick(c2) + w3 * pick(*b)
            };
            out.push([at(0), at(1)]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn curves_pass_through_points_without_overshooting() {
        let points = [[0., 0.], [10., 100.], [20., 100.], [30., 0.], [40., 50.]];
        let curve = super::smooth(&points);
        assert_eq!(curve.len(), 1 + 4 * 8);
        for p in &points {
            assert!(
                curve
                    .iter()
                    .any(|q| (q[0] - p[0]).abs() < 1e-3 && (q[1] - p[1]).abs() < 1e-3)
            );
        }
        // The flat top stays flat and nothing dips below zero between periods.
        assert!(
            curve.iter().all(|q| (-1e-3..=100.001).contains(&q[1])),
            "{curve:?}"
        );
        assert_eq!(super::smooth(&[[0., 5.]]), vec![[0., 5.]]);
    }
}
