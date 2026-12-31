//! Rulesets, rule changes, resolved six-part runtime rulesets, canonical features, and rule errors.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ids::{RuleId, RulesetId, RulesetVersion, SeatCount};
use crate::ratio::ExactRatio;
use crate::rule::{
    ActionKind, BonusConfig, ClaimPriorityConfig, ClaimTimingConfig, ContinuationMode,
    DeclarationConfig, ExchangeDirection, HandPattern, KongPaymentRule, PatternAwardSpec,
    ReferenceWinSpec, Rule, SelfDrawPaymentRule, SettlementRule, TileInventorySpec, WildcardConfig,
};
use crate::wall::WallProcedure;

/// Bounded override applied to a base [`Ruleset`] before dealing.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RuleChange {
    Set(Rule),
    Remove(RuleId),
}

/// Which rules may be overridden on a named [`Ruleset`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChangePolicy {
    Locked,
    AllowRules(Vec<RuleId>),
    AllowAny,
}

/// Named, versioned collection of reusable [`Rule`]s.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Ruleset {
    pub id: RulesetId,
    pub version: RulesetVersion,
    pub name: String,
    pub rules: Vec<Rule>,
    pub allowed_changes: ChangePolicy,
}

/// Part 1 of a resolved ruleset: 开局与牌具.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SetupRules {
    pub seat_count: SeatCount,
    pub starting_hand_size: u8,
    pub tile_inventory: TileInventorySpec,
    pub wall_procedure: WallProcedure,
    pub exchange: Option<ExchangeSpec>,
    pub require_missing_suit: bool,
    pub bonuses: Vec<BonusConfig>,
    pub wildcards: Vec<WildcardConfig>,
}

/// Resolved 换三张 configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ExchangeSpec {
    pub count: u8,
    pub same_suit: bool,
    pub direction_rule: ExchangeDirection,
}

/// Part 2 of a resolved ruleset: 行牌与操作.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ActionRules {
    pub supported_actions: Vec<ActionKind>,
    pub declarations: Vec<DeclarationConfig>,
    pub priority: ClaimPriorityConfig,
    pub timing: ClaimTimingConfig,
}

/// Part 3 of a resolved ruleset: 牌型与胡牌条件.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WinRules {
    pub accepted_shapes: Vec<HandPattern>,
    pub min_score_points: i128,
    pub min_score_excludes_bonus: bool,
    pub require_qualifying_pattern: bool,
    pub allow_opening_win: bool,
    pub allow_flower_win: bool,
}

/// Part 4 of a resolved ruleset: 番型与计分.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ScoringRules {
    pub patterns: Vec<PatternAwardSpec>,
    pub max_fan: Option<u32>,
    pub max_native: Option<i128>,
    pub base_points: i128,
}

/// Part 5 of a resolved ruleset: 金豆结算.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PaymentRules {
    pub self_draw: SelfDrawPaymentRule,
    pub kong_rules: Vec<KongPaymentRule>,
    pub settlement_rules: Vec<SettlementRule>,
    pub reference_win: ReferenceWinSpec,
}

/// Part 6 of a resolved ruleset: 续局与终局.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EndRules {
    pub continuation: ContinuationMode,
}

/// Immutable, validated runtime representation of a resolved ruleset.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ResolvedRuleset {
    pub id: RulesetId,
    pub version: RulesetVersion,
    pub rules: Vec<Rule>,
    pub setup: SetupRules,
    pub actions: ActionRules,
    pub winning: WinRules,
    pub scoring: ScoringRules,
    pub payments: PaymentRules,
    pub continuation: EndRules,
    /// Exact 金豆 per 1 native point (`reference_win.target_beans / reference_win.reference_native_gain`).
    pub reference_rate: ExactRatio,
    /// True for practice/provisional editions until house terms are finalized.
    pub provisional: bool,
    pub edition_note: String,
}

impl ResolvedRuleset {
    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    pub const fn seat_count(&self) -> SeatCount {
        self.setup.seat_count
    }

    /// Convert a native point delta to exact 金豆 using the frozen reference rate.
    pub fn native_to_beans(&self, native: impl Into<ExactRatio>) -> ExactRatio {
        native.into() * self.reference_rate
    }

