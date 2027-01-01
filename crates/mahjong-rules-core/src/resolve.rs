//! Ruleset resolution, `ChangePolicy` enforcement, and attempt classification helpers.

use std::collections::BTreeSet;

use mahjong_types::{
    ActionKind, ActionRules, BlockReason, BonusConfig, ChangePolicy, ClaimPriorityConfig,
    ClaimTimingConfig, Clause, ContinuationMode, DeclarationConfig, DeclarationKind, DiceSpec,
    DrawWalkDirection, Effect, EndRules, ExchangeSpec, Fact, HandPattern, Hook, KongPaymentRule,
    LastTileFlowerPolicy, NativeAmount, OpeningFlowerPolicy, PaymentRules, Predicate,
    ReferenceWinSpec, ReplacementOrigin, ResolvedRuleset, Rule, RuleChange, RuleError, Ruleset,
    Ruling, ScoringRules, SelfDrawPaymentRule, SettlementRule, SetupRules, StackReadOrder,
    TileInventorySpec, WallBreakPolicy, WallProcedure, WildcardConfig, WinRules,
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

// An editable rule cannot take ownership of another rule's tariff.
fn preserves_payment_ownership(rules: &[Rule], change: &RuleChange) -> bool {
    let RuleChange::Set(new) = change else {
        return true;
    };
    let original = rules.iter().find(|rule| rule.id == new.id);
    new.clauses.iter().all(|clause| match clause.effect {
        Effect::ConfigureReferenceWin(_) | Effect::ConfigureSelfDrawPayment(_) => original
            .is_some_and(|rule| {
                rule.clauses.iter().any(|base| {
                    std::mem::discriminant(&base.effect) == std::mem::discriminant(&clause.effect)
                })
            }),
        Effect::Legal
        | Effect::Impossible(_)
        | Effect::Punish(_)
        | Effect::Award(_)
        | Effect::AdjustKong(_)
        | Effect::SetSeatCount(_)
        | Effect::SetStartingHandSize(_)
        | Effect::SetTileInventory(_)
        | Effect::SetWallProcedure(_)
        | Effect::RequireExchange { .. }
        | Effect::RequireMissingSuit
        | Effect::AcceptShape(_)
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
        | Effect::ConfigureContinuation(_) => true,
    })
}

fn apply_changes(ruleset: &Ruleset, changes: &[RuleChange]) -> Result<Vec<Rule>, RuleError> {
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
            ChangePolicy::AllowRules(ids) => {
                ids.contains(target_id) && preserves_payment_ownership(&ruleset.rules, change)
            }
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
    Ok(rules)
}

struct CompiledRules {
    starting_hand_size: u8,
    tile_inventory: TileInventorySpec,
    explicit_wall_procedure: Option<WallProcedure>,
    exchange: Option<ExchangeSpec>,
    require_missing_suit: bool,
    bonuses: Vec<BonusConfig>,
    wildcards: Vec<WildcardConfig>,
    supported_actions: BTreeSet<ActionKind>,
    declarations: Vec<DeclarationConfig>,
    priority: ClaimPriorityConfig,
    timing: ClaimTimingConfig,
    winning: WinRules,
    scoring: ScoringRules,
    self_draw: Option<SelfDrawPaymentRule>,
    kong_rules: Vec<KongPaymentRule>,
    settlement_rules: Vec<SettlementRule>,
    reference_win: Option<ReferenceWinSpec>,
    continuation: Option<ContinuationMode>,
    saw_retire: bool,
    saw_keep_active: bool,
}

impl CompiledRules {
    fn new() -> Self {
        Self {
            starting_hand_size: 13,
            tile_inventory: TileInventorySpec::Standard136,
            explicit_wall_procedure: None,
            exchange: None,
            require_missing_suit: false,
            bonuses: Vec::new(),
            wildcards: Vec::new(),
            supported_actions: BTreeSet::new(),
            declarations: Vec::new(),
            priority: ClaimPriorityConfig::default(),
            timing: ClaimTimingConfig::default(),
            winning: WinRules {
                accepted_shapes: Vec::new(),
                min_score_points: 0,
                min_score_excludes_bonus: false,
                require_qualifying_pattern: false,
                allow_opening_win: false,
                allow_flower_win: false,
            },
            scoring: ScoringRules {
                patterns: Vec::new(),
                max_fan: None,
                max_native: None,
                base_points: 1,
            },
            self_draw: None,
            kong_rules: Vec::new(),
            settlement_rules: Vec::new(),
            reference_win: None,
            continuation: None,
            saw_retire: false,
            saw_keep_active: false,
        }
    }

    fn apply(&mut self, clause: &Clause) -> Result<(), RuleError> {
        if let Hook::Attempt(action_kind) = clause.hook {
            if matches!(clause.effect, Effect::Legal | Effect::Punish(_)) {
                self.supported_actions.insert(action_kind);
            }
            if action_kind == ActionKind::OpeningWin && matches!(clause.effect, Effect::Legal) {
                self.winning.allow_opening_win = true;
            }
            if action_kind == ActionKind::FlowerWin && matches!(clause.effect, Effect::Legal) {
                self.winning.allow_flower_win = true;
            }
        }
        if clause.hook == Hook::OpeningWin {
            self.winning.allow_opening_win = true;
        }

        match &clause.effect {
            Effect::SetStartingHandSize(sz) => {
                if *sz == 0 {
                    return Err(RuleError::InvalidParameter(
                        "starting_hand_size must be positive".into(),
                    ));
                }
                self.starting_hand_size = *sz;
            }
            Effect::SetTileInventory(inv) => {
                self.tile_inventory = inv.clone();
            }
            Effect::SetWallProcedure(wp) => {
                self.explicit_wall_procedure = Some(wp.clone());
            }
            Effect::RequireExchange {
                count,
                same_suit,
                direction_rule,
            } => {
                self.exchange = Some(ExchangeSpec {
                    count: *count,
                    same_suit: *same_suit,
                    direction_rule: *direction_rule,
                });
                self.supported_actions.insert(ActionKind::Exchange);
            }
            Effect::RequireMissingSuit => {
                self.require_missing_suit = true;
                self.supported_actions.insert(ActionKind::ChooseMissingSuit);
            }
            Effect::AcceptShape(pat) => {
                if matches!(pat, mahjong_types::HandPattern::FlowerHand { .. }) {
                    self.winning.allow_flower_win = true;
                }
                self.winning.accepted_shapes.push(pat.clone());
            }
            Effect::Award(spec) => {
                self.scoring.patterns.push(spec.clone());
            }
            Effect::AdjustKong(kr) => {
                self.kong_rules.push(*kr);
            }
            Effect::RetireWinners => {
                self.saw_retire = true;
            }
            Effect::KeepWinnersActive => {
                self.saw_keep_active = true;
            }
            Effect::SetMinScore {
                points,
                excludes_bonus,
            } => {
                self.winning.min_score_points = *points;
                self.winning.require_qualifying_pattern = *points > 0;
                self.winning.min_score_excludes_bonus = *excludes_bonus;
            }
            Effect::SetCap {
                max_fan: mf,
                max_native: mn,
            } => {
                self.scoring.max_fan = *mf;
                self.scoring.max_native = *mn;
            }
            Effect::ConfigureBonus(bc) => {
                if bc.flower_win_min.is_some() {
                    self.winning.allow_flower_win = true;
                }
                if bc.auto_replace {
                    self.supported_actions.insert(ActionKind::ExposeFlower);
                } else {
                    self.supported_actions.insert(ActionKind::ExtractBonus);
                }
                self.bonuses.push(bc.clone());
            }
            Effect::ConfigureWildcard(wc) => {
                self.wildcards.push(wc.clone());
            }
            Effect::ConfigureDeclaration(dc) => {
                if matches!(
                    dc.kind,
                    DeclarationKind::Riichi | DeclarationKind::DoubleRiichi
                ) {
                    self.supported_actions.insert(ActionKind::Riichi);
                }
                self.supported_actions.insert(ActionKind::Declare);
                self.declarations.push(dc.clone());
            }
            Effect::ConfigureSettlement(sr) => {
                self.settlement_rules.push(sr.clone());
            }
            Effect::ConfigureClaimTiming(ct) => {
                self.timing = ct.clone();
            }
            Effect::ConfigurePriority(cp) => {
                self.priority = cp.clone();
            }
            Effect::ConfigureSelfDrawPayment(sdp) => {
                if self.self_draw.replace(*sdp).is_some() {
                    return Err(RuleError::ConflictingEffect(
                        "multiple self-draw payments".into(),
                    ));
                }
            }
            Effect::ConfigureReferenceWin(rw) => {
                if self.reference_win.replace(rw.clone()).is_some() {
                    return Err(RuleError::ConflictingEffect(
                        "multiple reference wins".into(),
                    ));
                }
            }
            Effect::ConfigureContinuation(mode) => {
                self.continuation = Some(*mode);
            }
            Effect::Legal
            | Effect::Impossible(_)
            | Effect::Punish(_)
            | Effect::SetSeatCount(_)
            | Effect::DenyWin(_)
            | Effect::EndHand => {}
        }
        Ok(())
    }
}

/// Resolve a [`Ruleset`] with bounded [`RuleChange`] overrides into a validated [`ResolvedRuleset`].
pub fn resolve_ruleset(
    ruleset: &Ruleset,
    changes: &[RuleChange],
) -> Result<ResolvedRuleset, RuleError> {
    let rules = apply_changes(ruleset, changes)?;
    let seat_count = validate_rules(&rules)?;
    let mut compiled = CompiledRules::new();
    for clause in rules.iter().flat_map(|rule| &rule.clauses) {
        compiled.apply(clause)?;
    }
    let CompiledRules {
        starting_hand_size,
        tile_inventory,
        explicit_wall_procedure,
        exchange,
        require_missing_suit,
        bonuses,
        wildcards,
        supported_actions,
        declarations,
        priority,
        timing,
        mut winning,
        scoring,
        self_draw,
        mut kong_rules,
        mut settlement_rules,
        reference_win,
        continuation,
        saw_retire,
        saw_keep_active,
    } = compiled;
    let wall_procedure = match explicit_wall_procedure {
        Some(wall) => wall,
        None => default_wall_procedure(seat_count, &tile_inventory)?,
    };
    validate_wall_geometry(seat_count, &tile_inventory, &wall_procedure)?;

    let live =
        crate::inventory_len(&tile_inventory) - wall_procedure.dead_wall.reserved_tiles as usize;
    if live <= seat_count.as_usize() * starting_hand_size as usize {
        return Err(RuleError::InvalidParameter(
            "insufficient live tiles for the opening deal".into(),
        ));
    }

    let reference_win = reference_win
        .unwrap_or_else(|| ReferenceWinSpec::standard("default baseline win", NativeAmount(1)));
    let reference_rate = validate_reference_win(&reference_win)?;

    if continuation.is_none()
        && ruleset.rules.iter().flat_map(|r| &r.clauses).any(|c| {
            matches!(
                c.effect,
                Effect::ConfigureContinuation(
                    ContinuationMode::XueLiuChengHe { .. } | ContinuationMode::XueZhanDaoDi { .. }
                )
            )
        })
    {
        return Err(RuleError::InvalidParameter(
            "missing replacement continuation".into(),
        ));
    }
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
    winning.accepted_shapes.sort();
    winning.accepted_shapes.dedup();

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
        winning,
        scoring,
        payments: PaymentRules {
            self_draw: self_draw.unwrap_or(SelfDrawPaymentRule::AllActiveEqual),
            kong_rules,
            settlement_rules,
            reference_win,
        },
        continuation: EndRules {
            continuation: resolved_continuation,
        },
        reference_rate,
        provisional: ruleset.edition_status == mahjong_types::EditionStatus::Provisional,
        edition_note: String::new(),
    })
}

