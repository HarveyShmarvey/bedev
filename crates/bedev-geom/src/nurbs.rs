//! Rational b-splines, evaluated exactly: a curve in a half-plane, the
//! meridian of a surface of revolution, and a tensor-product surface patch.
//!
//! Evaluation is de Boor's algorithm. Derivatives come from the derivative
//! control-point recurrence (a b-spline of degree p differentiates to one of
//! degree p-1 with control points p·ΔP/Δknot), then the rational quotient
//! rule. The evaluators are generic over the width of a homogeneous point:
//! 3 for the meridian's (r, z, w), 4 for the patch's (x, y, z, w).
//!
//! Control points are millimetres. Both shapes have a line-oriented text
//! form, `.spline` and `.patch`, read by `parse_spline` and `parse_patch`.

use bedev_math::{P3, V3};
use std::fmt;

/// Which knot vector a structural error is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Along {
    /// A curve's only knot vector.
    Curve,
    /// A surface's u direction.
    U,
    /// A surface's v direction.
    V,
}

impl fmt::Display for Along {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Along::Curve => "curve",
            Along::U => "surface u",
            Along::V => "surface v",
        })
    }
}

/// Why a set of numbers is not a well-formed b-spline.
#[derive(Clone, Debug, PartialEq)]
pub enum BSplineError {
    /// The degree is zero.
    Degree { along: Along },
    /// The knot vector is too short for the degree.
    TooFewKnots {
        along: Along,
        degree: usize,
        needed: usize,
        got: usize,
    },
    /// A knot is less than the one before it.
    KnotsDecrease {
        along: Along,
        before: f64,
        after: f64,
    },
    /// The knot vector's domain has no width.
    EmptyDomain { along: Along },
    /// The control points do not number what the knot vectors imply.
    PoleCount { expected: usize, got: usize },
    /// The weights do not number the control points.
    WeightCount { poles: usize, weights: usize },
    /// A weight is zero or negative.
    Weight { value: f64 },
    /// A knot, control point or weight is infinite or not a number.
    NotFinite,
}

impl fmt::Display for BSplineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BSplineError::Degree { along } => {
                write!(f, "b-spline {along} degree must be at least 1")
            }
            BSplineError::TooFewKnots {
                along,
                degree,
                needed,
                got,
            } => write!(
                f,
                "b-spline {along} knot vector needs at least {needed} entries for degree {degree}, got {got}"
            ),
            BSplineError::KnotsDecrease {
                along,
                before,
                after,
            } => write!(
                f,
                "b-spline {along} knot vector must not decrease, found {after} after {before}"
            ),
            BSplineError::EmptyDomain { along } => {
                write!(f, "b-spline {along} knot vector spans an empty parameter domain")
            }
            BSplineError::PoleCount { expected, got } => write!(
                f,
                "b-spline knot vectors imply {expected} control points, got {got}"
            ),
            BSplineError::WeightCount { poles, weights } => write!(
                f,
                "b-spline has {weights} weights but {poles} control points"
            ),
            BSplineError::Weight { value } => {
                write!(f, "b-spline weights must be positive, found {value}")
            }
            BSplineError::NotFinite => {
                write!(f, "b-spline knots, control points and weights must be finite")
            }
        }
    }
}

impl std::error::Error for BSplineError {}

/// Check one knot vector against its degree. Returns the number of control
/// points it implies, `knots.len() - degree - 1`, which is at least
/// `degree + 1`.
fn check_knots(along: Along, degree: usize, knots: &[f64]) -> Result<usize, BSplineError> {
    if degree < 1 {
        return Err(BSplineError::Degree { along });
    }
    if knots.len() < 2 * (degree + 1) {
        return Err(BSplineError::TooFewKnots {
            along,
            degree,
            needed: 2 * (degree + 1),
            got: knots.len(),
        });
    }
    if !knots.iter().all(|k| k.is_finite()) {
        return Err(BSplineError::NotFinite);
    }
    for w in knots.windows(2) {
        if w[1] < w[0] {
            return Err(BSplineError::KnotsDecrease {
                along,
                before: w[0],
                after: w[1],
            });
        }
    }
    if knots[knots.len() - 1 - degree] <= knots[degree] {
        return Err(BSplineError::EmptyDomain { along });
    }
    Ok(knots.len() - degree - 1)
}

/// Check weights against the control-point count. `None` means every
/// weight is 1.
fn check_weights(weights: Option<Vec<f64>>, poles: usize) -> Result<Vec<f64>, BSplineError> {
    let Some(w) = weights else {
        return Ok(vec![1.0; poles]);
    };
    if w.len() != poles {
        return Err(BSplineError::WeightCount {
            poles,
            weights: w.len(),
        });
    }
    if !w.iter().all(|x| x.is_finite()) {
        return Err(BSplineError::NotFinite);
    }
    if let Some(&value) = w.iter().find(|&&x| x <= 0.0) {
        return Err(BSplineError::Weight { value });
    }
    Ok(w)
}

/// A rational b-spline curve in the meridian half-plane: control points are
/// (r, z), the distance from an axis of revolution and the position along
/// it. `weights` has one entry per control point, all 1.0 for a non-rational
/// curve. `knots` is the full clamped knot vector, of length
/// `poles.len() + degree + 1`.
#[derive(Clone, Debug, PartialEq)]
pub struct BSplineCurve {
    pub degree: usize,
    pub knots: Vec<f64>,
    pub poles: Vec<(f64, f64)>,
    pub weights: Vec<f64>,
}

impl BSplineCurve {
    /// Build and check a curve. `weights` of `None` means non-rational. The
    /// checks are what evaluation needs so that it never indexes out of
    /// range.
    pub fn new(
        degree: usize,
        knots: Vec<f64>,
        poles: Vec<(f64, f64)>,
        weights: Option<Vec<f64>>,
    ) -> Result<Self, BSplineError> {
        let expected = check_knots(Along::Curve, degree, &knots)?;
        if poles.len() != expected {
            return Err(BSplineError::PoleCount {
                expected,
                got: poles.len(),
            });
        }
        if !poles.iter().all(|p| p.0.is_finite() && p.1.is_finite()) {
            return Err(BSplineError::NotFinite);
        }
        let weights = check_weights(weights, poles.len())?;
        Ok(BSplineCurve {
            degree,
            knots,
            poles,
            weights,
        })
    }

