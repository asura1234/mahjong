//! Exact rational arithmetic for 金豆 accounting (zero floating-point in ledger math).

use std::cmp::Ordering;
use std::fmt;
use std::iter::Sum;
use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

use serde::{Deserialize, Deserializer, Serialize};
use thiserror::Error;

/// Error returned when constructing or operating on an [`ExactRatio`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum RatioError {
    #[error("denominator cannot be zero")]
    ZeroDenominator,
    #[error("exact ratio arithmetic overflow")]
    Overflow,
}

/// Exact reduced rational number `num / den` with `den > 0`.
///
/// Used for all 金豆 ledger transfers and balances so fractional splits (such as `100 / 3`)
/// never lose precision. Serde preserves exact integer `{ num, den }` fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct ExactRatio {
    num: i128,
    den: i128,
}

impl Default for ExactRatio {
    fn default() -> Self {
        Self::ZERO
    }
}

impl ExactRatio {
    pub const ZERO: ExactRatio = ExactRatio { num: 0, den: 1 };
    pub const ONE: ExactRatio = ExactRatio { num: 1, den: 1 };

    /// Construct a reduced `ExactRatio`, normalizing sign so `den > 0`.
    pub fn new(num: i128, den: i128) -> Result<Self, RatioError> {
        if den == 0 {
            return Err(RatioError::ZeroDenominator);
        }
        if num == 0 {
            return Ok(Self::ZERO);
        }
        let (n, d) = (num.unsigned_abs(), den.unsigned_abs());
        let g = gcd_u128(n, d);
        Self::from_reduced(n / g, d / g, (num < 0) != (den < 0))
    }

    fn from_reduced(n: u128, d: u128, negative: bool) -> Result<Self, RatioError> {
        // The negative range has one extra representable magnitude (2^127).
        let num = if negative && n == i128::MIN.unsigned_abs() {
            i128::MIN
        } else {
            let n = i128::try_from(n).map_err(|_out_of_range| RatioError::Overflow)?;
            if negative {
                -n
            } else {
                n
            }
        };
        let den = i128::try_from(d).map_err(|_out_of_range| RatioError::Overflow)?;
        Ok(Self { num, den })
    }

    pub const fn from_int(value: i128) -> Self {
        Self { num: value, den: 1 }
    }

    pub const fn num(self) -> i128 {
        self.num
    }

    pub const fn den(self) -> i128 {
        self.den
    }

    pub const fn is_zero(self) -> bool {
        self.num == 0
    }

    pub const fn is_positive(self) -> bool {
        self.num > 0
    }

    pub const fn is_negative(self) -> bool {
        self.num < 0
    }

    pub fn abs(self) -> Result<Self, RatioError> {
        Ok(Self {
            num: self.num.checked_abs().ok_or(RatioError::Overflow)?,
            den: self.den,
        })
    }

    pub fn checked_add(self, rhs: Self) -> Result<Self, RatioError> {
        self.combine(rhs, false)
    }

    pub fn checked_sub(self, rhs: Self) -> Result<Self, RatioError> {
        self.combine(rhs, true)
    }

    fn combine(self, rhs: Self, subtract: bool) -> Result<Self, RatioError> {
        let g = gcd_u128(self.den.unsigned_abs(), rhs.den.unsigned_abs());
        let a = self.den.unsigned_abs() / g;
        let b = rhs.den.unsigned_abs() / g;
        let mut left = mul_u128_wide(self.num.unsigned_abs(), b);
        let mut right = mul_u128_wide(rhs.num.unsigned_abs(), a);
        let mut negative = self.is_negative();
        let same_sign = negative == (rhs.is_negative() ^ subtract);
        // Each cross product is below 2^254. The sum fits in two words.
        let (hi, lo) = if same_sign {
            let (lo, carry) = left.1.overflowing_add(right.1);
            (left.0 + right.0 + u128::from(carry), lo)
        } else {
            if left < right {
                std::mem::swap(&mut left, &mut right);
                negative = !negative;
            }
            let (lo, borrow) = left.1.overflowing_sub(right.1);
            (left.0 - right.0 - u128::from(borrow), lo)
        };
        // The inputs are reduced, so only factors of g can still cancel.
        if hi >= g {
            return Err(RatioError::Overflow);
        }
        let common = gcd_u128(div_rem_wide(hi, lo, g).1, g);
        if hi >= common {
            return Err(RatioError::Overflow);
        }
        let n = div_rem_wide(hi, lo, common).0;
        let d = a
            .checked_mul(rhs.den.unsigned_abs() / common)
            .ok_or(RatioError::Overflow)?;
        Self::from_reduced(n, d, negative)
    }

