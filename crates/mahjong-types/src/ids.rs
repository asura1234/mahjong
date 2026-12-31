//! Seat identifiers, ordered seat maps, accounts, native amounts, and strongly-typed IDs.

use std::collections::BTreeMap;
use std::fmt;
use std::ops::{Add, AddAssign, Neg, Sub, SubAssign};

use serde::{Deserialize, Serialize};

/// Number of seats at the table. Preserved across retirements (e.g. 血战到底).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SeatCount {
    Three,
    Four,
}

impl SeatCount {
    pub const fn as_u8(self) -> u8 {
        match self {
            SeatCount::Three => 3,
            SeatCount::Four => 4,
        }
    }

    pub const fn as_usize(self) -> usize {
        self.as_u8() as usize
    }

    /// Iterate over all valid [`SeatId`]s in canonical order (`0..seat_count`).
    pub fn seats(self) -> impl Iterator<Item = SeatId> {
        (0..self.as_u8()).map(SeatId)
    }

    pub const fn contains(self, seat: SeatId) -> bool {
        seat.0 < self.as_u8()
    }
}

/// Zero-based seat index (`0..seat_count`).
///
/// Conventionally `0 = East, 1 = South, 2 = West, 3 = North` (or `0, 1, 2` for 3-seat tables).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SeatId(pub u8);

impl SeatId {
    pub const EAST: SeatId = SeatId(0);
    pub const SOUTH: SeatId = SeatId(1);
    pub const WEST: SeatId = SeatId(2);
    pub const NORTH: SeatId = SeatId(3);

    pub const fn index(self) -> usize {
        self.0 as usize
    }

    /// Next seat in turn order (counter-clockwise around the table).
    pub const fn next(self, count: SeatCount) -> SeatId {
        SeatId((self.0 + 1) % count.as_u8())
    }

    /// Previous seat in turn order (clockwise around the table).
    pub const fn prev(self, count: SeatCount) -> SeatId {
        let n = count.as_u8();
        SeatId((self.0 + n - 1) % n)
    }

    /// Counter-clockwise seat distance from `origin` to `self` in `0..count`.
    pub const fn offset_from(self, origin: SeatId, count: SeatCount) -> u8 {
        let n = count.as_u8();
        (self.0 + n - (origin.0 % n)) % n
    }
}

impl fmt::Display for SeatId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "seat:{}", self.0)
    }
}

/// Ordered map keyed by [`SeatId`], preserving the original table size even after retirements.
///
/// Serializes deterministically as an ordered list of `(SeatId, T)` pairs so JSON/JSONL
/// serialization is canonical and never depends on map key stringification.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SeatMap<T> {
    inner: BTreeMap<SeatId, T>,
}

impl<T> Default for SeatMap<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> SeatMap<T> {
    pub fn new() -> Self {
        Self {
            inner: BTreeMap::new(),
        }
    }

    pub fn from_entries(entries: impl IntoIterator<Item = (SeatId, T)>) -> Self {
        Self {
            inner: entries.into_iter().collect(),
        }
    }

    pub fn insert(&mut self, seat: SeatId, value: T) -> Option<T> {
        self.inner.insert(seat, value)
    }

    pub fn get(&self, seat: SeatId) -> Option<&T> {
        self.inner.get(&seat)
    }

    pub fn get_mut(&mut self, seat: SeatId) -> Option<&mut T> {
        self.inner.get_mut(&seat)
    }

    pub fn contains_key(&self, seat: SeatId) -> bool {
        self.inner.contains_key(&seat)
    }

    pub fn remove(&mut self, seat: SeatId) -> Option<T> {
        self.inner.remove(&seat)
    }

    pub fn len(&self) -> usize {
        self.inner.len()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (SeatId, &T)> {
        self.inner.iter().map(|(&k, v)| (k, v))
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (SeatId, &mut T)> {
        self.inner.iter_mut().map(|(&k, v)| (k, v))
    }

    pub fn keys(&self) -> impl Iterator<Item = SeatId> + '_ {
        self.inner.keys().copied()
    }

    pub fn values(&self) -> impl Iterator<Item = &T> {
        self.inner.values()
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.inner.values_mut()
    }

    pub fn map_values<U>(self, mut f: impl FnMut(SeatId, T) -> U) -> SeatMap<U> {
        SeatMap {
            inner: self.inner.into_iter().map(|(k, v)| (k, f(k, v))).collect(),
        }
    }
}

impl<T> IntoIterator for SeatMap<T> {
    type Item = (SeatId, T);
    type IntoIter = std::collections::btree_map::IntoIter<SeatId, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.into_iter()
    }
}

impl<T> FromIterator<(SeatId, T)> for SeatMap<T> {
    fn from_iter<I: IntoIterator<Item = (SeatId, T)>>(iter: I) -> Self {
        Self::from_entries(iter)
    }
}

impl<T: Serialize> Serialize for SeatMap<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let entries: Vec<(SeatId, &T)> = self.inner.iter().map(|(&k, v)| (k, v)).collect();
        entries.serialize(serializer)
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for SeatMap<T> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let entries = Vec::<(SeatId, T)>::deserialize(deserializer)?;
        let mut map = Self::new();
        for (seat, value) in entries {
            if map.insert(seat, value).is_some() {
                return Err(serde::de::Error::custom(format!("duplicate {seat}")));
            }
        }
        Ok(map)
    }
}