    /// The parameter domain [u0, u1] the curve is defined over.
    pub fn domain(&self) -> (f64, f64) {
        domain_of(self.degree, &self.knots)
    }

    /// The distinct knot values across the domain, u0 and u1 included: one
    /// entry per boundary between polynomial spans. A scan that samples per
    /// span has a density tied to the curve's own complexity, so a curve
    /// with many knots cannot hide a feature between samples.
    pub fn distinct_knots(&self) -> Vec<f64> {
        distinct_knots_of(self.degree, &self.knots)
    }

    /// The point C(u) = (r, z).
    pub fn eval(&self, u: f64) -> (f64, f64) {
        self.rational_derivs(u, 0)[0]
    }

    /// The point and first derivative: (C, C'), where C' = (dr/du, dz/du).
    pub fn eval_d1(&self, u: f64) -> ((f64, f64), (f64, f64)) {
        let d = self.rational_derivs(u, 1);
        (d[0], d[1])
    }

    /// The point and first two derivatives: (C, C', C'').
    pub fn eval_d2(&self, u: f64) -> ((f64, f64), (f64, f64), (f64, f64)) {
        let d = self.rational_derivs(u, 2);
        (d[0], d[1], d[2])
    }

    /// The signed curvature κ = (r'·z'' − z'·r'')/|C'|³: positive where the
    /// curve turns toward its left normal (−z', r')/|C'|. `None` where the
    /// parameter speed vanishes, at a fully repeated control point, and no
    /// tangent direction exists.
    pub fn signed_curvature(&self, u: f64) -> Option<f64> {
        let (_, (dr, dz), (d2r, d2z)) = self.eval_d2(u);
        let speed = (dr * dr + dz * dz).sqrt();
        if speed < 1e-9 {
            return None;
        }
        Some((dr * d2z - dz * d2r) / (speed * speed * speed))
    }

    /// Derivatives of the curve up to order `n`, at most 2. The homogeneous
    /// curve Cw(u) = (w·r, w·z, w) is a non-rational b-spline; its
    /// derivatives A, A', A'' come from the control-point recurrence, and
    /// the quotient rule turns them into derivatives of (r, z):
    ///   C   = A / w
    ///   C'  = (A'  - w'·C) / w
    ///   C'' = (A'' - 2·w'·C' - w''·C) / w
    fn rational_derivs(&self, u: f64, n: usize) -> Vec<(f64, f64)> {
        let cptsw: Vec<[f64; 3]> = self
            .poles
            .iter()
            .zip(&self.weights)
            .map(|(&(r, z), &w)| [w * r, w * z, w])
            .collect();

        let aders = homo_derivs(self.degree, &self.knots, &cptsw, u, n);

        let w0 = aders[0][2];
        let c0 = (aders[0][0] / w0, aders[0][1] / w0);
        let mut out = vec![c0];
        if n >= 1 {
            let w1 = aders[1][2];
            let c1 = (
                (aders[1][0] - w1 * c0.0) / w0,
                (aders[1][1] - w1 * c0.1) / w0,
            );
            out.push(c1);
            if n >= 2 {
                let w2 = aders[2][2];
                let c2 = (
                    (aders[2][0] - 2.0 * w1 * c1.0 - w2 * c0.0) / w0,
                    (aders[2][1] - 2.0 * w1 * c1.1 - w2 * c0.1) / w0,
                );
                out.push(c2);
            }
        }
        out
    }
}

/// The parameter domain of a clamped knot vector.
fn domain_of(degree: usize, knots: &[f64]) -> (f64, f64) {
    (knots[degree], knots[knots.len() - 1 - degree])
}

/// The distinct knot values across a clamped knot vector's domain, both
/// ends included.
fn distinct_knots_of(degree: usize, knots: &[f64]) -> Vec<f64> {
    let (u0, u1) = domain_of(degree, knots);
    let tol = (u1 - u0) * 1e-12;
    let mut out = vec![u0];
    let mut last = u0;
    for &k in &knots[degree..=knots.len() - 1 - degree] {
        if k > last + tol && k <= u1 {
            out.push(k);
            last = k;
        }
    }
    out
}

/// Derivatives 0..=n of a homogeneous b-spline curve at u: repeatedly form
/// the derivative curve by the control-point recurrence and evaluate it.
fn homo_derivs<const N: usize>(
    degree: usize,
    knots: &[f64],
    cpts: &[[f64; N]],
    u: f64,
    n: usize,
) -> Vec<[f64; N]> {
    let mut aders: Vec<[f64; N]> = Vec::with_capacity(n + 1);
    let mut degree = degree;
    let mut knots = knots.to_vec();
    let mut cpts = cpts.to_vec();
    for k in 0..=n {
        if k == 0 {
            aders.push(deboor(degree, &knots, &cpts, u));
        } else if degree == 0 {
            // Differentiating past the polynomial degree gives zero.
            aders.push([0.0; N]);
        } else {
            let (dq, dk, dc) = derivative_cpts(degree, &knots, &cpts);
            degree = dq;
            knots = dk;
            cpts = dc;
            aders.push(deboor(degree, &knots, &cpts, u));
        }
    }
    aders
}

/// The knot span index i with knots[i] <= u < knots[i+1], clamped to the
/// valid control-point range [degree, n_last], where `n_last` is the index
/// of the last control point.
fn find_span(n_last: usize, degree: usize, knots: &[f64], u: f64) -> usize {
    if u >= knots[n_last + 1] {
        return n_last;
    }
    if u <= knots[degree] {
        return degree;
    }
    let mut low = degree;
    let mut high = n_last + 1;
    let mut mid = (low + high) / 2;
    while u < knots[mid] || u >= knots[mid + 1] {
        if u < knots[mid] {
            high = mid;
        } else {
            low = mid;
        }
        mid = (low + high) / 2;
    }
    mid
}