/// Evaluate a fact-only query. Without a hand no pattern is matched.
pub fn eval_predicate(predicate: &Predicate, eval_fact: &impl Fn(&Fact) -> bool) -> bool {
    eval_predicate_with_patterns(predicate, eval_fact, &|_| false)
}

/// Evaluate compound predicates with a matcher for the current hand.
pub fn eval_predicate_with_patterns(
    predicate: &Predicate,
    eval_fact: &impl Fn(&Fact) -> bool,
    matches: &impl Fn(&HandPattern) -> bool,
) -> bool {
    let eval = |p: &Predicate| eval_predicate_with_patterns(p, eval_fact, matches);
    match predicate {
        Predicate::Always => true,
        Predicate::Otherwise => false,
        Predicate::Fact(fact) => eval_fact(fact),
        Predicate::Matches(pattern) => matches(pattern),
        Predicate::Not(inner) => !eval(inner),
        Predicate::All(preds) => preds.iter().all(eval),
        Predicate::Any(preds) => preds.iter().any(eval),
    }
}

/// Classify an attempt with facts alone. Use [`classify_attempt_with_patterns`]
/// for decisions with a hand.
pub fn classify_attempt(
    ruleset: &ResolvedRuleset,
    action: ActionKind,
    eval_fact: impl Fn(&Fact) -> bool,
) -> Ruling {
    classify_attempt_with_patterns(ruleset, action, eval_fact, |_| false)
}

