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
use crate::wall::{DealOrder, SavedWall, WallProcedure};
use crate::{BlockReason, BonusRole, Clause, Effect, NativeAmount, Predicate};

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

/// Publication status of the edition, independent of its display name.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EditionStatus {
    #[default]
    Provisional,
    Finalized,
}

/// Named, versioned collection of reusable [`Rule`]s.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(from = "SavedDefinition")]
pub struct Ruleset {
    pub edition_status: EditionStatus,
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
#[expect(
    clippy::struct_excessive_bools,
    reason = "Independent serializable rule flags must retain their public JSON fields."
)]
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
#[serde(try_from = "SavedRuleset")]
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

// Before deal_order was recorded, only Botzone used private segments.
// Restrict that ID-based decision to migration of omitted fields.
fn legacy_order(id: &RulesetId) -> DealOrder {
    if id.as_str() == "mcr-botzone-136" {
        DealOrder::PrivateReverseSegments
    } else {
        DealOrder::SharedHead
    }
}

#[derive(Deserialize)]
struct SavedDefinition {
    #[serde(default)]
    edition_status: EditionStatus,
    id: RulesetId,
    version: RulesetVersion,
    name: String,
    rules: Vec<SavedRule>,
    allowed_changes: ChangePolicy,
}

impl From<SavedDefinition> for Ruleset {
    fn from(saved: SavedDefinition) -> Self {
        Self {
            rules: restore_rules(saved.rules, legacy_order(&saved.id)),
            id: saved.id,
            version: saved.version,
            name: saved.name,
            edition_status: saved.edition_status,
            allowed_changes: saved.allowed_changes,
        }
    }
}

#[derive(Deserialize)]
struct SavedRule {
    id: RuleId,
    clauses: Vec<SavedClause>,
}

#[derive(Deserialize)]
struct SavedClause {
    hook: crate::Hook,
    when: Predicate,
    effect: SavedEffect,
}

enum SavedEffect {
    Wall(SavedWall),
    Other(Effect),
}

// Read only the tag before delegating non-wall payloads to Effect. Buffering
// them as JSON values or untagged variants would lose full-width i128 scores.
impl<'de> Deserialize<'de> for SavedEffect {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::{
            value::EnumAccessDeserializer, DeserializeSeed, EnumAccess, IntoDeserializer,
            VariantAccess, Visitor,
        };

        struct Tagged<V>(String, V);

        impl<'de, V: VariantAccess<'de>> EnumAccess<'de> for Tagged<V> {
            type Error = V::Error;
            type Variant = V;

            fn variant_seed<T: DeserializeSeed<'de>>(
                self,
                seed: T,
            ) -> Result<(T::Value, V), V::Error> {
                Ok((seed.deserialize(self.0.into_deserializer())?, self.1))
            }
        }

        struct EffectVisitor;

        impl<'de> Visitor<'de> for EffectVisitor {
            type Value = SavedEffect;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a saved rule effect")
            }

            fn visit_enum<A: EnumAccess<'de>>(self, data: A) -> Result<Self::Value, A::Error> {
                let (tag, payload) = data.variant::<String>()?;
                if tag == "SetWallProcedure" {
                    return payload.newtype_variant().map(SavedEffect::Wall);
                }
                Effect::deserialize(EnumAccessDeserializer::new(Tagged(tag, payload)))
                    .map(SavedEffect::Other)
            }
        }

        d.deserialize_enum("Effect", &[], EffectVisitor)
    }
}

fn restore_rules(rules: Vec<SavedRule>, order: DealOrder) -> Vec<Rule> {
    rules
        .into_iter()
        .map(|rule| Rule {
            id: rule.id,
            clauses: rule
                .clauses
                .into_iter()
                .map(|clause| Clause {
                    hook: clause.hook,
                    when: clause.when,
                    effect: match clause.effect {
                        SavedEffect::Wall(saved) => {
                            Effect::SetWallProcedure(saved.into_wall(order))
                        }
                        SavedEffect::Other(effect) => effect,
                    },
                })
                .collect(),
        })
        .collect()
}

