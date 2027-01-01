//! Pure-Rust deterministic PRNG reproducible across native and WebAssembly targets.

use serde::{Deserialize, Serialize};

use crate::ids::ShuffleSeed;

/// Deterministic Xoshiro256** PRNG seeded via SplitMix64 from `(ShuffleSeed, stream_tag)`.
///
/// State is compact, serializable, and strictly platform-independent (identical outputs on
/// x86_64, aarch64, and wasm32).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DeterministicRng {
    #[serde(deserialize_with = "deserialize_state")]
    state: [u64; 4],
}

fn deserialize_state<'de, D: serde::Deserializer<'de>>(d: D) -> Result<[u64; 4], D::Error> {
    let state = <[u64; 4]>::deserialize(d)?;
    if state == [0; 4] {
        return Err(serde::de::Error::custom("all-zero xoshiro state"));
    }
    Ok(state)
}

impl DeterministicRng {
    /// Create a deterministic PRNG from a [`ShuffleSeed`] and stream tag.
    pub fn from_seed(seed: ShuffleSeed, stream_tag: u64) -> Self {
        let mut sm = seed.0 ^ stream_tag.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let s0 = splitmix64_next(&mut sm);
        let s1 = splitmix64_next(&mut sm);
        let s2 = splitmix64_next(&mut sm);
        let s3 = splitmix64_next(&mut sm);
        // Ensure state is never all-zero.
        let state = if (s0 | s1 | s2 | s3) == 0 {
            [1, 2, 3, 4]
        } else {
            [s0, s1, s2, s3]
        };
        Self { state }
    }

    /// Derive an independent child stream without disturbing the parent's remaining sequence.
    pub fn fork(&self, stream_tag: u64) -> Self {
        let derived = self.clone().next_u64();
        Self::from_seed(ShuffleSeed(derived), stream_tag)
    }

    /// Generate the next `u64` using Xoshiro256**.
    pub fn next_u64(&mut self) -> u64 {
        let result = self.state[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);

        let t = self.state[1] << 17;

        self.state[2] ^= self.state[0];
        self.state[3] ^= self.state[1];
        self.state[1] ^= self.state[2];
        self.state[0] ^= self.state[3];

        self.state[2] ^= t;
        self.state[3] = self.state[3].rotate_left(45);

        result
    }

    pub fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }

    /// Unbiased uniform integer in `0..upper`. Panics if `upper == 0`.
    pub fn gen_range_u64(&mut self, upper: u64) -> u64 {
        assert!(upper > 0, "upper bound must be > 0");
        let zone = u64::MAX - (u64::MAX % upper);
        loop {
            let v = self.next_u64();
            if v < zone {
                return v % upper;
            }
        }
    }

    /// Unbiased uniform `usize` in `0..upper` using 64-bit arithmetic for 32/64-bit parity.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "The sample is strictly below the usize upper bound."
    )]
    pub fn gen_range_usize(&mut self, upper: usize) -> usize {
        self.gen_range_u64(upper as u64) as usize
    }

    /// Roll a fair die with `sides` faces, returning a value in `1..=sides`.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "The sample is strictly below the u8 side count."
    )]
    pub fn roll_die(&mut self, sides: u8) -> u8 {
        assert!(sides > 0, "die sides must be > 0");
        (self.gen_range_u64(u64::from(sides)) as u8) + 1
    }

    /// Unbiased Fisher-Yates shuffle in-place.
    pub fn shuffle<T>(&mut self, slice: &mut [T]) {
        if slice.len() <= 1 {
            return;
        }
        for i in (1..slice.len()).rev() {
            let j = self.gen_range_usize(i + 1);
            slice.swap(i, j);
        }
    }
}

fn splitmix64_next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}
