//! Portable, deterministic math: points, vectors, the transcendental
//! functions, and snapping before print.
//!
//! `f64::sin` and its kin call the operating system's C math library, and
//! Windows and Linux disagree in the last bit. A last bit is enough to flip
//! a tie or a threshold and change the output. The `Portable` methods call
//! the pure-Rust `libm` instead, so every platform computes the same bits.
//! Use `x.psin()`, never `x.sin()`. Arithmetic, `sqrt`, `abs`, `floor` and
//! the like are exact everywhere and stay as they are.

use std::ops::{Add, Mul, Neg, Sub};

/// The transcendental functions, computed the same on every platform.
pub trait Portable: Sized {
    fn psin(self) -> Self;
    fn pcos(self) -> Self;
    fn ptan(self) -> Self;
    fn pasin(self) -> Self;
    fn pacos(self) -> Self;
    fn patan(self) -> Self;
    fn patan2(self, x: Self) -> Self;
    fn phypot(self, other: Self) -> Self;
    fn pexp(self) -> Self;
    fn pln(self) -> Self;
    fn ppowf(self, n: Self) -> Self;
    fn pcbrt(self) -> Self;
    fn psin_cos(self) -> (Self, Self);
}

impl Portable for f64 {
    fn psin(self) -> f64 {
        libm::sin(self)
    }
    fn pcos(self) -> f64 {
        libm::cos(self)
    }
    fn ptan(self) -> f64 {
        libm::tan(self)
    }
    fn pasin(self) -> f64 {
        libm::asin(self)
    }
    fn pacos(self) -> f64 {
        libm::acos(self)
    }
    fn patan(self) -> f64 {
        libm::atan(self)
    }
    fn patan2(self, x: f64) -> f64 {
        libm::atan2(self, x)
    }
    fn phypot(self, other: f64) -> f64 {
        libm::hypot(self, other)
    }
    fn pexp(self) -> f64 {
        libm::exp(self)
    }
    fn pln(self) -> f64 {
        libm::log(self)
    }
    fn ppowf(self, n: f64) -> f64 {
        libm::pow(self, n)
    }
    fn pcbrt(self) -> f64 {
        libm::cbrt(self)
    }
    fn psin_cos(self) -> (f64, f64) {
        (libm::sin(self), libm::cos(self))
    }
}

impl Portable for f32 {
    fn psin(self) -> f32 {
        libm::sinf(self)
    }
    fn pcos(self) -> f32 {
        libm::cosf(self)
    }
    fn ptan(self) -> f32 {
        libm::tanf(self)
    }
    fn pasin(self) -> f32 {
        libm::asinf(self)
    }
    fn pacos(self) -> f32 {
        libm::acosf(self)
    }
    fn patan(self) -> f32 {
        libm::atanf(self)
    }
    fn patan2(self, x: f32) -> f32 {
        libm::atan2f(self, x)
    }
    fn phypot(self, other: f32) -> f32 {
        libm::hypotf(self, other)
    }
    fn pexp(self) -> f32 {
        libm::expf(self)
    }
    fn pln(self) -> f32 {
        libm::logf(self)
    }
    fn ppowf(self, n: f32) -> f32 {
        libm::powf(self, n)
    }
    fn pcbrt(self) -> f32 {
        libm::cbrtf(self)
    }
    fn psin_cos(self) -> (f32, f32) {
        (libm::sinf(self), libm::cosf(self))
    }
}

/// A value on its way to print, rounded to a millionth of a micron first.
///
/// A ramp over sixteen equal steps computes -0.5625 give or take the last
/// bit, and that bit chooses between `-0.562` and `-0.563` at three
/// decimals. Snapped, the noise is gone before the decimals are cut. Every
/// number that is formatted for output goes through here.
pub fn snap(v: f64) -> f64 {
    (v * 1e9).round() / 1e9
}