#[derive(Deserialize)]
struct SavedSetup {
    seat_count: SeatCount,
    starting_hand_size: u8,
    tile_inventory: TileInventorySpec,
    wall_procedure: SavedWall,
    exchange: Option<ExchangeSpec>,
    require_missing_suit: bool,
    bonuses: Vec<BonusConfig>,
    wildcards: Vec<WildcardConfig>,
}

impl SavedSetup {
    fn into_setup(self, order: DealOrder) -> SetupRules {
        SetupRules {
            seat_count: self.seat_count,
            starting_hand_size: self.starting_hand_size,
            tile_inventory: self.tile_inventory,
            wall_procedure: self.wall_procedure.into_wall(order),
            exchange: self.exchange,
            require_missing_suit: self.require_missing_suit,
            bonuses: self.bonuses,
            wildcards: self.wildcards,
        }
    }
}

// Validate the cached rate before a saved definition reaches any consumer.
#[derive(Deserialize)]
struct SavedRuleset {
    id: RulesetId,
    version: RulesetVersion,
    rules: Vec<SavedRule>,
    setup: SavedSetup,
    actions: ActionRules,
    winning: WinRules,
    scoring: ScoringRules,
    payments: PaymentRules,
    continuation: EndRules,
    reference_rate: ExactRatio,
    provisional: bool,
    edition_note: String,
}

impl TryFrom<SavedRuleset> for ResolvedRuleset {
    type Error = RuleError;

    fn try_from(saved: SavedRuleset) -> Result<Self, Self::Error> {
        let order = legacy_order(&saved.id);
        let rules = Self {
            id: saved.id,
            version: saved.version,
            rules: restore_rules(saved.rules, order),
            setup: saved.setup.into_setup(order),
            actions: saved.actions,
            winning: saved.winning,
            scoring: saved.scoring,
            payments: saved.payments,
            continuation: saved.continuation,
            reference_rate: saved.reference_rate,
            provisional: saved.provisional,
            edition_note: saved.edition_note,
        };
        rules.validate_reference_rate()?;
        Ok(rules)
    }
}

impl ResolvedRuleset {
    pub fn edition_status(&self) -> EditionStatus {
        if self.provisional {
            EditionStatus::Provisional
        } else {
            EditionStatus::Finalized
        }
    }

    pub fn validate_reference_rate(&self) -> Result<(), RuleError> {
        if self.payments.reference_win.bean_rate()? != self.reference_rate {
            return Err(RuleError::InvalidReferenceWin);
        }
        Ok(())
    }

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
            allows_flowers: self
                .setup
                .bonuses
                .iter()
                .any(|b| b.role == BonusRole::Flower),
            north_extraction: self
                .setup
                .bonuses
                .iter()
                .any(|b| b.role == BonusRole::NukiDora),
            has_wildcards: !self.setup.wildcards.is_empty(),
            continuation: self.continuation.continuation,
            min_score_points: self.winning.min_score_points,
            min_score_excludes_bonus: self.winning.min_score_excludes_bonus,
            max_fan: self.scoring.max_fan,
            max_native: self.scoring.max_native,
            claim_priority: self.actions.priority.clone(),
            self_draw_payment: self.payments.self_draw,
            settlement_rules: self.payments.settlement_rules.clone(),
            accepted_shapes: self.winning.accepted_shapes.clone(),
            gameplay: Some(Box::new(GameplayFeatures {
                wall_procedure: self.setup.wall_procedure.clone(),
                exchange: self.setup.exchange,
                bonuses: self.setup.bonuses.clone(),
                wildcards: self.setup.wildcards.clone(),
                supported_actions: self.actions.supported_actions.clone(),
                declarations: self.actions.declarations.clone(),
                timing: self.actions.timing.clone(),
                require_qualifying_pattern: self.winning.require_qualifying_pattern,
                allow_opening_win: self.winning.allow_opening_win,
                allow_flower_win: self.winning.allow_flower_win,
                base_points: self.scoring.base_points,
                patterns: self.scoring.patterns.clone(),
                kong_rules: self.payments.kong_rules.clone(),
                reference_native_gain: self.payments.reference_win.reference_native_gain,
                target_beans: self.payments.reference_win.target_beans,
                // Compiled fields above own the setup. Preserve live guards together
                // with their effects, without rule names or descriptive metadata.
                clauses: self
                    .rules
                    .iter()
                    .flat_map(|r| &r.clauses)
                    .filter(|c| {
                        matches!(
                            c.effect,
                            Effect::Legal
                                | Effect::Impossible(_)
                                | Effect::Punish(_)
                                | Effect::DenyWin(_)
                                | Effect::Award(_)
                                | Effect::AcceptShape(_)
                                | Effect::EndHand
                                | Effect::AdjustKong(_)
                                | Effect::ConfigureSettlement(_)
                        )
                    })
                    .cloned()
                    .collect(),
            })),
            canonical_hash: String::new(),
        };
        features.canonicalize();
        features.canonical_hash = canonical_digest(&features);
        features
    }
}