/// De Boor evaluation at u of a b-spline with homogeneous control points of
/// any width. Degree 0 returns the control point that owns the span.
fn deboor<const N: usize>(degree: usize, knots: &[f64], cpts: &[[f64; N]], u: f64) -> [f64; N] {
    let n_last = cpts.len() - 1;
    let span = find_span(n_last, degree, knots, u);
    if degree == 0 {
        return cpts[span];
    }
    // d[j] starts as the degree + 1 control points that shape this span.
    let mut d: Vec<[f64; N]> = (0..=degree).map(|j| cpts[span - degree + j]).collect();
    for r in 1..=degree {
        for j in (r..=degree).rev() {
            let i = span - degree + j;
            let denom = knots[i + degree + 1 - r] - knots[i];
            let alpha = if denom.abs() < f64::EPSILON {
                0.0
            } else {
                (u - knots[i]) / denom
            };
            let before = d[j - 1];
            for (here, before) in d[j].iter_mut().zip(before) {
                *here = (1.0 - alpha) * before + alpha * *here;
            }
        }
    }
    d[degree]
}

/// The degree, knot vector and control points of the derivative curve: a
/// b-spline of degree p differentiates to one of degree p-1 with control
/// points Q_i = p·(P_{i+1} - P_i)/(knots[i+p+1] - knots[i+1]) and the knot
/// vector with its first and last entries dropped. A zero-width denominator,
/// at a fully repeated knot, gives a zero control point: 0/0 is taken as 0.
fn derivative_cpts<const N: usize>(
    degree: usize,
    knots: &[f64],
    cpts: &[[f64; N]],
) -> (usize, Vec<f64>, Vec<[f64; N]>) {
    let p = degree as f64;
    let mut q = Vec::with_capacity(cpts.len() - 1);
    for i in 0..cpts.len() - 1 {
        let denom = knots[i + degree + 1] - knots[i + 1];
        let scale = if denom.abs() < f64::EPSILON {
            0.0
        } else {
            p / denom
        };
        let mut d = [0.0; N];
        for c in 0..N {
            d[c] = scale * (cpts[i + 1][c] - cpts[i][c]);
        }
        q.push(d);
    }
    let dk = knots[1..knots.len() - 1].to_vec();
    (degree - 1, dk, q)
}

// ---------------------------------------------------------------- surface

/// A tensor-product rational b-spline surface. `poles` is the control net
/// stored row-major: `poles[iu * n_v + iv]`, with `iu` in `0..n_u` along u
/// and `iv` in `0..n_v` along v. `weights` matches it entry for entry, all
/// 1.0 for a non-rational patch. Each direction has its own degree and full
/// clamped knot vector.
#[derive(Clone, Debug, PartialEq)]
pub struct BSplineSurface {
    pub degree_u: usize,
    pub degree_v: usize,
    pub knots_u: Vec<f64>,
    pub knots_v: Vec<f64>,
    pub poles: Vec<P3>,
    pub weights: Vec<f64>,
    pub n_u: usize,
    pub n_v: usize,
}

/// A surface point with its first and second partial derivatives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Partials {
    pub s: P3,
    pub su: V3,
    pub sv: V3,
    pub suu: V3,
    pub suv: V3,
    pub svv: V3,
}

impl BSplineSurface {
    /// Build and check a surface. The size of the control net is implied by
    /// the knot vectors, `knots.len() - degree - 1` in each direction, and a
    /// wrong control-point count is caught against it. `weights` of `None`
    /// means non-rational.
    pub fn new(
        degree_u: usize,
        degree_v: usize,
        knots_u: Vec<f64>,
        knots_v: Vec<f64>,
        poles: Vec<P3>,
        weights: Option<Vec<f64>>,
    ) -> Result<Self, BSplineError> {
        let n_u = check_knots(Along::U, degree_u, &knots_u)?;
        let n_v = check_knots(Along::V, degree_v, &knots_v)?;
        if poles.len() != n_u * n_v {
            return Err(BSplineError::PoleCount {
                expected: n_u * n_v,
                got: poles.len(),
            });
        }
        if !poles
            .iter()
            .flat_map(|p| [p.x, p.y, p.z])
            .all(f64::is_finite)
        {
            return Err(BSplineError::NotFinite);
        }
        let weights = check_weights(weights, poles.len())?;
        Ok(BSplineSurface {
            degree_u,
            degree_v,
            knots_u,
            knots_v,
            poles,
            weights,
            n_u,
            n_v,
        })
    }

    /// The parameter domain [u0, u1] of the u direction.
    pub fn domain_u(&self) -> (f64, f64) {
        domain_of(self.degree_u, &self.knots_u)
    }

    /// The parameter domain [v0, v1] of the v direction.
    pub fn domain_v(&self) -> (f64, f64) {
        domain_of(self.degree_v, &self.knots_v)
    }

    /// Distinct u knots, both ends of the domain included: the boundaries
    /// between polynomial spans along u.
    pub fn distinct_knots_u(&self) -> Vec<f64> {
        distinct_knots_of(self.degree_u, &self.knots_u)
    }

    /// Distinct v knots, both ends of the domain included.
    pub fn distinct_knots_v(&self) -> Vec<f64> {
        distinct_knots_of(self.degree_v, &self.knots_v)
    }

    /// The point S(u, v).
    pub fn eval(&self, u: f64, v: f64) -> P3 {
        point(self.rational_partials(u, v, 0)[0][0])
    }

    /// The point and first partials: (S, S_u, S_v). S_u × S_v is the surface
    /// normal, not at unit length.
    pub fn eval_d1(&self, u: f64, v: f64) -> (P3, V3, V3) {
        let d = self.rational_partials(u, v, 1);
        (point(d[0][0]), vector(d[1][0]), vector(d[0][1]))
    }

