//! Seat-projected observations, visible events, cursors, and public seat summaries.

use serde::{Deserialize, Serialize};

use crate::action::{OfferedTile, Phase, Resolution};
use crate::arrangement::{ArrangementView, HandLayout, VisibleMovement};
use crate::event::Violation;
use crate::ids::{BranchId, HandId, NativeScore, ObligationId, SeatId, SeatMap};
use crate::rule::DeclarationKind;
use crate::scoring::{WinScore, WinSource};
use crate::settlement::{Settlement, Transfer};
use crate::tile::{MeldId, MeldKind, SeatTileId, Suit, TileKind, TileRef};

/// Scope binding a [`SeatCursor`] to one session, hand, branch, and recipient seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProjectionScope {
    pub session_nonce: u64,
    pub hand: HandId,
    pub branch: BranchId,
    pub seat: SeatId,
}

/// Caller-held incremental cursor for `Game::visible_since`.
///
/// Intentionally NOT `Serialize`/`Deserialize` so live session cursors are never persisted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SeatCursor {
    scope: ProjectionScope,
    offset: usize,
}

impl SeatCursor {
    pub const fn new(scope: ProjectionScope, offset: usize) -> Self {
        Self { scope, offset }
    }

    pub const fn scope(&self) -> ProjectionScope {
        self.scope
    }

    pub const fn offset(&self) -> usize {
        self.offset
    }
}

/// Incremental visible event batch returned by `Game::visible_since`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatDelta {
    pub events: Vec<VisibleEvent>,
    pub next: SeatCursor,
}

/// Projected meld visible on the table.
///
/// `tiles` uses `Option<TileKind>` so concealed kongs can hide faces when the ruleset requires it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VisibleMeld {
    pub id: MeldId,
    pub kind: MeldKind,
    pub tiles: Vec<Option<TileKind>>,
    pub from: Option<SeatId>,
}

/// One discard entry in a seat's public river.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VisibleDiscard {
    pub tile: TileKind,
    pub claimed: bool,
    pub riichi_declaration: bool,
}

/// Explicitly revealed tile belonging to a seat (e.g., exposed flower, 亮倒 tile, 血流 win area).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RevealedTile {
    pub kind: TileKind,
    pub reason: String,
}

/// Public state of one seat at the table.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PublicSeat {
    pub seat: SeatId,
    pub active: bool,
    pub score: NativeScore,
    pub concealed_count: u8,
    pub melds: Vec<VisibleMeld>,
    pub discards: Vec<VisibleDiscard>,
    pub revealed: Vec<RevealedTile>,
    pub declared: Vec<DeclarationKind>,
    pub missing_suit: Option<Suit>,
}

/// Restrictions known to the acting seat itself (never leaked to other seats).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SeatRestrictions {
    pub missing_suit: Option<Suit>,
    pub in_furiten: bool,
    pub missed_win_pass: bool,
    pub post_chi_forbidden: Option<TileKind>,
    pub declared: Vec<DeclarationKind>,
    pub riichi_locked: bool,
    pub arrange_edits_remaining: Option<u8>,
}

/// Public fact emitted in a [`VisibleEvent`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PublicFact {
    Discarded {
        seat: SeatId,
        tile: TileKind,
    },
    Melded {
        seat: SeatId,
        meld: VisibleMeld,
    },
    FlowerExposed {
        seat: SeatId,
        tile: TileKind,
    },
    Declared {
        seat: SeatId,
        kind: DeclarationKind,
    },
    /// The exposed part of the declaring player's hand, without private handles.
    HandRevealed {
        seat: SeatId,
        tiles: Vec<TileKind>,
    },
    /// Only the sets shown to establish the opening awards.
    OpeningEvidence {
        seat: SeatId,
        tiles: Vec<TileKind>,
    },
    PostWinFlipped {
        label: String,
        tiles: Vec<TileKind>,
    },
    MissingSuitsRevealed(SeatMap<Suit>),
    KongCandidates {
        seat: SeatId,
        candidates: [TileKind; 2],
    },
    ClaimsResolved(Resolution),
    Won {
        seat: SeatId,
        source: WinSource,
        score: WinScore,
    },
    Paid(Transfer),
    HandSettled(Settlement),
}

/// Own-seat private fact emitted in a [`VisibleEvent`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OwnFact {
    MissingSuitChosen(Suit),
    ExchangeSent(Vec<TileKind>),
    ExchangeReceived(Vec<TileKind>),
    Violation(Violation),
    Expired(ObligationId),
}

/// Single projected event visible to the authorized recipient seat.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VisibleEvent {
    OwnDeal(Vec<TileRef>),
    PublicDeal {
        seat: SeatId,
        count: u8,
    },
    OwnDraw(TileRef),
    OtherDraw {
        seat: SeatId,
        revealed: Option<TileKind>,
    },
    Offered(OfferedTile),
    Arranged(VisibleMovement),
    Public(PublicFact),
    Private(OwnFact),
}

/// Complete seat-projected observation built by `Game::view`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SeatView {
    pub seat: SeatId,
    pub phase: Phase,
    pub dealer: SeatId,
    pub turn: Option<SeatId>,
    pub hand: Vec<TileRef>,
    pub drawn: Option<SeatTileId>,
    pub own: SeatRestrictions,
    pub layout: HandLayout,
    pub others: SeatMap<ArrangementView>,
    pub table: Vec<PublicSeat>,
    pub remaining: u16,
    #[serde(default)]
    pub public_indicator_faces: Vec<TileKind>,
    pub history: Vec<VisibleEvent>,
}