/// Versioned, canonical public description of a resolved ruleset for the playing model.
///
/// Independent of display name, ruleset ID, and the order of independent clauses.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Independent serializable rule flags must retain their public JSON fields."
)]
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
    #[serde(default)]
    pub north_extraction: bool,
    /// Absent only in legacy schema v1 inputs.
    #[serde(default)]
    pub gameplay: Option<Box<GameplayFeatures>>,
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

/// Gameplay parameters beyond the schema v1 summaries. The wall procedure is
/// public configuration and never contains actual rolls, seeds or wall tiles.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GameplayFeatures {
    pub wall_procedure: WallProcedure,
    pub exchange: Option<ExchangeSpec>,
    pub bonuses: Vec<BonusConfig>,
    pub wildcards: Vec<WildcardConfig>,
    pub supported_actions: Vec<ActionKind>,
    pub declarations: Vec<DeclarationConfig>,
    pub timing: ClaimTimingConfig,
    pub require_qualifying_pattern: bool,
    pub allow_opening_win: bool,
    pub allow_flower_win: bool,
    pub base_points: i128,
    pub patterns: Vec<PatternAwardSpec>,
    pub kong_rules: Vec<KongPaymentRule>,
    pub reference_native_gain: NativeAmount,
    pub target_beans: ExactRatio,
    pub clauses: Vec<Clause>,
}

fn normalize_set<T: Ord>(values: &mut Vec<T>) {
    values.sort_unstable();
    values.dedup();
}

fn normalize_wildcards(configs: &mut Vec<WildcardConfig>) {
    // The solver takes the first matching base face. Indicator rules can
    // match the entire active wildcard pool, including fixed faces.
    fn overlaps(a: &WildcardConfig, b: &WildcardConfig) -> bool {
        a.dynamic_indicator.is_some()
            || b.dynamic_indicator.is_some()
            || a.wildcards
                .iter()
                .any(|x| b.wildcards.iter().any(|y| x.base_kind() == y.base_kind()))
    }

    // Each rule follows every earlier overlap. Independent rules at the
    // same depth can be sorted without changing first-match precedence.
    let mut ranked: Vec<(usize, WildcardConfig)> = Vec::with_capacity(configs.len());
    for mut config in configs.drain(..) {
        normalize_set(&mut config.wildcards);
        let depth = ranked
            .iter()
            .filter(|(_, prior)| overlaps(prior, &config))
            .map(|(depth, _)| depth + 1)
            .max()
            .unwrap_or(0);
        ranked.push((depth, config));
    }
    ranked.sort_by_cached_key(|(depth, config)| (*depth, canonical_bytes(config)));
    configs.extend(ranked.into_iter().map(|(_, config)| config));
}

fn normalize_shape(shape: &mut HandPattern) {
    match shape {
        HandPattern::SetsAndPair {
            pair_ranks: Some(ranks),
            ..
        } => normalize_set(ranks),
        HandPattern::AllOf(items) | HandPattern::AnyOf(items) => {
            items.iter_mut().for_each(normalize_shape);
            normalize_set(items);
        }
        HandPattern::Not(inner) => normalize_shape(inner),
        HandPattern::SetsAndPair {
            pair_ranks: None, ..
        }
        | HandPattern::SevenPairs { .. }
        | HandPattern::ThirteenOrphans
        | HandPattern::AllHonors
        | HandPattern::FlowerHand { .. }
        | HandPattern::Custom(_) => {}
    }
}