/// How long a move of `far` takes that starts at rest and ends at rest:
/// it gains speed by `acceleration` until it goes at `rate`, goes on at
/// `rate`, and loses speed by `acceleration` to stop where it ends. A
/// move too short to come to `rate` gains speed for half its way and
/// loses it for the other half. `rate` is a length in one unit of time
/// and `acceleration` a length in that unit of time squared, both above
/// nothing; what is given is in that unit of time.
pub fn rest_to_rest(far: f64, rate: f64, acceleration: f64) -> f64 {
    // As far as the move goes while it comes to its rate and to rest.
    let ramps = rate * rate / acceleration;
    if far >= ramps {
        far / rate + rate / acceleration
    } else {
        2.0 * (far / acceleration).sqrt()
    }
}

/// A number as it is said with so many decimal places, to a person or to
/// a machine: snapped, then cut to them. Nothing is never said with a
/// sign, whichever side of it the number was on before it was cut.
pub fn said(v: f64, places: usize) -> String {
    let text = format!("{:.*}", places, snap(v));
    match text.strip_prefix('-') {
        Some(digits) if digits.chars().all(|c| c == '0' || c == '.') => digits.to_string(),
        _ => text,
    }
}

/// A number in a sentence, said as [`said`] says it with the decimal
/// places the sentence asks for, as in `{:.3}`, and with three where it
/// asks for none.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Said(pub f64);

impl std::fmt::Display for Said {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&said(self.0, f.precision().unwrap_or(3)))
    }
}

/// A point in a setup frame, millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct P3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

/// A direction. Callers that need unit length say so in their own docs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct V3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl V3 {
    pub const X: V3 = V3::new(1.0, 0.0, 0.0);
    pub const Y: V3 = V3::new(0.0, 1.0, 0.0);
    pub const Z: V3 = V3::new(0.0, 0.0, 1.0);

    pub const fn new(x: f64, y: f64, z: f64) -> V3 {
        V3 { x, y, z }
    }

    pub fn dot(self, other: V3) -> f64 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn cross(self, other: V3) -> V3 {
        V3::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }

    pub fn length(self) -> f64 {
        self.dot(self).sqrt()
    }

    /// The same direction at unit length, or `None` for the zero vector.
    pub fn unit(self) -> Option<V3> {
        let len = self.length();
        (len > 0.0).then(|| self * (1.0 / len))
    }
}

impl P3 {
    pub const ORIGIN: P3 = P3::new(0.0, 0.0, 0.0);

    pub const fn new(x: f64, y: f64, z: f64) -> P3 {
        P3 { x, y, z }
    }
}

