//! Ruleset resolution, `ChangePolicy` enforcement, and attempt classification helpers.

use std::collections::BTreeSet;

use mahjong_types::{
    ActionKind, ActionRules, BlockReason, ChangePolicy, ClaimPriorityConfig, ClaimTimingConfig,
    ContinuationMode, DeclarationKind, DiceSpec, DrawWalkDirection, Effect, EndRules, ExchangeSpec,
    Fact, Hook, LastTileFlowerPolicy, NativeAmount, OpeningFlowerPolicy, PaymentRules, Predicate,
    ReferenceWinSpec, ReplacementOrigin, ResolvedRuleset, Rule, RuleChange, RuleError, Ruleset,
    Ruling, ScoringRules, SelfDrawPaymentRule, SetupRules, StackReadOrder, TileInventorySpec,
    WallBreakPolicy, WallProcedure, WinRules,
};

use crate::validate::{validate_reference_win, validate_rules, validate_wall_geometry};

/// Extension trait adding `.resolve(changes)` directly onto [`Ruleset`].
pub trait RulesetExt {
    /// Apply `changes` under `self.allowed_changes`, validate all invariants, and produce
    /// an immutable [`ResolvedRuleset`].
    fn resolve(&self, changes: &[RuleChange]) -> Result<ResolvedRuleset, RuleError>;
}

impl RulesetExt for Ruleset {
    fn resolve(&self, changes: &[RuleChange]) -> Result<ResolvedRuleset, RuleError> {
        resolve_ruleset(self, changes)
    }
}