fn normalize_guard(predicate: &mut Predicate) {
    match predicate {
        Predicate::Matches(shape) => normalize_shape(shape),
        Predicate::All(items) | Predicate::Any(items) => {
            items.iter_mut().for_each(normalize_guard);
            normalize_set(items);
        }
        Predicate::Not(inner) => normalize_guard(inner),
        Predicate::Always | Predicate::Otherwise | Predicate::Fact(_) => {}
    }
}

#[expect(
    clippy::expect_used,
    reason = "Canonical rule values use JSON-compatible fields and serialization must succeed for a deterministic digest."
)]
fn canonical_bytes(value: &impl Serialize) -> Vec<u8> {
    serde_json::to_vec(value).expect("public rule data must serialize to JSON")
}

pub(crate) fn canonical_digest(value: &impl Serialize) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for b in canonical_bytes(value) {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

impl RuleFeatures {
    pub const CURRENT_SCHEMA_VERSION: u32 = 2;

    fn canonicalize(&mut self) {
        if let TileInventorySpec::Custom(entries) = &mut self.tile_inventory {
            entries.sort_unstable();
        }
        self.accepted_shapes.iter_mut().for_each(normalize_shape);
        normalize_set(&mut self.accepted_shapes);
        // Includes the complete KongTariffs tuple. Different supplier rates
        // must survive canonicalization even when the kong timing is identical.
        normalize_set(&mut self.settlement_rules);
        let Some(data) = self.gameplay.as_mut() else {
            return;
        };
        for flip in &mut data.wall_procedure.post_win_flips {
            // The label identifies the display event, the rule controls play.
            flip.label.clear();
        }
        normalize_set(&mut data.supported_actions);
        normalize_set(&mut data.kong_rules);
        for config in &mut data.bonuses {
            normalize_set(&mut config.bonus_tiles);
        }
        data.bonuses.sort_unstable();
        normalize_wildcards(&mut data.wildcards);
        data.declarations.sort_by_cached_key(canonical_bytes);
        for pattern in &mut data.patterns {
            normalize_set(&mut pattern.excludes);
        }
        data.patterns.sort_by_cached_key(canonical_bytes);
        for clause in &mut data.clauses {
            normalize_guard(&mut clause.when);
            match &mut clause.effect {
                Effect::Punish(plan) => plan.rule = RuleId::default(),
                Effect::Impossible(BlockReason::RestrictedBy(rule)) => *rule = RuleId::default(),
                Effect::Award(pattern) => normalize_set(&mut pattern.excludes),
                Effect::AcceptShape(shape) => normalize_shape(shape),
                Effect::Legal
                | Effect::Impossible(BlockReason::UnsupportedAction | BlockReason::WrongPhase)
                | Effect::AdjustKong(_)
                | Effect::SetSeatCount(_)
                | Effect::SetStartingHandSize(_)
                | Effect::SetTileInventory(_)
                | Effect::SetWallProcedure(_)
                | Effect::RequireExchange { .. }
                | Effect::RequireMissingSuit
                | Effect::DenyWin(_)
                | Effect::RetireWinners
                | Effect::KeepWinnersActive
                | Effect::EndHand
                | Effect::SetMinScore { .. }
                | Effect::SetCap { .. }
                | Effect::ConfigureBonus(_)
                | Effect::ConfigureWildcard(_)
                | Effect::ConfigureDeclaration(_)
                | Effect::ConfigureSettlement(_)
                | Effect::ConfigureClaimTiming(_)
                | Effect::ConfigurePriority(_)
                | Effect::ConfigureSelfDrawPayment(_)
                | Effect::ConfigureReferenceWin(_)
                | Effect::ConfigureContinuation(_) => {}
            }
        }
        data.clauses.sort_by_cached_key(canonical_bytes);
    }

    /// Compute the schema digest after normalizing order-independent feature lists.
    pub fn compute_canonical_hash(&self) -> String {
        let mut copy = self.clone();
        copy.canonical_hash.clear();
        copy.canonicalize();
        canonical_digest(&copy)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Dragon, IndicatorSpec, Suit, TileKind, WildcardConstraint};

    #[test]
    fn stored_wall_effects_migrate_only_omitted_orders_by_id() {
        let wall = WallProcedure::standard_136();
        let mut legacy = serde_json::to_value(&wall).unwrap();
        legacy.as_object_mut().unwrap().remove("deal_order");
        let clause = |wall| {
            serde_json::json!({
                "hook": "Setup", "when": "Always", "effect": {"SetWallProcedure": wall}
            })
        };
        let mut private = wall.clone();
        private.deal_order = DealOrder::PrivateReverseSegments;
        let mut saved = serde_json::json!({
            "version": "1", "name": "custom", "allowed_changes": "Locked",
            "rules": [{"id": "table", "clauses": [
                clause(legacy), clause(serde_json::to_value(&wall).unwrap()),
                clause(serde_json::to_value(&private).unwrap())
            ]}]
        });
        for (id, expected) in [("mcr-botzone-136", &private), ("other", &wall)] {
            saved["id"] = id.into();
            let rules: Ruleset = serde_json::from_value(saved.clone()).unwrap();
            let clauses = &rules.rules[0].clauses;
            assert_eq!(
                clauses[0].effect,
                Effect::SetWallProcedure(expected.clone())
            );
            assert_eq!(clauses[1].effect, Effect::SetWallProcedure(wall.clone()));
            assert_eq!(clauses[2].effect, Effect::SetWallProcedure(private.clone()));
        }
        saved["rules"][0]["clauses"][0]["effect"]["SetWallProcedure"]["deal_order"] =
            serde_json::Value::Null;
        assert!(serde_json::from_value::<Ruleset>(saved).is_err());
    }

    #[test]
    fn saved_effects_preserve_full_width_scores() {
        let effect = Effect::SetMinScore {
            points: i128::MAX,
            excludes_bonus: true,
        };
        let json = serde_json::to_string(&effect).unwrap();
        let SavedEffect::Other(restored) = serde_json::from_str(&json).unwrap() else {
            panic!("score decoded as a wall")
        };
        assert_eq!(restored, effect);
    }

    #[test]
    fn independent_wildcards_can_move_across_overlapping_rules() {
        let fixed = |face| WildcardConfig {
            wildcards: vec![face],
            constraint: WildcardConstraint::AnyPlayable,
            dynamic_indicator: None,
            max_per_hand: None,
            no_wildcard_bonus_fan: None,
        };
        let five = fixed(TileKind::suited(Suit::Wan, 5));
        let red = WildcardConfig {
            constraint: WildcardConstraint::SuitedOnly,
            ..fixed(TileKind::red_five(Suit::Wan))
        };
        let dragon = fixed(TileKind::Dragon(Dragon::White));
        let canonical = |mut configs: Vec<WildcardConfig>| {
            normalize_wildcards(&mut configs);
            configs
        };
        let expected = canonical(vec![five.clone(), red.clone(), dragon.clone()]);
        assert_eq!(
            expected,
            canonical(vec![dragon.clone(), five.clone(), red.clone()])
        );
        assert_eq!(
            expected,
            canonical(vec![five.clone(), dragon.clone(), red.clone()])
        );
        assert_ne!(expected, canonical(vec![red, dragon.clone(), five]));
        assert_eq!(expected, canonical(expected.clone()));

        let indicator = WildcardConfig {
            wildcards: vec![],
            dynamic_indicator: Some(IndicatorSpec::WildcardNextRank {
                flower_fallback: None,
            }),
            constraint: WildcardConstraint::HonorOnly,
            ..dragon
        };
        assert_ne!(
            canonical(vec![indicator.clone(), dragon.clone()]),
            canonical(vec![dragon, indicator])
        );
    }
}
