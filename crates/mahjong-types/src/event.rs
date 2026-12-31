//! Full authoritative engine events and transition payloads (private to the trusted host).

use serde::{Deserialize, Serialize};

use crate::action::{Action, ClaimSource, DecisionKey, GameResult, GameStatus, Resolution};
use crate::adjudication::ViolationPlan;
use crate::arrangement::{EditOrigin, LayoutEdit};
use crate::ids::{BranchId, EventId, HandId, NativeScore, ObligationId, SeatId, SeatMap, WindowId};
use crate::scoring::{DrawCause, WinScore, WinSource};
use crate::settlement::{Settlement, Transfer};
use crate::tile::{BonusRole, Meld, MeldId, MeldKind, PhysicalTileId, TileKind};
use crate::wall::WallStateSnapshot;

/// Committed gameplay violation record.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Violation {
    pub offender: SeatId,
    pub plan: ViolationPlan,
    pub obligation: ObligationId,
}

/// Privileged shuffle provenance. Fixed-wall imports may have no seed.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DealSeedRecord {
    pub seed: crate::ShuffleSeed,
    pub generator_version: String,
    pub stream_tag: u64,
}

/// Private opening deal record stored once per hand in full history.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Deal {
    pub hand: HandId,
    pub dealer: SeatId,
    #[serde(default)]
    pub dealer_streak: u8,
    #[serde(default)]
    pub honba: u16,
    #[serde(default)]
    pub deal_seed: Option<DealSeedRecord>,
    pub wall: WallStateSnapshot,
    pub hands: SeatMap<Vec<(PhysicalTileId, TileKind)>>,
    pub starting_scores: SeatMap<NativeScore>,
}

/// Authoritative tile draw record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Draw {
    pub seat: SeatId,
    pub tile: PhysicalTileId,
    pub kind: TileKind,
    pub cause: DrawCause,
    /// True only when a rule explicitly reveals the drawn face to other seats.
    pub revealed: bool,
}

/// Authoritative discard record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Discard {
    pub seat: SeatId,
    pub tile: PhysicalTileId,
    pub kind: TileKind,
    pub from_row: u8,
    pub from_slot: u8,
    pub is_tsumogiri: bool,
    pub linked_kong: Option<EventId>,
}

/// Authoritative pending claim offer opened by a discard or robbable declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PendingOffer {
    pub window: WindowId,
    pub tile: PhysicalTileId,
    pub kind: TileKind,
    pub source: ClaimSource,
    pub from: SeatId,
    pub original_meld: Option<MeldId>,
}

/// Authoritative completed kong record.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KongRecord {
    pub seat: SeatId,
    pub meld_id: MeldId,
    pub kind: MeldKind,
    pub tiles: Vec<(PhysicalTileId, TileKind)>,
    pub from: Option<SeatId>,
}

/// Authoritative exposed flower/bonus record.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FlowerRecord {
    pub seat: SeatId,
    pub tile: PhysicalTileId,
    pub kind: TileKind,
    pub role: BonusRole,
}

/// Authoritative post-win flipped tile record (e.g. 抓鸟, 捉鸡, 买马).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PostWinFlipRecord {
    pub label: String,
    pub tiles: Vec<(PhysicalTileId, TileKind)>,
}

/// Replay point identifying an exact committed event boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ReplayPoint {
    pub hand: HandId,
    pub branch: BranchId,
    pub sequence: EventId,
}

/// Authoritative event payload.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EventKind {
    HandStarted(Deal),
    BranchStarted(ReplayPoint),
    Attempted(Action),
    Expired(ObligationId),
    Violation(Violation),
    Arranged {
        seat: SeatId,
        edit: LayoutEdit,
        revision: u64,
        origin: EditOrigin,
    },
    KongCompleted(KongRecord),
    KongCandidates {
        seat: SeatId,
        kong_event_id: EventId,
        candidates: [(PhysicalTileId, TileKind); 2],
    },
    FlowerExposed(FlowerRecord),
    PostWinFlipped(PostWinFlipRecord),
    Drawn(Draw),
    Discarded(Discard),
    ClaimOpened(PendingOffer),
    ClaimsResolved(Resolution),
    Melded(Meld),
    Won {
        seat: SeatId,
        source: WinSource,
        score: WinScore,
    },
    Paid(Transfer),
    HandSettled(Settlement),
    GameEnded(GameResult),
}

/// One committed engine event in sequence order.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Event {
    pub sequence: EventId,
    pub hand: HandId,
    pub branch: BranchId,
    pub cause: Option<DecisionKey>,
    pub kind: EventKind,
}

/// Result of a synchronous `Game::start`, `Game::submit`, or `Game::fork` transition.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Transition {
    pub events: Vec<Event>,
    pub status: GameStatus,
}
