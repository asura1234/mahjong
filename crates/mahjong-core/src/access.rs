//! Unforgeable runtime seat access tokens (`SessionBinding` and `SeatAccess`).
//!
//! Both types have strictly private fields, no public constructors, and no `Serialize`/`Deserialize`
//! implementations so external crates and bots can never forge, mutate, or persist seat bindings.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};

use mahjong_types::{EngineError, SeatId, SeatMap};

#[allow(dead_code)]
static NEXT_SESSION_NONCE: AtomicU64 = AtomicU64::new(1);

/// Opaque runtime-only binding identifying one live `Game` instance's current seat-binding epoch.
///
/// Intentionally has private fields, no public constructor, and no serde derives.
/// Never persisted in snapshots or replay records.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct SessionBinding {
    nonce: u64,
}

impl fmt::Debug for SessionBinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionBinding(..)")
    }
}

#[allow(dead_code)]
impl SessionBinding {
    /// Create a runtime session binding with an explicit nonce (crate-internal only).
    pub(crate) const fn new_runtime(session_nonce: u64) -> Self {
        Self {
            nonce: session_nonce,
        }
    }

    /// Allocate a globally unique monotonic runtime session binding (crate-internal only).
    pub(crate) fn fresh_runtime() -> Self {
        let nonce = NEXT_SESSION_NONCE.fetch_add(1, Ordering::Relaxed);
        Self { nonce }
    }

    /// Numeric session nonce for scoping [`mahjong_types::ProjectionScope`] cursors (crate-internal only).
    pub(crate) const fn nonce(self) -> u64 {
        self.nonce
    }
}

/// Engine-issued, unforgeable capability binding one controller to one [`SeatId`] on one live `Game`.
///
/// Intentionally has private fields, no public constructor, and no serde derives.
/// Rebinding, restore, replay, fork, and mid-hand resume allocate a new `SessionBinding`,
/// automatically invalidating all prior `SeatAccess` tokens.
#[derive(PartialEq, Eq, Hash)]
pub struct SeatAccess {
    session: SessionBinding,
    seat: SeatId,
}

impl fmt::Debug for SeatAccess {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SeatAccess(..)")
    }
}

#[allow(dead_code)]
impl SeatAccess {
    /// Issue a new [`SeatAccess`] token for `(session, seat)` (crate-internal only).
    pub(crate) const fn issue_seat_access(session: SessionBinding, seat: SeatId) -> Self {
        Self { session, seat }
    }

    /// Verify that this token belongs to `session` AND matches `expected_seat`.
    ///
    /// Must be called **before** looking up any decision or inspecting tiles; returns
    /// `Err(EngineError::AccessDenied)` identically on any session or seat mismatch.
    pub(crate) fn verify(
        &self,
        session: SessionBinding,
        expected_seat: SeatId,
    ) -> Result<(), EngineError> {
        if self.session == session && self.seat == expected_seat {
            Ok(())
        } else {
            Err(EngineError::AccessDenied)
        }
    }

    /// Verify that this token belongs to `session` and return its authorized [`SeatId`].
    ///
    /// Used by `Game::view` and `Game::visible_since`, where the recipient is derived solely
    /// from the binding.
    pub(crate) fn verify_session(&self, session: SessionBinding) -> Result<SeatId, EngineError> {
        if self.session == session {
            Ok(self.seat)
        } else {
            Err(EngineError::AccessDenied)
        }
    }

    /// Authorized seat of this token (crate-internal only).
    pub(crate) const fn seat(&self) -> SeatId {
        self.seat
    }
}

/// Bind a fresh set of [`SeatAccess`] tokens for all `seats` under `session`.
///
/// External callers cannot invoke this without a crate-internal [`SessionBinding`].
pub(crate) fn bind_seats_helper(
    session: SessionBinding,
    seats: impl IntoIterator<Item = SeatId>,
) -> SeatMap<SeatAccess> {
    SeatMap::from_entries(
        seats
            .into_iter()
            .map(|seat| (seat, SeatAccess::issue_seat_access(session, seat))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use mahjong_types::SeatCount;

    #[test]
    fn seat_access_accepts_matching_session_and_seat() {
        let session = SessionBinding::new_runtime(100);
        let bindings = bind_seats_helper(session, SeatCount::Four.seats());
        assert_eq!(bindings.len(), 4);

        let east = bindings.get(SeatId::EAST).unwrap();
        assert_eq!(east.seat(), SeatId::EAST);
        assert_eq!(east.verify(session, SeatId::EAST), Ok(()));
        assert_eq!(east.verify_session(session), Ok(SeatId::EAST));
    }

    #[test]
    fn seat_access_rejects_cross_seat_and_stale_session() {
        let session_a = SessionBinding::new_runtime(101);
        let session_b = SessionBinding::new_runtime(102);

        let bindings_a = bind_seats_helper(session_a, SeatCount::Four.seats());
        let east_a = bindings_a.get(SeatId::EAST).unwrap();

        // Cross-seat request (East token trying to access West's decision) -> AccessDenied.
        assert_eq!(
            east_a.verify(session_a, SeatId::WEST),
            Err(EngineError::AccessDenied)
        );

        // Stale session (old token used after rebind/restore/fork) -> AccessDenied.
        assert_eq!(
            east_a.verify(session_b, SeatId::EAST),
            Err(EngineError::AccessDenied)
        );
        assert_eq!(
            east_a.verify_session(session_b),
            Err(EngineError::AccessDenied)
        );

        // Fresh runtime bindings always produce distinct nonces.
        let s1 = SessionBinding::fresh_runtime();
        let s2 = SessionBinding::fresh_runtime();
        assert_ne!(s1, s2);
        assert_ne!(s1.nonce(), s2.nonce());
    }
}