    /// The point with its first and second partials.
    pub fn eval_d2(&self, u: f64, v: f64) -> Partials {
        let d = self.rational_partials(u, v, 2);
        Partials {
            s: point(d[0][0]),
            su: vector(d[1][0]),
            sv: vector(d[0][1]),
            suu: vector(d[2][0]),
            suv: vector(d[1][1]),
            svv: vector(d[0][2]),
        }
    }

    /// The homogeneous control point (w·x, w·y, w·z, w) at a net index.
    fn homogeneous(&self, i: usize) -> [f64; 4] {
        let (w, p) = (self.weights[i], self.poles[i]);
        [w * p.x, w * p.y, w * p.z, w]
    }

    /// The partials ∂^{a+b}S/∂u^a∂v^b for a + b <= n, n at most 2, as
    /// `out[a][b]`. First the v-derivatives of each row of control points as
    /// a homogeneous curve, then the u-derivatives of the curves those values
    /// form, then the quotient rule in two variables:
    ///   S    = A00 / w
    ///   S_u  = (A10 - w10·S) / w                       (S_v alike)
    ///   S_uu = (A20 - 2·w10·S_u - w20·S) / w           (S_vv alike)
    ///   S_uv = (A11 - w10·S_v - w01·S_u - w11·S) / w
    fn rational_partials(&self, u: f64, v: f64, n: usize) -> Vec<Vec<[f64; 3]>> {
        // rows[iu][b] is the b-th v-derivative of row iu's homogeneous curve.
        let rows: Vec<Vec<[f64; 4]>> = (0..self.n_u)
            .map(|iu| {
                let row: Vec<[f64; 4]> = (0..self.n_v)
                    .map(|iv| self.homogeneous(iu * self.n_v + iv))
                    .collect();
                homo_derivs(self.degree_v, &self.knots_v, &row, v, n)
            })
            .collect();

        // ha[a][b] is ∂^{a+b}H/∂u^a∂v^b of the homogeneous surface.
        let mut ha: Vec<Vec<[f64; 4]>> = vec![vec![[0.0; 4]; n + 1]; n + 1];
        for b in 0..=n {
            let ctrl: Vec<[f64; 4]> = rows.iter().map(|row| row[b]).collect();
            let ders = homo_derivs(self.degree_u, &self.knots_u, &ctrl, u, n - b);
            for (a, d) in ders.into_iter().enumerate() {
                ha[a][b] = d;
            }
        }

        // (h.xyz - Σ c·t) / w0
        let comb = |h: [f64; 4], terms: &[(f64, [f64; 3])], w0: f64| {
            let mut out = [h[0], h[1], h[2]];
            for &(c, t) in terms {
                for k in 0..3 {
                    out[k] -= c * t[k];
                }
            }
            out.map(|o| o / w0)
        };

        let w0 = ha[0][0][3];
        let s = comb(ha[0][0], &[], w0);
        let mut out = vec![vec![[0.0; 3]; n + 1]; n + 1];
        out[0][0] = s;
        if n >= 1 {
            let (w10, w01) = (ha[1][0][3], ha[0][1][3]);
            let su = comb(ha[1][0], &[(w10, s)], w0);
            let sv = comb(ha[0][1], &[(w01, s)], w0);
            out[1][0] = su;
            out[0][1] = sv;
            if n >= 2 {
                let (w20, w11, w02) = (ha[2][0][3], ha[1][1][3], ha[0][2][3]);
                out[2][0] = comb(ha[2][0], &[(2.0 * w10, su), (w20, s)], w0);
                out[0][2] = comb(ha[0][2], &[(2.0 * w01, sv), (w02, s)], w0);
                out[1][1] = comb(ha[1][1], &[(w10, sv), (w01, su), (w11, s)], w0);
            }
        }
        out
    }

    /// An upper bound on |S_u| over the whole patch, derived from the
    /// control net. With positive weights the convex-hull property gives,
    /// for the homogeneous surface H = (A, w) and its u-derivative net:
    ///   |A_u| <= D_A   (the greatest |xyz| among the derivative net)
    ///   |w_u| <= D_w   (the greatest |w| among the same entries)
    ///   |S|   <= M     (S is a convex combination of the control points)
    ///   w     >= w_min (w is a convex combination of the weights)
    /// so |S_u| = |(A_u - w_u·S)/w| <= (D_A + D_w·M) / w_min. For a
    /// non-rational patch this is the classic hull bound D_A. It is
    /// conservative, not tight: a sample spacing divided by it is never too
    /// coarse.
    pub fn deriv_bound_u(&self) -> f64 {
        self.deriv_bound(true)
    }

    /// The same bound on |S_v|.
    pub fn deriv_bound_v(&self) -> f64 {
        self.deriv_bound(false)
    }

    fn deriv_bound(&self, along_u: bool) -> f64 {
        // One derivative net per line of control points along the direction.
        let (degree, knots, lines, per_line, line_stride, stride) = if along_u {
            (
                self.degree_u,
                &self.knots_u,
                self.n_v,
                self.n_u,
                1,
                self.n_v,
            )
        } else {
            (
                self.degree_v,
                &self.knots_v,
                self.n_u,
                self.n_v,
                self.n_v,
                1,
            )
        };
        let mut d_a: f64 = 0.0;
        let mut d_w: f64 = 0.0;
        for j in 0..lines {
            let line: Vec<[f64; 4]> = (0..per_line)
                .map(|i| self.homogeneous(i * stride + j * line_stride))
                .collect();
            let (_, _, q) = derivative_cpts(degree, knots, &line);
            for e in q {
                d_a = d_a.max((e[0] * e[0] + e[1] * e[1] + e[2] * e[2]).sqrt());
                d_w = d_w.max(e[3].abs());
            }
        }
        let m = self
            .poles
            .iter()
            .map(|&p| (p - P3::ORIGIN).length())
            .fold(0.0, f64::max);
        let w_min = self.weights.iter().copied().fold(f64::INFINITY, f64::min);
        (d_a + d_w * m) / w_min
    }
}