    pub fn checked_mul(self, rhs: Self) -> Result<Self, RatioError> {
        if self.num == 0 || rhs.num == 0 {
            return Ok(Self::ZERO);
        }
        let g1 = i128::try_from(gcd_u128(self.num.unsigned_abs(), rhs.den.unsigned_abs()))
            .map_err(|_out_of_range| RatioError::Overflow)?;
        let g2 = i128::try_from(gcd_u128(rhs.num.unsigned_abs(), self.den.unsigned_abs()))
            .map_err(|_out_of_range| RatioError::Overflow)?;
        let num = (self.num / g1)
            .checked_mul(rhs.num / g2)
            .ok_or(RatioError::Overflow)?;
        let den = (self.den / g2)
            .checked_mul(rhs.den / g1)
            .ok_or(RatioError::Overflow)?;
        Self::new(num, den)
    }

    pub fn checked_div(self, rhs: Self) -> Result<Self, RatioError> {
        if rhs.num == 0 {
            return Err(RatioError::ZeroDenominator);
        }
        // Cancel before forming a reciprocal whose denominator could be 2^127.
        let (a, b) = (self.num.unsigned_abs(), self.den.unsigned_abs());
        let (c, d) = (rhs.num.unsigned_abs(), rhs.den.unsigned_abs());
        let (g, h) = (gcd_u128(a, c), gcd_u128(b, d));
        let num = (a / g).checked_mul(d / h).ok_or(RatioError::Overflow)?;
        let den = (b / h).checked_mul(c / g).ok_or(RatioError::Overflow)?;
        Self::from_reduced(num, den, self.is_negative() != rhs.is_negative())
    }

    /// Lossy floating-point conversion for UI display only. Never use in ledger math.
    pub fn to_f64_lossy(self) -> f64 {
        (self.num as f64) / (self.den as f64)
    }
}

/// Divide a two-word magnitude by a positive denominator, with hi < d < 2^127.
fn div_rem_wide(mut hi: u128, lo: u128, d: u128) -> (u128, u128) {
    if hi == 0 {
        return (lo / d, lo % d);
    }
    let mut q = 0;
    for bit in (0..128).rev() {
        hi = (hi << 1) | ((lo >> bit) & 1);
        if hi >= d {
            hi -= d;
            q |= 1 << bit;
        }
    }
    (q, hi)
}

fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

impl Ord for ExactRatio {
    fn cmp(&self, other: &Self) -> Ordering {
        // Fast path when cross-multiplication does not overflow.
        if let (Some(lhs), Some(rhs)) = (
            self.num.checked_mul(other.den),
            other.num.checked_mul(self.den),
        ) {
            return lhs.cmp(&rhs);
        }
        // Overflow-safe exact comparison via integer + remainder decomposition.
        let (q1, r1) = (self.num.div_euclid(self.den), self.num.rem_euclid(self.den));
        let (q2, r2) = (
            other.num.div_euclid(other.den),
            other.num.rem_euclid(other.den),
        );
        match q1.cmp(&q2) {
            Ordering::Equal => {
                // Both remainders are non-negative and strictly less than their denominators.
                compare_u128_mul(
                    r1.unsigned_abs(),
                    other.den.unsigned_abs(),
                    r2.unsigned_abs(),
                    self.den.unsigned_abs(),
                )
            }
            ord @ (Ordering::Less | Ordering::Greater) => ord,
        }
    }
}

