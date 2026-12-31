//! Runner limits, timeout diagnostics, and monotonic/fake clocks for watchdog enforcement.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mahjong_types::{BotId, DecisionKey, DispatchId, Phase, SeatId};
use serde::{Deserialize, Serialize};

/// Safety and timing limits enforced by [`crate::Runner`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunLimits {
    /// Maximum wall-clock duration allowed for a single bot decision.
    pub bot_timeout: Duration,
    /// Maximum response window duration for optional claims in bot games.
    pub response_limit: Duration,
    /// Maximum attempts allowed for a single unresolved obligation before returning `NoProgress`.
    pub max_attempts_per_obligation: u32,
    /// Maximum total decisions allowed in a single game before returning `NoProgress`.
    pub max_decisions_per_game: u32,
}

impl Default for RunLimits {
    fn default() -> Self {
        Self {
            bot_timeout: Duration::from_secs(5),
            response_limit: Duration::from_millis(100),
            max_attempts_per_obligation: 16,
            max_decisions_per_game: 1000,
        }
    }
}

/// Diagnostic payload returned when a bot exceeds [`RunLimits::bot_timeout`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeoutInfo {
    pub seat: SeatId,
    pub phase: Phase,
    pub dispatch_id: DispatchId,
    pub decision_key: DecisionKey,
    pub bot_id: Option<BotId>,
    pub elapsed: Duration,
    pub limit: Duration,
}

/// Monotonic clock abstraction for production and deterministic watchdog tests.
pub trait Clock: Send + Sync {
    fn now(&self) -> Duration;
}

/// Production monotonic clock backed by [`std::time::Instant`].
#[derive(Debug, Clone)]
pub struct MonotonicClock {
    origin: Instant,
}

impl MonotonicClock {
    pub fn new() -> Self {
        Self {
            origin: Instant::now(),
        }
    }
}

impl Default for MonotonicClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for MonotonicClock {
    fn now(&self) -> Duration {
        self.origin.elapsed()
    }
}

/// Deterministic clock for watchdog unit tests.
#[derive(Debug, Clone, Default)]
pub struct FakeClock {
    now: Arc<Mutex<Duration>>,
}

impl FakeClock {
    pub fn new(initial: Duration) -> Self {
        Self {
            now: Arc::new(Mutex::new(initial)),
        }
    }

    pub fn advance(&self, delta: Duration) {
        if let Ok(mut guard) = self.now.lock() {
            *guard += delta;
        }
    }

    pub fn set(&self, value: Duration) {
        if let Ok(mut guard) = self.now.lock() {
            *guard = value;
        }
    }
}

impl Clock for FakeClock {
    fn now(&self) -> Duration {
        self.now.lock().map(|g| *g).unwrap_or(Duration::ZERO)
    }
}