fn point(a: [f64; 3]) -> P3 {
    P3::new(a[0], a[1], a[2])
}

fn vector(a: [f64; 3]) -> V3 {
    V3::new(a[0], a[1], a[2])
}

// ---------------------------------------------------------------- text

/// Why text is not a `.spline` or a `.patch`. Lines count from 1.
#[derive(Clone, Debug, PartialEq)]
pub enum ParseError {
    /// A token that should be a finite number is not.
    BadNumber { line: usize, text: String },
    /// A token that should be a degree is not a whole number.
    BadDegree { line: usize, text: String },
    /// A keyword followed by the wrong number of values.
    WrongCount {
        line: usize,
        keyword: &'static str,
        takes: &'static str,
    },
    /// A meridian control point on the wrong side of its axis.
    NegativeRadius { line: usize, r: f64 },
    /// A line that starts with a word the format does not have.
    UnknownKeyword { line: usize, keyword: String },
    /// The text has no line with this keyword.
    Missing { keyword: &'static str },
    /// The numbers were read but do not make a b-spline.
    Shape(BSplineError),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::BadNumber { line, text } => {
                write!(f, "line {line}: bad number '{text}'")
            }
            ParseError::BadDegree { line, text } => {
                write!(f, "line {line}: bad degree '{text}'")
            }
            ParseError::WrongCount {
                line,
                keyword,
                takes,
            } => write!(f, "line {line}: '{keyword}' takes {takes}"),
            ParseError::NegativeRadius { line, r } => write!(
                f,
                "line {line}: a meridian's radius cannot be negative, got {r}"
            ),
            ParseError::UnknownKeyword { line, keyword } => {
                write!(f, "line {line}: unknown keyword '{keyword}'")
            }
            ParseError::Missing { keyword } => write!(f, "no '{keyword}' line"),
            ParseError::Shape(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for ParseError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ParseError::Shape(e) => Some(e),
            _ => None,
        }
    }
}

impl From<BSplineError> for ParseError {
    fn from(e: BSplineError) -> Self {
        ParseError::Shape(e)
    }
}

/// The lines that carry content, as (line number, tokens): comments from
/// `#` and blank lines dropped.
fn content_lines(text: &str) -> impl Iterator<Item = (usize, Vec<&str>)> {
    text.lines().enumerate().filter_map(|(i, raw)| {
        let content = raw.split('#').next().unwrap_or("");
        let tok: Vec<&str> = content.split_whitespace().collect();
        (!tok.is_empty()).then_some((i + 1, tok))
    })
}

fn number(line: usize, tok: &str) -> Result<f64, ParseError> {
    match tok.parse::<f64>() {
        Ok(v) if v.is_finite() => Ok(v),
        _ => Err(ParseError::BadNumber {
            line,
            text: tok.to_string(),
        }),
    }
}

fn numbers(line: usize, tok: &[&str]) -> Result<Vec<f64>, ParseError> {
    tok.iter().map(|t| number(line, t)).collect()
}

/// The values after a keyword, which must number exactly `N`.
fn values<const N: usize>(
    line: usize,
    keyword: &'static str,
    takes: &'static str,
    tok: &[&str],
) -> Result<[f64; N], ParseError> {
    let wrong = ParseError::WrongCount {
        line,
        keyword,
        takes,
    };
    let tok: [&str; N] = tok.try_into().map_err(|_| wrong)?;
    let mut out = [0.0; N];
    for (o, t) in out.iter_mut().zip(tok) {
        *o = number(line, t)?;
    }
    Ok(out)
}

fn degree(line: usize, keyword: &'static str, tok: &[&str]) -> Result<usize, ParseError> {
    let [text] = tok else {
        return Err(ParseError::WrongCount {
            line,
            keyword,
            takes: "one whole number",
        });
    };
    text.parse::<usize>().map_err(|_| ParseError::BadDegree {
        line,
        text: text.to_string(),
    })
}

fn required<T>(value: Option<T>, keyword: &'static str) -> Result<T, ParseError> {
    value.ok_or(ParseError::Missing { keyword })
}

/// Read the text of a `.spline`: a meridian, one statement per line, with
/// `#` comments and blank lines ignored.
///
/// ```text
/// degree 3
/// knots 0 0 0 0 0.5 1 1 1 1
/// pole 0 12
/// pole 6 11
/// ...
/// weights 1 1 1 1 1      # optional: absent means non-rational
/// ```
pub fn parse_spline(text: &str) -> Result<BSplineCurve, ParseError> {
    let mut deg: Option<usize> = None;
    let mut knots: Option<Vec<f64>> = None;
    let mut weights: Option<Vec<f64>> = None;
    let mut poles: Vec<(f64, f64)> = Vec::new();

    for (line, tok) in content_lines(text) {
        let rest = &tok[1..];
        match tok[0] {
            "degree" => deg = Some(degree(line, "degree", rest)?),
            "knots" => knots = Some(numbers(line, rest)?),
            "weights" => weights = Some(numbers(line, rest)?),
            "pole" => {
                let [r, z] = values(line, "pole", "two numbers (r z)", rest)?;
                if r < 0.0 {
                    return Err(ParseError::NegativeRadius { line, r });
                }
                poles.push((r, z));
            }
            other => {
                return Err(ParseError::UnknownKeyword {
                    line,
                    keyword: other.to_string(),
                })
            }
        }
    }

    let deg = required(deg, "degree")?;
    let knots = required(knots, "knots")?;
    if poles.is_empty() {
        return Err(ParseError::Missing { keyword: "pole" });
    }
    Ok(BSplineCurve::new(deg, knots, poles, weights)?)
}