/// Resolve a [`Ruleset`] with bounded [`RuleChange`] overrides into a validated [`ResolvedRuleset`].
pub fn resolve_ruleset(
    ruleset: &Ruleset,
    changes: &[RuleChange],
) -> Result<ResolvedRuleset, RuleError> {
    // Reject duplicates in the base ruleset before applying changes.
    let mut base_ids = BTreeSet::new();
    for rule in &ruleset.rules {
        if !base_ids.insert(&rule.id) {
            return Err(RuleError::DuplicateRuleId(rule.id.clone()));
        }
    }

    let mut rules: Vec<Rule> = ruleset.rules.clone();

    // Enforce ChangePolicy and apply overrides.
    for change in changes {
        let target_id = match change {
            RuleChange::Set(rule) => &rule.id,
            RuleChange::Remove(id) => id,
        };

        let allowed = match &ruleset.allowed_changes {
            ChangePolicy::Locked => false,
            ChangePolicy::AllowRules(ids) => ids.contains(target_id),
            ChangePolicy::AllowAny => true,
        };
        if !allowed {
            return Err(RuleError::ForbiddenChange(target_id.clone()));
        }

        match change {
            RuleChange::Set(new_rule) => {
                if let Some(slot) = rules.iter_mut().find(|r| r.id == new_rule.id) {
                    *slot = new_rule.clone();
                } else {
                    rules.push(new_rule.clone());
                }
            }
            RuleChange::Remove(id) => {
                rules.retain(|r| &r.id != id);
            }
        }
    }

    let seat_count = validate_rules(&rules)?;

    // Compile the six-part runtime representation from validated rules.
    let mut starting_hand_size: u8 = 13;
    let mut tile_inventory = TileInventorySpec::Standard136;
    let mut explicit_wall_procedure: Option<WallProcedure> = None;
    let mut exchange: Option<ExchangeSpec> = None;
    let mut require_missing_suit = false;
    let mut bonuses = Vec::new();
    let mut wildcards = Vec::new();

    let mut supported_actions: BTreeSet<ActionKind> = BTreeSet::new();
    let mut declarations = Vec::new();
    let mut priority = ClaimPriorityConfig::default();
    let mut timing = ClaimTimingConfig::default();

    let mut accepted_shapes = Vec::new();
    let mut min_score_points: i128 = 0;
    let mut min_score_excludes_bonus = false;
    let mut require_qualifying_pattern = false;
    let mut allow_opening_win = false;
    let mut allow_flower_win = false;

    let mut patterns = Vec::new();
    let mut max_fan: Option<u32> = None;
    let mut max_native: Option<i128> = None;
    let base_points: i128 = 1;

    let mut self_draw = SelfDrawPaymentRule::AllActiveEqual;
    let mut kong_rules = Vec::new();
    let mut settlement_rules = Vec::new();
    let mut reference_win: Option<ReferenceWinSpec> = None;

    let mut continuation: Option<ContinuationMode> = None;
    let mut saw_retire = false;
    let mut saw_keep_active = false;

    for rule in &rules {
        for clause in &rule.clauses {
            if let Hook::Attempt(action_kind) = clause.hook {
                if matches!(clause.effect, Effect::Legal | Effect::Punish(_)) {
                    supported_actions.insert(action_kind);
                }
                if action_kind == ActionKind::OpeningWin && matches!(clause.effect, Effect::Legal) {
                    allow_opening_win = true;
                }
                if action_kind == ActionKind::FlowerWin && matches!(clause.effect, Effect::Legal) {
                    allow_flower_win = true;
                }
            }
            if clause.hook == Hook::OpeningWin {
                allow_opening_win = true;
            }

            match &clause.effect {
                Effect::SetStartingHandSize(sz) => {
                    if *sz == 0 {
                        return Err(RuleError::InvalidParameter(
                            "starting_hand_size must be positive".into(),
                        ));
                    }
                    starting_hand_size = *sz;
                }
                Effect::SetTileInventory(inv) => {
                    tile_inventory = inv.clone();
                }
                Effect::SetWallProcedure(wp) => {
                    explicit_wall_procedure = Some(wp.clone());
                }
                Effect::RequireExchange {
                    count,
                    same_suit,
                    direction_rule,
                } => {
                    exchange = Some(ExchangeSpec {
                        count: *count,
                        same_suit: *same_suit,
                        direction_rule: *direction_rule,
                    });
                    supported_actions.insert(ActionKind::Exchange);
                }
                Effect::RequireMissingSuit => {
                    require_missing_suit = true;
                    supported_actions.insert(ActionKind::ChooseMissingSuit);
                }
                Effect::AcceptShape(pat) => {
                    if matches!(pat, mahjong_types::HandPattern::FlowerHand { .. }) {
                        allow_flower_win = true;
                    }
                    accepted_shapes.push(pat.clone());
                }
                Effect::Award(spec) => {
                    patterns.push(spec.clone());
                }
                Effect::AdjustKong(kr) => {
                    kong_rules.push(*kr);
                }
                Effect::RetireWinners => {
                    saw_retire = true;
                }
                Effect::KeepWinnersActive => {
                    saw_keep_active = true;
                }
                Effect::SetMinScore {
                    points,
                    excludes_bonus,
                } => {
                    min_score_points = *points;
                    min_score_excludes_bonus = *excludes_bonus;
                    if *points > 0 {
                        require_qualifying_pattern = true;
                    }
                }
                Effect::SetCap {
                    max_fan: mf,
                    max_native: mn,
                } => {
                    max_fan = *mf;
                    max_native = *mn;
                }
                Effect::ConfigureBonus(bc) => {
                    if bc.flower_win_min.is_some() {
                        allow_flower_win = true;
                    }
                    if bc.auto_replace {
                        supported_actions.insert(ActionKind::ExposeFlower);
                    } else {
                        supported_actions.insert(ActionKind::ExtractBonus);
                    }
                    bonuses.push(bc.clone());
                }
                Effect::ConfigureWildcard(wc) => {
                    wildcards.push(wc.clone());
                }
                Effect::ConfigureDeclaration(dc) => {
                    if matches!(
                        dc.kind,
                        DeclarationKind::Riichi | DeclarationKind::DoubleRiichi
                    ) {
                        supported_actions.insert(ActionKind::Riichi);
                    }
                    supported_actions.insert(ActionKind::Declare);
                    declarations.push(dc.clone());
                }
                Effect::ConfigureSettlement(sr) => {
                    settlement_rules.push(sr.clone());
                }
                Effect::ConfigureClaimTiming(ct) => {
                    timing = ct.clone();
                }
                Effect::ConfigurePriority(cp) => {
                    priority = cp.clone();
                }
                Effect::ConfigureSelfDrawPayment(sdp) => {
                    self_draw = *sdp;
                }
                Effect::ConfigureReferenceWin(rw) => {
                    reference_win = Some(rw.clone());
                }
                Effect::ConfigureContinuation(mode) => {
                    continuation = Some(*mode);
                }
                Effect::Legal
                | Effect::Impossible(_)
                | Effect::Punish(_)
                | Effect::SetSeatCount(_)
                | Effect::DenyWin(_)
                | Effect::EndHand => {}
            }
        }
    }

    let wall_procedure = explicit_wall_procedure
        .unwrap_or_else(|| default_wall_procedure(seat_count, &tile_inventory));
    validate_wall_geometry(seat_count, &tile_inventory, &wall_procedure)?;

    let reference_win = reference_win
        .unwrap_or_else(|| ReferenceWinSpec::standard("default baseline win", NativeAmount(1)));
    let reference_rate = validate_reference_win(&reference_win)?;

    let resolved_continuation = match continuation {
        Some(mode) => mode,
        None if saw_retire => ContinuationMode::XueZhanDaoDi {
            stop_at_winners: seat_count.as_u8().saturating_sub(1),
        },
        None if saw_keep_active => ContinuationMode::XueLiuChengHe {
            keep_win_area: true,
        },
        None => ContinuationMode::EndOnFirstWin,
    };

    // Canonicalize order-independent lists so ResolvedRuleset::features() and resolved state
    // are deterministic regardless of rule/clause ordering.
    kong_rules.sort();
    kong_rules.dedup();
    settlement_rules.sort();
    settlement_rules.dedup();
    accepted_shapes.sort();
    accepted_shapes.dedup();

    Ok(ResolvedRuleset {
        id: ruleset.id.clone(),
        version: ruleset.version.clone(),
        rules,
        setup: SetupRules {
            seat_count,
            starting_hand_size,
            tile_inventory,
            wall_procedure,
            exchange,
            require_missing_suit,
            bonuses,
            wildcards,
        },
        actions: ActionRules {
            supported_actions: supported_actions.into_iter().collect(),
            declarations,
            priority,
            timing,
        },
        winning: WinRules {
            accepted_shapes,
            min_score_points,
            min_score_excludes_bonus,
            require_qualifying_pattern,
            allow_opening_win,
            allow_flower_win,
        },
        scoring: ScoringRules {
            patterns,
            max_fan,
            max_native,
            base_points,
        },
        payments: PaymentRules {
            self_draw,
            kong_rules,
            settlement_rules,
            reference_win,
        },
        continuation: EndRules {
            continuation: resolved_continuation,
        },
        reference_rate,
        provisional: false,
        edition_note: String::new(),
    })
}