/// Starting roster entry for a seat.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StartingSeat {
    pub seat: SeatId,
    pub id: String,
    pub starting_score: NativeScore,
    #[serde(default)]
    pub is_bot_placeholder: bool,
}

/// Ledger account participating in transfers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Account {
    Seat(SeatId),
    DepositPool,
}

/// Signed native ruleset point delta (exact integer, never float).
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct NativeAmount(pub i128);

impl NativeAmount {
    pub const ZERO: NativeAmount = NativeAmount(0);

    pub const fn is_zero(self) -> bool {
        self.0 == 0
    }

    pub const fn abs(self) -> NativeAmount {
        NativeAmount(self.0.abs())
    }
}

impl Add for NativeAmount {
    type Output = NativeAmount;
    fn add(self, rhs: Self) -> Self::Output {
        NativeAmount(self.0 + rhs.0)
    }
}

impl AddAssign for NativeAmount {
    fn add_assign(&mut self, rhs: Self) {
        self.0 += rhs.0;
    }
}

impl Sub for NativeAmount {
    type Output = NativeAmount;
    fn sub(self, rhs: Self) -> Self::Output {
        NativeAmount(self.0 - rhs.0)
    }
}

impl SubAssign for NativeAmount {
    fn sub_assign(&mut self, rhs: Self) {
        self.0 -= rhs.0;
    }
}

impl Neg for NativeAmount {
    type Output = NativeAmount;
    fn neg(self) -> Self::Output {
        NativeAmount(-self.0)
    }
}

impl From<NativeAmount> for crate::ratio::ExactRatio {
    fn from(v: NativeAmount) -> Self {
        Self::from_int(v.0)
    }
}

#[cfg(test)]
mod native_amount_ratio_tests {
    use super::NativeAmount;
    use crate::ratio::ExactRatio;

    #[test]
    fn native_amount_converts_to_exact_ratio() {
        assert_eq!(ExactRatio::from(NativeAmount(5)), ExactRatio::from_int(5));
        assert_eq!(ExactRatio::from(NativeAmount(-3)), ExactRatio::from_int(-3));
    }
}

/// Cumulative seat score in native ruleset points (exact integer).
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct NativeScore(pub i128);

impl NativeScore {
    pub const ZERO: NativeScore = NativeScore(0);
}

impl Add<NativeAmount> for NativeScore {
    type Output = NativeScore;
    fn add(self, rhs: NativeAmount) -> Self::Output {
        NativeScore(self.0 + rhs.0)
    }
}

impl AddAssign<NativeAmount> for NativeScore {
    fn add_assign(&mut self, rhs: NativeAmount) {
        self.0 += rhs.0;
    }
}

impl Sub<NativeAmount> for NativeScore {
    type Output = NativeScore;
    fn sub(self, rhs: NativeAmount) -> Self::Output {
        NativeScore(self.0 - rhs.0)
    }
}

impl SubAssign<NativeAmount> for NativeScore {
    fn sub_assign(&mut self, rhs: NativeAmount) {
        self.0 -= rhs.0;
    }
}

macro_rules! string_id {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(
            Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(pub String);

        impl $name {
            pub fn new(value: impl Into<String>) -> Self {
                Self(value.into())
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl From<&str> for $name {
            fn from(value: &str) -> Self {
                Self(value.to_owned())
            }
        }

        impl From<String> for $name {
            fn from(value: String) -> Self {
                Self(value)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

macro_rules! uint_id {
    ($name:ident, $inner:ty, $doc:literal) => {
        #[doc = $doc]
        #[derive(
            Debug,
            Clone,
            Copy,
            Default,
            PartialEq,
            Eq,
            PartialOrd,
            Ord,
            Hash,
            Serialize,
            Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(pub $inner);

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.0)
            }
        }
    };
}

string_id!(GameId, "Stable identifier for a game.");
string_id!(BotId, "Identifier for a bot controller.");
string_id!(RulesetId, "Stable identifier for a ruleset.");
string_id!(RulesetVersion, "Version identifier for a ruleset.");
string_id!(RuleId, "Stable identifier for an individual rule.");
string_id!(
    PatternId,
    "Stable identifier for a scoring or hand pattern."
);
string_id!(
    ViolationCode,
    "Stable code identifying a gameplay violation."
);

uint_id!(HandId, u32, "Monotonic hand index within a game.");
uint_id!(
    BranchId,
    u32,
    "Branch identifier within a game (0 = original)."
);
uint_id!(WindowId, u32, "Decision window identifier within a hand.");
uint_id!(DecisionId, u64, "Unique decision identifier within a game.");
uint_id!(
    EventId,
    u64,
    "Monotonic event sequence number within a game."
);
uint_id!(
    ObligationId,
    u64,
    "Identifier linking retries/penalties to one obligation."
);
uint_id!(DispatchId, u64, "Runner-internal dispatch identifier.");
uint_id!(
    ShuffleSeed,
    u64,
    "Deterministic seed for wall shuffling and dice rolls."
);

/// Reference to a source game record (e.g., for saved training positions).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RecordRef {
    pub run_id: Option<String>,
    pub game_id: GameId,
    pub archive_path: Option<String>,
}
