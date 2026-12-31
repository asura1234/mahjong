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
        let (n, d) = if den < 0 {
            (
                num.checked_neg().ok_or(RatioError::Overflow)?,
                den.checked_neg().ok_or(RatioError::Overflow)?,
            )
        } else {
            (num, den)
        };
        let g = gcd_u128(n.unsigned_abs(), d.unsigned_abs()) as i128;
        Ok(Self {
            num: n / g,
            den: d / g,
        })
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
        let g = gcd_u128(self.den.unsigned_abs(), rhs.den.unsigned_abs()) as i128;
        let a_den = self.den / g;
        let b_den = rhs.den / g;
        let lhs_term = self.num.checked_mul(b_den).ok_or(RatioError::Overflow)?;
        let rhs_term = rhs.num.checked_mul(a_den).ok_or(RatioError::Overflow)?;
        let num = lhs_term.checked_add(rhs_term).ok_or(RatioError::Overflow)?;
        let den = a_den.checked_mul(rhs.den).ok_or(RatioError::Overflow)?;
        Self::new(num, den)
    }

    pub fn checked_sub(self, rhs: Self) -> Result<Self, RatioError> {
        let neg_rhs = Self {
            num: rhs.num.checked_neg().ok_or(RatioError::Overflow)?,
            den: rhs.den,
        };
        self.checked_add(neg_rhs)
    }

    pub fn checked_mul(self, rhs: Self) -> Result<Self, RatioError> {
        if self.num == 0 || rhs.num == 0 {
            return Ok(Self::ZERO);
        }
        let g1 = gcd_u128(self.num.unsigned_abs(), rhs.den.unsigned_abs()) as i128;
        let g2 = gcd_u128(rhs.num.unsigned_abs(), self.den.unsigned_abs()) as i128;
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
        let inv = Self::new(rhs.den, rhs.num)?;
        self.checked_mul(inv)
    }

    /// Lossy floating-point conversion for UI display only. Never use in ledger math.
    pub fn to_f64_lossy(self) -> f64 {
        (self.num as f64) / (self.den as f64)
    }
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
                compare_u128_mul(r1 as u128, other.den as u128, r2 as u128, self.den as u128)
            }
            ord => ord,
        }
    }
}

/// Exact comparison of `a * b` vs `c * d` for `u128` using 256-bit schoolbook multiplication.
fn compare_u128_mul(a: u128, b: u128, c: u128, d: u128) -> Ordering {
    mul_u128_wide(a, b).cmp(&mul_u128_wide(c, d))
}

fn mul_u128_wide(a: u128, b: u128) -> (u128, u128) {
    let a_lo = a as u64 as u128;
    let a_hi = a >> 64;
    let b_lo = b as u64 as u128;
    let b_hi = b >> 64;

    let lo_lo = a_lo * b_lo;
    let hi_lo = a_hi * b_lo;
    let lo_hi = a_lo * b_hi;
    let hi_hi = a_hi * b_hi;

    let mid = (lo_lo >> 64) + (hi_lo as u64 as u128) + (lo_hi as u64 as u128);
    let lo = (lo_lo & 0xFFFF_FFFF_FFFF_FFFF) | (mid << 64);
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
    fn mul(self, rhs: Self) -> Self::Output {
        self.checked_mul(rhs)
            .expect("ExactRatio multiplication overflow")
    }
}

impl Div for ExactRatio {
    type Output = ExactRatio;
    fn div(self, rhs: Self) -> Self::Output {
        self.checked_div(rhs)
            .expect("ExactRatio division by zero or overflow")
    }
}

impl Neg for ExactRatio {
    type Output = ExactRatio;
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
