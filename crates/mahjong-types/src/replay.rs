//! Replay records, snapshots, saved training positions, archive catalogs, and history errors.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::action::{Action, DecisionKey, GameStatus, Phase};
use crate::arrangement::{HandLayout, SortPlan};
use crate::event::{Event, PendingOffer, ReplayPoint};
use crate::ids::{
    BranchId, EventId, GameId, HandId, NativeAmount, NativeScore, ObligationId, RecordRef, SeatId,
    SeatMap, StartingSeat,
};
use crate::rng::DeterministicRng;
use crate::ruleset::ResolvedRuleset;
use crate::tile::{Meld, PhysicalTileId, SeatTileId, TileKind};
use crate::view::{RevealedTile, SeatRestrictions, VisibleDiscard, VisibleEvent};
use crate::wall::WallStateSnapshot;

/// Current 牌谱 JSONL format schema version.
pub const HISTORY_FORMAT_VERSION: u32 = 1;

/// Visibility scope of a serialized game record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RecordView {
    Full,
    Seat(SeatId),
}

/// Origin of a recorded game.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GameSource {
    Player,
    SelfPlay,
    Evaluation,
    #[default]
    EngineTest,
}

/// Branch ancestry metadata stored in `game.json` / `FullRecord`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BranchMeta {
    pub branch: BranchId,
    pub parent: Option<BranchId>,
    pub fork_point: Option<ReplayPoint>,
}

/// Top-level metadata (`game.json`) for a local or archived game.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GameMeta {
    pub format_version: u32,
    pub engine_version: String,
    pub game_id: GameId,
    pub source: GameSource,
    pub view: RecordView,
    pub ruleset: ResolvedRuleset,
    pub seats: Vec<StartingSeat>,
    pub sorting: SeatMap<SortPlan>,
    pub active_branch: BranchId,
    pub branches: Vec<BranchMeta>,
    pub resume_point: ReplayPoint,
    pub last_durable_sequence: EventId,
    pub status: GameStatus,
}

/// Serializable per-seat private + public state inside a [`Snapshot`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SeatSnapshot {
    pub seat: SeatId,
    pub active: bool,
    pub score: NativeScore,
    pub hand: Vec<(PhysicalTileId, SeatTileId, TileKind)>,
    pub drawn: Option<SeatTileId>,
    pub layout: HandLayout,
    pub layout_revision: u64,
    pub melds: Vec<Meld>,
    pub discards: Vec<VisibleDiscard>,
    pub revealed: Vec<RevealedTile>,
    pub restrictions: SeatRestrictions,
}

/// Serializable pending simultaneous-claim window inside a [`Snapshot`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PendingWindowSnapshot {
    pub offer: Option<PendingOffer>,
    pub pending_keys: Vec<(DecisionKey, ObligationId)>,
    pub submitted_replies: Vec<(SeatId, Action)>,
    /// Number of submitted replies already recorded in the durable event stream.
    #[serde(default)]
    pub durable_replies: usize,
}

/// Exact serializable engine snapshot at one committed point (excludes live `SessionBinding`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Snapshot {
    #[serde(default)]
    pub source: GameSource,
    pub format_version: u32,
    pub engine_version: String,
    pub game_id: GameId,
    pub ruleset: ResolvedRuleset,
    pub branch: BranchId,
    pub hand: HandId,
    pub phase: Phase,
    pub dealer: SeatId,
    pub turn: Option<SeatId>,
    pub starting_seats: Vec<StartingSeat>,
    pub sorting: SeatMap<SortPlan>,
    pub seat_states: Vec<SeatSnapshot>,
    pub deposit_pool: NativeAmount,
    pub wall: WallStateSnapshot,
    pub rng: DeterministicRng,
    pub pending_window: Option<PendingWindowSnapshot>,
    pub cursor: ReplayPoint,
    pub next_event_id: u64,
    pub next_decision_id: u64,
    pub next_obligation_id: u64,
    pub next_window_id: u32,
    pub next_meld_id: u16,
    pub events: Vec<Event>,
}

/// Complete private game record across all branches.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FullRecord {
    pub meta: GameMeta,
    pub events: Vec<Event>,
}