/// Read the text of a `.patch`: a surface, one statement per line, with `#`
/// comments and blank lines ignored.
///
/// ```text
/// degree_u 3
/// degree_v 3
/// knots_u 0 0 0 0 1 1 1 1
/// knots_v 0 0 0 0 1 1 1 1
/// pole 0 0 0          # row-major: n_u rows of n_v control points (x y z)
/// ...
/// weights 1 1 ...     # optional: absent means non-rational; row-major
/// ```
///
/// The size of the net is implied by the knot vectors, so there are no
/// counts to disagree with them.
pub fn parse_patch(text: &str) -> Result<BSplineSurface, ParseError> {
    let mut degree_u: Option<usize> = None;
    let mut degree_v: Option<usize> = None;
    let mut knots_u: Option<Vec<f64>> = None;
    let mut knots_v: Option<Vec<f64>> = None;
    let mut weights: Option<Vec<f64>> = None;
    let mut poles: Vec<P3> = Vec::new();

    for (line, tok) in content_lines(text) {
        let rest = &tok[1..];
        match tok[0] {
            "degree_u" => degree_u = Some(degree(line, "degree_u", rest)?),
            "degree_v" => degree_v = Some(degree(line, "degree_v", rest)?),
            "knots_u" => knots_u = Some(numbers(line, rest)?),
            "knots_v" => knots_v = Some(numbers(line, rest)?),
            "weights" => weights = Some(numbers(line, rest)?),
            "pole" => {
                let [x, y, z] = values(line, "pole", "three numbers (x y z)", rest)?;
                poles.push(P3::new(x, y, z));
            }
            other => {
                return Err(ParseError::UnknownKeyword {
                    line,
                    keyword: other.to_string(),
                })
            }
        }
    }

    let degree_u = required(degree_u, "degree_u")?;
    let degree_v = required(degree_v, "degree_v")?;
    let knots_u = required(knots_u, "knots_u")?;
    let knots_v = required(knots_v, "knots_v")?;
    if poles.is_empty() {
        return Err(ParseError::Missing { keyword: "pole" });
    }
    Ok(BSplineSurface::new(
        degree_u, degree_v, knots_u, knots_v, poles, weights,
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bedev_math::Portable as _;

    fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
        (a.0 - b.0).phypot(a.1 - b.1)
    }

    fn curve(degree: usize, knots: &[f64], poles: &[(f64, f64)]) -> BSplineCurve {
        BSplineCurve::new(degree, knots.to_vec(), poles.to_vec(), None).unwrap()
    }

    /// The weight that makes a rational quadratic an exact quarter circle.
    fn arc_weight() -> f64 {
        std::f64::consts::FRAC_PI_4.pcos()
    }

    /// A rational quadratic through three control points with weights
    /// (1, cos 45°, 1): an exact quarter circle when the points make a right
    /// angle with equal legs.
    fn quarter_arc(poles: [(f64, f64); 3]) -> BSplineCurve {
        BSplineCurve::new(
            2,
            vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            poles.to_vec(),
            Some(vec![1.0, arc_weight(), 1.0]),
        )
        .unwrap()
    }

    #[test]
    fn a_degree_1_curve_is_its_control_polyline() {
        let c = curve(
            1,
            &[0.0, 0.0, 0.5, 1.0, 1.0],
            &[(0.0, 0.0), (2.0, 4.0), (6.0, 4.0)],
        );
        assert!(dist(c.eval(0.0), (0.0, 0.0)) < 1e-12);
        assert!(dist(c.eval(0.5), (2.0, 4.0)) < 1e-12);
        assert!(dist(c.eval(1.0), (6.0, 4.0)) < 1e-12);
        assert!(dist(c.eval(0.25), (1.0, 2.0)) < 1e-12);
        assert!(dist(c.eval(0.75), (4.0, 4.0)) < 1e-12);
    }

    #[test]
    fn a_rational_quarter_circle_is_exact() {
        let r = 7.0;
        let c = quarter_arc([(r, 0.0), (r, r), (0.0, r)]);
        for k in 0..=20 {
            let u = k as f64 / 20.0;
            let radius = dist(c.eval(u), (0.0, 0.0));
            assert!((radius - r).abs() < 1e-9, "u={u} radius={radius}");
        }
        assert!(dist(c.eval(0.0), (r, 0.0)) < 1e-12);
        assert!(dist(c.eval(1.0), (0.0, r)) < 1e-12);
        let m = r / 2.0f64.sqrt();
        assert!(dist(c.eval(0.5), (m, m)) < 1e-9);
    }

    #[test]
    fn the_first_derivative_matches_a_finite_difference() {
        let c = curve(
            3,
            &[0.0, 0.0, 0.0, 0.0, 0.4, 1.0, 1.0, 1.0, 1.0],
            &[
                (0.0, 12.0),
                (6.0, 11.0),
                (11.0, 8.0),
                (13.0, 3.0),
                (12.0, 0.0),
            ],
        );
        let h = 1e-6;
        for k in 1..10 {
            let u = k as f64 / 10.0;
            let (_, d1) = c.eval_d1(u);
            let fp = c.eval(u + h);
            let fm = c.eval(u - h);
            let fd = ((fp.0 - fm.0) / (2.0 * h), (fp.1 - fm.1) / (2.0 * h));
            assert!(dist(d1, fd) < 1e-4, "u={u} {d1:?} vs {fd:?}");
        }
    }

    #[test]
    fn curvature_is_one_over_the_radius_and_positive_turning_left() {
        // Clockwise, from the top of a circle of radius 8 to its right side.
        let right_turn = quarter_arc([(0.0, 8.0), (8.0, 8.0), (8.0, 0.0)]);
        // Anticlockwise, about (20, 20), radius 10.
        let left_turn = quarter_arc([(10.0, 20.0), (10.0, 10.0), (20.0, 10.0)]);
        for k in 1..10 {
            let u = k as f64 / 10.0;
            let kr = right_turn.signed_curvature(u).unwrap();
            assert!((kr + 1.0 / 8.0).abs() < 1e-7, "right turn u={u}: {kr}");
            let kl = left_turn.signed_curvature(u).unwrap();
            assert!((kl - 1.0 / 10.0).abs() < 1e-7, "left turn u={u}: {kl}");
        }
    }

    #[test]
    fn curvature_is_absent_where_the_curve_stands_still() {
        let still = curve(1, &[0.0, 0.0, 1.0, 1.0], &[(3.0, 3.0), (3.0, 3.0)]);
        assert_eq!(still.signed_curvature(0.5), None);
    }

    #[test]
    fn distinct_knots_are_the_span_boundaries() {
        let c = curve(
            1,
            &[0.0, 0.0, 0.5, 0.5, 0.7, 1.0, 1.0],
            &[(0.0, 5.0), (1.0, 4.0), (2.0, 3.0), (3.0, 2.0), (4.0, 1.0)],
        );
        assert_eq!(c.distinct_knots(), [0.0, 0.5, 0.7, 1.0]);
        assert_eq!(c.domain(), (0.0, 1.0));
    }

    const SPLINE: &str = "\
# a small cap meridian
degree 3
knots 0 0 0 0 0.4 1 1 1 1
pole 0 12
pole 6 11
pole 11 8
pole 13 3
pole 12 0
";

    #[test]
    fn spline_text_reads_to_the_curve_it_describes() {
        let c = parse_spline(SPLINE).unwrap();
        assert_eq!(c.degree, 3);
        assert_eq!(c.poles.len(), 5);
        assert_eq!(c.weights, vec![1.0; 5]);
        assert!(dist(c.eval(0.0), (0.0, 12.0)) < 1e-12);
        assert!(dist(c.eval(1.0), (12.0, 0.0)) < 1e-12);
    }

    #[test]
    fn broken_spline_text_is_refused_with_its_reason() {
        assert_eq!(
            parse_spline("degree 3\nknots 0 0 1 1\npole 0 0\npole 1 1\n"),
            Err(ParseError::Shape(BSplineError::TooFewKnots {
                along: Along::Curve,
                degree: 3,
                needed: 8,
                got: 4
            }))
        );
        assert_eq!(
            parse_spline("degree 1\nknots 0 0 1 1\npole -1 0\npole 1 1\n"),
            Err(ParseError::NegativeRadius { line: 3, r: -1.0 })
        );
        assert_eq!(
            parse_spline("knots 0 0 1 1\npole 0 0\npole 1 1\n"),
            Err(ParseError::Missing { keyword: "degree" })
        );
        assert_eq!(
            parse_spline("degree 1\nknots 0 0 1 1\npole 0 0\n"),
            Err(ParseError::Shape(BSplineError::PoleCount {
                expected: 2,
                got: 1
            }))
        );
        assert_eq!(
            parse_spline("degree 1\n\nknots 0 0 nan 1\n"),
            Err(ParseError::BadNumber {
                line: 3,
                text: "nan".to_string()
            })
        );
        assert_eq!(
            parse_spline("degree 1\nknots 0 0 1 1\npole 0 0\npole 1 1\nweights 1 0\n"),
            Err(ParseError::Shape(BSplineError::Weight { value: 0.0 }))
        );
        assert_eq!(
            parse_spline("degree 1\nnots 0 0 1 1\n"),
            Err(ParseError::UnknownKeyword {
                line: 2,
                keyword: "nots".to_string()
            })
        );
    }

    #[test]
    fn a_curve_is_refused_for_each_way_its_knots_can_be_wrong() {
        let build = |degree: usize, knots: &[f64]| {
            let poles = vec![(1.0, 0.0); knots.len().saturating_sub(degree + 1)];
            BSplineCurve::new(degree, knots.to_vec(), poles, None)
        };
        let along = Along::Curve;
        assert_eq!(build(0, &[0.0, 1.0]), Err(BSplineError::Degree { along }));
        assert_eq!(
            build(1, &[0.0, 0.5, 0.2, 1.0]),
            Err(BSplineError::KnotsDecrease {
                along,
                before: 0.5,
                after: 0.2
            })
        );
        assert_eq!(
            build(1, &[0.0, 1.0, 1.0, 1.0]),
            Err(BSplineError::EmptyDomain { along })
        );
        assert_eq!(
            build(1, &[0.0, 0.0, f64::INFINITY, f64::INFINITY]),
            Err(BSplineError::NotFinite)
        );
    }

    // ---- the surface

    fn dist3(a: P3, b: [f64; 3]) -> f64 {
        (a - point(b)).length()
    }

    #[test]
    fn a_bilinear_patch_interpolates_its_corners_and_their_average() {
        let s = BSplineSurface::new(
            1,
            1,
            vec![0.0, 0.0, 1.0, 1.0],
            vec![0.0, 0.0, 1.0, 1.0],
            vec![
                P3::new(0.0, 0.0, 0.0),
                P3::new(0.0, 10.0, 2.0),
                P3::new(10.0, 0.0, 4.0),
                P3::new(10.0, 10.0, 6.0),
            ],
            None,
        )
        .unwrap();
        assert!(dist3(s.eval(0.0, 0.0), [0.0, 0.0, 0.0]) < 1e-12);
        assert!(dist3(s.eval(0.0, 1.0), [0.0, 10.0, 2.0]) < 1e-12);
        assert!(dist3(s.eval(1.0, 0.0), [10.0, 0.0, 4.0]) < 1e-12);
        assert!(dist3(s.eval(1.0, 1.0), [10.0, 10.0, 6.0]) < 1e-12);
        assert!(dist3(s.eval(0.5, 0.5), [5.0, 5.0, 3.0]) < 1e-12);
    }

    /// An exact sphere octant: the rational quarter circle turned a quarter
    /// turn, the tensor product of two exact arcs with weights w_i · w_j.
    /// u runs along the meridian from equator to pole, v around the axis.
    fn sphere_octant(r: f64) -> BSplineSurface {
        let c = arc_weight();
        let across = [r, r, 0.0]; // the meridian's distance from the axis
        let along = [0.0, r, r]; // and its position along it
        let w = [1.0, c, 1.0];
        let mut poles = Vec::new();
        let mut weights = Vec::new();
        for i in 0..3 {
            // The arc at this height: (x, 0) to (x, x) to (0, x).
            let (x, z) = (across[i], along[i]);
            let ring = [P3::new(x, 0.0, z), P3::new(x, x, z), P3::new(0.0, x, z)];
            for j in 0..3 {
                poles.push(ring[j]);
                weights.push(w[i] * w[j]);
            }
        }
        BSplineSurface::new(
            2,
            2,
            vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            poles,
            Some(weights),
        )
        .unwrap()
    }

    #[test]
    fn a_rational_sphere_octant_is_exact() {
        let r = 9.0;
        let s = sphere_octant(r);
        for ku in 0..=10 {
            for kv in 0..=10 {
                let p = s.eval(ku as f64 / 10.0, kv as f64 / 10.0);
                let radius = (p - P3::ORIGIN).length();
                assert!((radius - r).abs() < 1e-9, "u={ku} v={kv} radius={radius}");
            }
        }
        assert!(dist3(s.eval(0.0, 0.0), [r, 0.0, 0.0]) < 1e-12);
        assert!(dist3(s.eval(0.0, 1.0), [0.0, r, 0.0]) < 1e-12);
        assert!(dist3(s.eval(1.0, 0.0), [0.0, 0.0, r]) < 1e-9);
    }

    #[test]
    fn surface_partials_match_finite_differences() {
        // A rational bicubic with an uneven net and uneven weights.
        let s = BSplineSurface::new(
            3,
            3,
            vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            (0..16)
                .map(|i| {
                    let (iu, iv) = ((i / 4) as f64, (i % 4) as f64);
                    P3::new(
                        8.0 * iu + iv,
                        8.0 * iv - 0.5 * iu,
                        (iu * iv).psin() * 5.0 + iu,
                    )
                })
                .collect(),
            Some((0..16).map(|i| 1.0 + 0.1 * ((i % 5) as f64)).collect()),
        )
        .unwrap();
        let h = 1e-5;
        let near = |got: V3, want: V3, tol: f64, what: &str| {
            assert!((got - want).length() < tol, "{what}: {got:?} vs {want:?}");
        };
        for ku in 1..5 {
            for kv in 1..5 {
                let (u, v) = (ku as f64 / 5.0, kv as f64 / 5.0);
                let d = s.eval_d2(u, v);
                let at = |du: f64, dv: f64| s.eval(u + du * h, v + dv * h) - P3::ORIGIN;
                let mid = at(0.0, 0.0);
                let fd_u = (at(1.0, 0.0) - at(-1.0, 0.0)) * (0.5 / h);
                let fd_v = (at(0.0, 1.0) - at(0.0, -1.0)) * (0.5 / h);
                let fd_uu = (at(1.0, 0.0) - mid * 2.0 + at(-1.0, 0.0)) * (1.0 / (h * h));
                let fd_vv = (at(0.0, 1.0) - mid * 2.0 + at(0.0, -1.0)) * (1.0 / (h * h));
                let fd_uv = (at(1.0, 1.0) - at(1.0, -1.0) - at(-1.0, 1.0) + at(-1.0, -1.0))
                    * (0.25 / (h * h));
                near(d.su, fd_u, 1e-4, "S_u");
                near(d.sv, fd_v, 1e-4, "S_v");
                near(d.suu, fd_uu, 1e-2, "S_uu");
                near(d.svv, fd_vv, 1e-2, "S_vv");
                near(d.suv, fd_uv, 1e-2, "S_uv");
                assert_eq!(s.eval_d1(u, v), (d.s, d.su, d.sv));
            }
        }
    }

    #[test]
    fn the_derivative_bounds_bound_the_derivatives() {
        // On the rational octant, where the weight terms matter.
        let s = sphere_octant(7.0);
        let (bu, bv) = (s.deriv_bound_u(), s.deriv_bound_v());
        for ku in 0..=40 {
            for kv in 0..=40 {
                let (_, su, sv) = s.eval_d1(ku as f64 / 40.0, kv as f64 / 40.0);
                assert!(su.length() <= bu + 1e-9, "|S_u|={} over {bu}", su.length());
                assert!(sv.length() <= bv + 1e-9, "|S_v|={} over {bv}", sv.length());
            }
        }
    }

    const PATCH_HEAD: &str = "degree_u 1\ndegree_v 1\nknots_u 0 0 1 1\nknots_v 0 0 1 1\n";

    #[test]
    fn patch_text_reads_to_the_surface_it_describes() {
        let text = format!(
            "# a flat sheet\n{PATCH_HEAD}pole 0 0 5\npole 0 10 5\npole 10 0 5\npole 10 10 5\n"
        );
        let s = parse_patch(&text).unwrap();
        assert_eq!((s.degree_u, s.degree_v, s.n_u, s.n_v), (1, 1, 2, 2));
        assert_eq!(s.weights, vec![1.0; 4]);
        assert!(dist3(s.eval(0.5, 0.5), [5.0, 5.0, 5.0]) < 1e-12);
    }

    #[test]
    fn broken_patch_text_is_refused_with_its_reason() {
        assert_eq!(
            parse_patch(&format!("{PATCH_HEAD}pole 0 0 0\npole 1 0 0\npole 0 1 0\n")),
            Err(ParseError::Shape(BSplineError::PoleCount {
                expected: 4,
                got: 3
            }))
        );
        assert_eq!(
            parse_patch("degree_u 1\nknots_u 0 0 1 1\nknots_v 0 0 1 1\npole 0 0 0\n"),
            Err(ParseError::Missing {
                keyword: "degree_v"
            })
        );
        assert_eq!(
            parse_patch("degree_u 1\ndegree_v 1\nknots_u 0 1 0 1\nknots_v 0 0 1 1\npole 0 0 0\n"),
            Err(ParseError::Shape(BSplineError::KnotsDecrease {
                along: Along::U,
                before: 1.0,
                after: 0.0
            }))
        );
        // A control point written the meridian's way, with two numbers.
        assert_eq!(
            parse_patch(&format!("{PATCH_HEAD}pole 0 0\n")),
            Err(ParseError::WrongCount {
                line: 5,
                keyword: "pole",
                takes: "three numbers (x y z)"
            })
        );
    }
}