    /// Derive the versioned, name-independent canonical [`RuleFeatures`] for models and parity tests.
    pub fn features(&self) -> RuleFeatures {
        let mut accepted_shapes = self.winning.accepted_shapes.clone();
        accepted_shapes.sort();
        accepted_shapes.dedup();

        let mut settlement_rules = self.payments.settlement_rules.clone();
        settlement_rules.sort();
        settlement_rules.dedup();

        let mut features = RuleFeatures {
            schema_version: RuleFeatures::CURRENT_SCHEMA_VERSION,
            seat_count: self.setup.seat_count,
            starting_hand_size: self.setup.starting_hand_size,
            tile_inventory: self.setup.tile_inventory.clone(),
            has_exchange: self.setup.exchange.is_some(),
            has_missing_suit: self.setup.require_missing_suit,
            allows_chi: self.actions.supported_actions.contains(&ActionKind::Chi),
            allows_pong: self.actions.supported_actions.contains(&ActionKind::Pong),
            allows_kong: self.actions.supported_actions.contains(&ActionKind::Kong),
            allows_riichi: self.actions.supported_actions.contains(&ActionKind::Riichi),
            allows_flowers: !self.setup.bonuses.is_empty(),
            has_wildcards: !self.setup.wildcards.is_empty(),
            continuation: self.continuation.continuation,
            min_score_points: self.winning.min_score_points,
            min_score_excludes_bonus: self.winning.min_score_excludes_bonus,
            max_fan: self.scoring.max_fan,
            max_native: self.scoring.max_native,
            claim_priority: self.actions.priority.clone(),
            self_draw_payment: self.payments.self_draw,
            settlement_rules,
            accepted_shapes,
            canonical_hash: String::new(),
        };
        features.canonical_hash = features.compute_canonical_hash();
        features
    }
}

/// Versioned, canonical public description of a resolved ruleset for the playing model.
///
/// Independent of display name, ruleset ID, or clause ordering.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RuleFeatures {
    pub schema_version: u32,
    pub seat_count: SeatCount,
    pub starting_hand_size: u8,
    pub tile_inventory: TileInventorySpec,
    pub has_exchange: bool,
    pub has_missing_suit: bool,
    pub allows_chi: bool,
    pub allows_pong: bool,
    pub allows_kong: bool,
    pub allows_riichi: bool,
    pub allows_flowers: bool,
    pub has_wildcards: bool,
    pub continuation: ContinuationMode,
    pub min_score_points: i128,
    pub min_score_excludes_bonus: bool,
    pub max_fan: Option<u32>,
    pub max_native: Option<i128>,
    pub claim_priority: ClaimPriorityConfig,
    pub self_draw_payment: SelfDrawPaymentRule,
    pub settlement_rules: Vec<SettlementRule>,
    pub accepted_shapes: Vec<HandPattern>,
    /// Deterministic 64-bit FNV-1a hex digest of the canonical serialized features.
    pub canonical_hash: String,
}

impl RuleFeatures {
    pub const CURRENT_SCHEMA_VERSION: u32 = 1;

    /// Compute a deterministic 64-bit FNV-1a hex digest over all canonical fields (excluding `canonical_hash`).
    pub fn compute_canonical_hash(&self) -> String {
        let mut copy = self.clone();
        copy.canonical_hash.clear();
        let bytes = serde_json::to_vec(&copy).unwrap_or_default();
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for b in bytes {
            hash ^= b as u64;
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        format!("{hash:016x}")
    }
}

/// Errors produced when validating or resolving a [`Ruleset`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RuleError {
    #[error("duplicate rule id: {0}")]
    DuplicateRuleId(RuleId),
    #[error("change to rule {0} is forbidden by ruleset change policy")]
    ForbiddenChange(RuleId),
    #[error("ruleset must define exactly one SetSeatCount effect")]
    MissingSeatCount,
    #[error("ruleset defines multiple conflicting SetSeatCount effects")]
    MultipleSeatCounts,
    #[error("rule {rule} references hidden fact '{fact}' inside an action or mask hook")]
    HiddenFactInActionHook { rule: RuleId, fact: String },
    #[error("conflicting continuation rules (e.g. 血战到底 and 血流成河 cannot both be enabled)")]
    ConflictingContinuation,
    #[error("conflicting effects: {0}")]
    ConflictingEffect(String),
    #[error("incomplete violation plan in rule {0}")]
    IncompleteViolationPlan(RuleId),
    #[error("invalid reference win specification (native gain must be positive)")]
    InvalidReferenceWin,
    #[error("invalid rule parameter: {0}")]
    InvalidParameter(String),
}