pub fn classify_attempt_with_patterns(
    ruleset: &ResolvedRuleset,
    action: ActionKind,
    eval_fact: impl Fn(&Fact) -> bool,
    matches: impl Fn(&HandPattern) -> bool,
) -> Ruling {
    let classify = |hook| {
        let mut fallback = None;
        let mut matched = None;
        for c in ruleset
            .rules
            .iter()
            .flat_map(|r| &r.clauses)
            .filter(|c| c.hook == hook)
        {
            let Some(ruling) = effect_to_ruling(&c.effect) else {
                continue;
            };
            if c.when == Predicate::Otherwise {
                fallback = Some(ruling);
            } else if eval_predicate_with_patterns(&c.when, &eval_fact, &matches) {
                // A Legal restriction is neutral, but counts as a match for Otherwise.
                match (&matched, &ruling) {
                    (Some(_), Ruling::Legal) => (),
                    (
                        Some(Ruling::Impossible(BlockReason::RestrictedBy(a))),
                        Ruling::Impossible(BlockReason::RestrictedBy(b)),
                    ) if a <= b => (),
                    _ => matched = Some(ruling),
                }
            }
        }
        matched.or(fallback)
    };
    match classify(Hook::Attempt(action)) {
        Some(Ruling::Legal) => classify(Hook::Restrict(action)).unwrap_or(Ruling::Legal),
        other => other.unwrap_or(Ruling::Impossible(BlockReason::UnsupportedAction)),
    }
}