impl Add for V3 {
    type Output = V3;
    fn add(self, o: V3) -> V3 {
        V3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl Sub for V3 {
    type Output = V3;
    fn sub(self, o: V3) -> V3 {
        V3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl Neg for V3 {
    type Output = V3;
    fn neg(self) -> V3 {
        V3::new(-self.x, -self.y, -self.z)
    }
}

impl Mul<f64> for V3 {
    type Output = V3;
    fn mul(self, k: f64) -> V3 {
        V3::new(self.x * k, self.y * k, self.z * k)
    }
}

/// The vector from one point to another.
impl Sub for P3 {
    type Output = V3;
    fn sub(self, o: P3) -> V3 {
        V3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl Add<V3> for P3 {
    type Output = P3;
    fn add(self, v: V3) -> P3 {
        P3::new(self.x + v.x, self.y + v.y, self.z + v.z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snap_removes_last_bit_noise_before_the_decimals_are_cut() {
        // Sixteen equal steps to -0.5625, one bit either side of it.
        let exact = -0.5625_f64;
        let above = f64::from_bits(exact.to_bits() - 1);
        let below = f64::from_bits(exact.to_bits() + 1);
        assert_eq!(snap(above), exact);
        assert_eq!(snap(below), exact);
        assert_eq!(format!("{:.3}", snap(above)), format!("{:.3}", snap(below)));
    }

    #[test]
    fn a_number_said_is_never_negative_nothing() {
        assert_eq!(said(-0.0, 3), "0.000");
        assert_eq!(said(-0.0004, 3), "0.000");
        assert_eq!(said(-1e-12, 3), "0.000");
        assert_eq!(said(-0.4, 0), "0");
        assert_eq!(said(-0.0005, 3), "-0.001");
        assert_eq!(said(-4.0, 3), "-4.000");
        assert_eq!(said(0.0004, 3), "0.000");
        // Said in a sentence, with the decimals the sentence asks for.
        assert_eq!(
            format!("({:.3}, {:.3}, {:.1})", Said(-0.0), Said(-4.0), Said(-0.04)),
            "(0.000, -4.000, 0.0)"
        );
        assert_eq!(format!("{}", Said(-0.00001)), "0.000");
    }

    #[test]
    fn a_number_said_is_snapped_before_its_decimals_are_cut() {
        let exact = -0.5625_f64;
        let above = f64::from_bits(exact.to_bits() - 1);
        let below = f64::from_bits(exact.to_bits() + 1);
        assert_eq!(said(above, 3), said(below, 3));
        assert_eq!(said(1.0005, 2), format!("{:.2}", snap(1.0005)));
    }

    #[test]
    fn snap_is_idempotent() {
        for v in [0.1 + 0.2, -1.0 / 3.0, 123.456_789_012_345, 0.0] {
            assert_eq!(snap(snap(v)), snap(v));
        }
    }

    #[test]
    fn sin_cos_together_equal_sin_and_cos_apart() {
        for a in [0.0_f64, 0.3, 1.0, 2.5, -4.0] {
            assert_eq!(a.psin_cos(), (a.psin(), a.pcos()));
        }
    }

    #[test]
    fn portable_functions_hit_their_exact_values() {
        assert_eq!(0.0_f64.psin(), 0.0);
        assert_eq!(0.0_f64.pcos(), 1.0);
        assert_eq!(3.0_f64.phypot(4.0), 5.0);
        assert_eq!(27.0_f64.pcbrt(), 3.0);
        assert_eq!(1.0_f64.patan2(1.0), std::f64::consts::FRAC_PI_4);
    }

    #[test]
    fn cross_of_two_axes_is_the_third() {
        assert_eq!(V3::X.cross(V3::Y), V3::Z);
        assert_eq!(V3::Y.cross(V3::Z), V3::X);
        assert_eq!(V3::Z.cross(V3::X), V3::Y);
    }

    #[test]
    fn a_point_plus_the_vector_to_another_is_the_other() {
        let a = P3::new(1.0, 2.0, 3.0);
        let b = P3::new(-4.0, 0.5, 9.0);
        assert_eq!(a + (b - a), b);
    }

    #[test]
    fn a_move_from_rest_to_rest_takes_its_way_at_its_rate_and_one_ramp_more() {
        // At 600 with 7200: 0.5 to come to the rate, over 25, and as
        // much to rest.
        assert_eq!(
            rest_to_rest(100.0, 600.0, 7200.0),
            100.0 / 600.0 + 1.0 / 12.0
        );
        // Just long enough to come to the rate: two ramps and no more.
        assert_eq!(rest_to_rest(50.0, 600.0, 7200.0), 2.0 / 12.0);
        // Shorter, it never comes to it: half the way gaining speed.
        assert_eq!(
            rest_to_rest(8.0, 600.0, 7200.0),
            2.0 * (8.0f64 / 7200.0).sqrt()
        );
        assert_eq!(rest_to_rest(0.0, 600.0, 7200.0), 0.0);
        // It is never less than the way at the rate, grows with the way,
        // and comes to the way at the rate as the acceleration grows.
        let mut before = 0.0;
        for tenth in 1..2000 {
            let far = f64::from(tenth) / 10.0;
            let took = rest_to_rest(far, 600.0, 7200.0);
            assert!(took > far / 600.0 && took > before, "{far}");
            before = took;
        }
        let quick = rest_to_rest(100.0, 600.0, 7.2e12);
        assert!((quick - 100.0 / 600.0).abs() < 1e-9);
    }

    #[test]
    fn the_zero_vector_has_no_unit() {
        assert_eq!(V3::new(0.0, 0.0, 0.0).unit(), None);
        assert_eq!(V3::new(0.0, 0.0, 5.0).unit(), Some(V3::Z));
    }
}