/// Evaluate a [`Predicate`] against a caller-supplied fact evaluator.
pub fn eval_predicate(predicate: &Predicate, eval_fact: &impl Fn(&Fact) -> bool) -> bool {
    match predicate {
        Predicate::Always => true,
        Predicate::Otherwise => false,
        Predicate::Fact(fact) => eval_fact(fact),
        Predicate::Matches(_) => true,
        Predicate::Not(inner) => !eval_predicate(inner, eval_fact),
        Predicate::All(preds) => preds.iter().all(|p| eval_predicate(p, eval_fact)),
        Predicate::Any(preds) => preds.iter().any(|p| eval_predicate(p, eval_fact)),
    }
}

/// Classify an attempted [`ActionKind`] against the resolved ruleset's `Hook::Attempt` and
/// `Hook::Restrict` clauses without mutating any game state.
pub fn classify_attempt(
    ruleset: &ResolvedRuleset,
    action: ActionKind,
    eval_fact: impl Fn(&Fact) -> bool,
) -> Ruling {
    let mut attempt_ruling: Option<Ruling> = None;
    let mut fallback_ruling: Option<Ruling> = None;

    for rule in &ruleset.rules {
        for clause in &rule.clauses {
            if clause.hook == Hook::Attempt(action) {
                if clause.when == Predicate::Otherwise {
                    fallback_ruling = effect_to_ruling(&clause.effect);
                } else if eval_predicate(&clause.when, &eval_fact) {
                    attempt_ruling = effect_to_ruling(&clause.effect);
                }
            }
        }
    }

    let base_ruling = attempt_ruling
        .or(fallback_ruling)
        .unwrap_or(Ruling::Impossible(BlockReason::UnsupportedAction));

    // Only apply Restrict clauses if the base attempt would otherwise be Legal.
    if base_ruling != Ruling::Legal {
        return base_ruling;
    }

    let mut restrict_fallback: Option<Ruling> = None;
    for rule in &ruleset.rules {
        for clause in &rule.clauses {
            if clause.hook == Hook::Restrict(action) {
                if clause.when == Predicate::Otherwise {
                    restrict_fallback = effect_to_ruling(&clause.effect);
                } else if eval_predicate(&clause.when, &eval_fact) {
                    if let Some(ruling) = effect_to_ruling(&clause.effect) {
                        return ruling;
                    }
                }
            }
        }
    }

    restrict_fallback.unwrap_or(Ruling::Legal)
}

fn effect_to_ruling(effect: &Effect) -> Option<Ruling> {
    match effect {
        Effect::Legal => Some(Ruling::Legal),
        Effect::Impossible(reason) => Some(Ruling::Impossible(reason.clone())),
        Effect::Punish(plan) => Some(Ruling::Punishable(plan.clone())),
        _ => None,
    }
}

fn default_wall_procedure(
    seat_count: mahjong_types::SeatCount,
    inventory: &TileInventorySpec,
) -> WallProcedure {
    match (seat_count, inventory) {
        (mahjong_types::SeatCount::Four, TileInventorySpec::Standard108) => {
            WallProcedure::sichuan_practice()
        }
        (mahjong_types::SeatCount::Four, TileInventorySpec::Standard136) => {
            WallProcedure::standard_136()
        }
        (mahjong_types::SeatCount::Four, TileInventorySpec::RiichiRedFives136) => {
            WallProcedure::riichi_wrc_136()
        }
        (mahjong_types::SeatCount::Four, TileInventorySpec::Standard144) => {
            WallProcedure::standard_144()
        }
        _ => WallProcedure {
            seat_stacks: Vec::new(),
            dice: DiceSpec {
                num_dice: 2,
                sides: 6,
                rolls_per_hand: 1,
                break_policy: WallBreakPolicy::SequentialFromIndex,
            },
            draw_direction: DrawWalkDirection::Clockwise,
            stack_order: StackReadOrder::UpperThenLower,
            replacement_origin: ReplacementOrigin::WallTail,
            dead_wall: Default::default(),
            indicators: Vec::new(),
            post_win_flips: Vec::new(),
            opening_flower_policy: OpeningFlowerPolicy::None,
            allow_discard_unreplaced_flower: false,
            last_tile_flower_policy: LastTileFlowerPolicy::ExhaustImmediately,
            reveal_wall_break_seed_in_full_record: true,
        },
    }
}