/// Exact comparison of `a * b` vs `c * d` for `u128` using 256-bit schoolbook multiplication.
fn compare_u128_mul(a: u128, b: u128, c: u128, d: u128) -> Ordering {
    mul_u128_wide(a, b).cmp(&mul_u128_wide(c, d))
}

fn mul_u128_wide(a: u128, b: u128) -> (u128, u128) {
    let mask = u128::from(u64::MAX);
    let a_lo = a & mask;
    let a_hi = a >> 64;
    let b_lo = b & mask;
    let b_hi = b >> 64;

    let lo_lo = a_lo * b_lo;
    let hi_lo = a_hi * b_lo;
    let lo_hi = a_lo * b_hi;
    let hi_hi = a_hi * b_hi;

    let mid = (lo_lo >> 64) + (hi_lo & mask) + (lo_hi & mask);
    let lo = (lo_lo & mask) | (mid << 64);
    let hi = hi_hi + (hi_lo >> 64) + (lo_hi >> 64) + (mid >> 64);
    (hi, lo)
}

impl PartialOrd for ExactRatio {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Add for ExactRatio {
    type Output = ExactRatio;
    #[expect(
        clippy::expect_used,
        reason = "The arithmetic operator must panic on an unrepresentable result to preserve its public contract."
    )]
    fn add(self, rhs: Self) -> Self::Output {
        self.checked_add(rhs).expect("ExactRatio addition overflow")
    }
}

impl AddAssign for ExactRatio {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

impl Sub for ExactRatio {
    type Output = ExactRatio;
    #[expect(
        clippy::expect_used,
        reason = "The arithmetic operator must panic on an unrepresentable result to preserve its public contract."
    )]
    fn sub(self, rhs: Self) -> Self::Output {
        self.checked_sub(rhs)
            .expect("ExactRatio subtraction overflow")
    }
}

impl SubAssign for ExactRatio {
    fn sub_assign(&mut self, rhs: Self) {
        *self = *self - rhs;
    }
}

impl Mul for ExactRatio {
    type Output = ExactRatio;
    #[expect(
        clippy::expect_used,
        reason = "The arithmetic operator must panic on an unrepresentable result to preserve its public contract."
    )]
    fn mul(self, rhs: Self) -> Self::Output {
        self.checked_mul(rhs)
            .expect("ExactRatio multiplication overflow")
    }
}

impl Div for ExactRatio {
    type Output = ExactRatio;
    #[expect(
        clippy::expect_used,
        reason = "The arithmetic operator must panic on an unrepresentable result to preserve its public contract."
    )]
    fn div(self, rhs: Self) -> Self::Output {
        self.checked_div(rhs)
            .expect("ExactRatio division by zero or overflow")
    }
}

impl Neg for ExactRatio {
    type Output = ExactRatio;
    #[expect(
        clippy::expect_used,
        reason = "The arithmetic operator must panic on an unrepresentable result to preserve its public contract."
    )]
    fn neg(self) -> Self::Output {
        ExactRatio {
            num: self
                .num
                .checked_neg()
                .expect("ExactRatio negation overflow"),
            den: self.den,
        }
    }
}

impl Sum for ExactRatio {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Self::ZERO, |acc, x| acc + x)
    }
}

impl fmt::Display for ExactRatio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.den == 1 {
            write!(f, "{}", self.num)
        } else {
            write!(f, "{}/{}", self.num, self.den)
        }
    }
}

impl<'de> Deserialize<'de> for ExactRatio {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct RawRatio {
            num: i128,
            den: i128,
        }
        let raw = RawRatio::deserialize(deserializer)?;
        ExactRatio::new(raw.num, raw.den).map_err(serde::de::Error::custom)
    }
}