impl FullRecord {
    /// The private opening event is the single source of deal provenance.
    pub fn deal_seed(&self) -> Option<&crate::DealSeedRecord> {
        match &self.events.first()?.kind {
            crate::EventKind::HandStarted(deal) => deal.deal_seed.as_ref(),
            crate::EventKind::BranchStarted(_)
            | crate::EventKind::Attempted(_)
            | crate::EventKind::Expired(_)
            | crate::EventKind::Violation(_)
            | crate::EventKind::Arranged { .. }
            | crate::EventKind::KongCompleted(_)
            | crate::EventKind::KongCandidates { .. }
            | crate::EventKind::FlowerExposed(_)
            | crate::EventKind::PostWinFlipped(_)
            | crate::EventKind::Drawn(_)
            | crate::EventKind::Discarded(_)
            | crate::EventKind::ClaimOpened(_)
            | crate::EventKind::ClaimsResolved(_)
            | crate::EventKind::Melded(_)
            | crate::EventKind::Won { .. }
            | crate::EventKind::Paid(_)
            | crate::EventKind::HandSettled(_)
            | crate::EventKind::GameEnded(_) => None,
        }
    }
}

/// Single-seat projected game export (cannot reconstruct hidden state or restore a full game).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SeatRecord {
    pub format_version: u32,
    pub engine_version: String,
    pub game_id: GameId,
    pub seat: SeatId,
    pub ruleset: ResolvedRuleset,
    pub seats: Vec<StartingSeat>,
    pub events: Vec<VisibleEvent>,
}

/// Mid-hand saved position for repeated scenario training starts (`positions.jsonl`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SavedPosition {
    pub source: RecordRef,
    /// Original source coordinates. A compact training snapshot has its own
    /// contiguous event numbering after omitted branch continuations.
    pub at: ReplayPoint,
    pub snapshot: Snapshot,
}

/// Shared archive catalog storing deduplicated resolved ruleset definitions by key.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveCatalog {
    pub rulesets: BTreeMap<String, ResolvedRuleset>,
}

impl ArchiveCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn key_for(ruleset: &ResolvedRuleset) -> String {
        // Archive identity includes rule IDs, notes and the complete frozen payload.
        // A model feature digest intentionally excludes some of this information.
        format!(
            "{}@{}#{}",
            ruleset.id,
            ruleset.version,
            crate::ruleset::canonical_digest(ruleset)
        )
    }

    pub fn register(&mut self, ruleset: ResolvedRuleset) -> String {
        let key = Self::key_for(&ruleset);
        match self.rulesets.entry(key.clone()) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(ruleset);
            }
            std::collections::btree_map::Entry::Occupied(entry) => {
                assert!(entry.get() == &ruleset, "archive ruleset digest collision");
            }
        }
        key
    }

    pub fn get(&self, key: &str) -> Option<&ResolvedRuleset> {
        self.rulesets.get(key)
    }
}

/// Errors returned by `ReplayJsonl` encoding and decoding.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum HistoryError {
    #[error("incompatible engine version {recorded}, expected {expected}")]
    IncompatibleEngine { recorded: String, expected: String },
    #[error("I/O error: {0}")]
    Io(String),
    #[error("invalid JSONL record on line {0}")]
    InvalidLine(u64),
    #[error("unsupported format version: {0}")]
    UnsupportedVersion(u32),
    #[error("missing catalog definition: {0}")]
    MissingDefinition(String),
    #[error("wrong record view (e.g. seat export cannot be read as full game)")]
    WrongView,
    #[error("broken or non-monotonic event sequence")]
    BrokenSequence,
    #[error("invalid or inconsistent saved position")]
    InvalidPosition,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_window_defaults_legacy_durable_count_and_preserves_new_counts() {
        let mut window: PendingWindowSnapshot = serde_json::from_str(
            r#"{"offer":null,"pending_keys":[],"submitted_replies":[[0,"Pass"]]}"#,
        )
        .unwrap();
        assert_eq!(window.durable_replies, 0);
        window.durable_replies = 1;
        let saved = serde_json::to_string(&window).unwrap();
        assert_eq!(
            serde_json::from_str::<PendingWindowSnapshot>(&saved).unwrap(),
            window
        );
    }
}