fn effect_to_ruling(effect: &Effect) -> Option<Ruling> {
    match effect {
        Effect::Legal => Some(Ruling::Legal),
        Effect::Impossible(reason) => Some(Ruling::Impossible(reason.clone())),
        Effect::Punish(plan) => Some(Ruling::Punishable(plan.clone())),
        Effect::Award(_)
        | Effect::AdjustKong(_)
        | Effect::SetSeatCount(_)
        | Effect::SetStartingHandSize(_)
        | Effect::SetTileInventory(_)
        | Effect::SetWallProcedure(_)
        | Effect::RequireExchange { .. }
        | Effect::RequireMissingSuit
        | Effect::AcceptShape(_)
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
        | Effect::ConfigureContinuation(_) => None,
    }
}

fn default_wall_procedure(
    seat_count: mahjong_types::SeatCount,
    inventory: &TileInventorySpec,
) -> Result<WallProcedure, RuleError> {
    let seats = seat_count.as_usize();
    let stacks = crate::inventory_len(inventory) / 2;
    let side = |i| {
        u8::try_from(stacks / seats + usize::from(i < stacks % seats)).map_err(|_out_of_range| {
            RuleError::InvalidParameter("wall side exceeds stack capacity".into())
        })
    };
    Ok(match (seat_count, inventory) {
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
        (mahjong_types::SeatCount::Three, TileInventorySpec::Sanma108) => WallProcedure {
            seat_stacks: vec![18; 3],
            ..WallProcedure::riichi_wrc_136()
        },
        _ => WallProcedure {
            deal_order: Default::default(),
            seat_stacks: (0..seats).map(side).collect::<Result<_, _>>()?,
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
    })
}
