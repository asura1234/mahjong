//! Ruleset resolution, `ChangePolicy` enforcement, and attempt classification helpers.

use std::collections::BTreeSet;

use mahjong_types::{
    ActionKind, ActionRules, BlockReason, ChangePolicy, ClaimPriorityConfig, ClaimTimingConfig,
    ContinuationMode, DeclarationKind, DiceSpec, DrawWalkDirection, Effect, EndRules, ExchangeSpec,
    Fact, HandPattern, Hook, LastTileFlowerPolicy, NativeAmount, OpeningFlowerPolicy, PaymentRules,
    Predicate, ReferenceWinSpec, ReplacementOrigin, ResolvedRuleset, Rule, RuleChange, RuleError,
    Ruleset, Ruling, ScoringRules, SelfDrawPaymentRule, SetupRules, StackReadOrder,
    TileInventorySpec, WallBreakPolicy, WallProcedure, WinRules,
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
        _ => true,
    })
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
    let mut allow_opening_win = false;
    let mut allow_flower_win = false;

    let mut patterns = Vec::new();
    let mut max_fan: Option<u32> = None;
    let mut max_native: Option<i128> = None;
    let base_points: i128 = 1;

    let mut self_draw = None;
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
                    if self_draw.replace(*sdp).is_some() {
                        return Err(RuleError::ConflictingEffect(
                            "multiple self-draw payments".into(),
                        ));
                    }
                }
                Effect::ConfigureReferenceWin(rw) => {
                    if reference_win.replace(rw.clone()).is_some() {
                        return Err(RuleError::ConflictingEffect(
                            "multiple reference wins".into(),
                        ));
                    }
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
            require_qualifying_pattern: min_score_points > 0,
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
        _ => None,
    }
}

fn default_wall_procedure(
    seat_count: mahjong_types::SeatCount,
    inventory: &TileInventorySpec,
) -> Result<WallProcedure, RuleError> {
    let seats = seat_count.as_usize();
    let stacks = crate::inventory_len(inventory) / 2;
    let side = |i| {
        u8::try_from(stacks / seats + usize::from(i < stacks % seats))
            .map_err(|_| RuleError::InvalidParameter("wall side exceeds stack capacity".into()))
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
