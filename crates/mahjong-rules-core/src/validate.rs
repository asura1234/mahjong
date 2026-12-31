//! Static validation of declarative rules, fact visibility, action clause disjointness,
//! continuation exclusivity, kong adjustment compatibility, violation plans, and wall geometry.

use std::collections::{BTreeMap, BTreeSet};

use mahjong_types::{
    ActionKind, AmountFormula, Clause, ContinuationMode, Effect, Fact, FactVisibility, Hook,
    KongPaymentRule, Payer, Predicate, Recipients, ReferenceWinSpec, Rule, RuleError, RuleId,
    SeatCount, TileInventorySpec, ViolationPlan, WallProcedure,
};

use crate::inventory::inventory_len;

/// Validate a complete slice of [`Rule`]s prior to constructing a `ResolvedRuleset`.
///
/// Returns the validated [`SeatCount`] on success.
pub fn validate_rules(rules: &[Rule]) -> Result<SeatCount, RuleError> {
    check_duplicate_rule_ids(rules)?;
    let seat_count = check_seat_count(rules)?;
    check_fact_visibility(rules)?;
    check_action_clause_disjointness(rules)?;
    check_continuation_exclusivity(rules)?;
    check_competing_kong_policies(rules)?;
    check_violation_plans(rules, seat_count)?;
    Ok(seat_count)
}

/// Validate `ReferenceWinSpec` and return the exact `reference_rate = target_beans / reference_native_gain`.
pub fn validate_reference_win(
    spec: &ReferenceWinSpec,
) -> Result<mahjong_types::ExactRatio, RuleError> {
    spec.bean_rate()
}

/// Validate that `wall_procedure.seat_stacks` matches both `seat_count`
/// and the expanded tile inventory length.
pub fn validate_wall_geometry(
    seat_count: SeatCount,
    inventory: &TileInventorySpec,
    wall: &WallProcedure,
) -> Result<(), RuleError> {
    let expected_tiles = inventory_len(inventory);
    // Match the wall layout in mahjong-core: four replacements, then
    // one stack per indicator with its ura partner underneath.
    let dead = &wall.dead_wall;
    let pairs = usize::from(dead.dora_indicators) + usize::from(dead.kan_dora_indicators);
    let reserve = usize::from(dead.reserved_tiles);
    if expected_tiles > u16::MAX as usize
        || wall.seat_stacks.contains(&0)
        || reserve > expected_tiles
        || pairs > u8::MAX as usize
        || (pairs > 0 && reserve < 4 + 2 * pairs)
        || dead.ura_dora_indicators > dead.dora_indicators
        || (wall.dice.rolls_per_hand > 0 && (wall.dice.sides == 0 || wall.dice.num_dice == 0))
    {
        return Err(RuleError::InvalidParameter(
            "invalid inventory, wall, reserve or dice".into(),
        ));
    }
    if wall.seat_stacks.len() != seat_count.as_usize() {
        return Err(RuleError::InvalidParameter(format!(
            "wall_procedure.seat_stacks length ({}) does not match seat_count ({})",
            wall.seat_stacks.len(),
            seat_count.as_usize()
        )));
    }
    let stack_tiles: usize = wall.seat_stacks.iter().map(|&s| (s as usize) * 2).sum();
    if stack_tiles != expected_tiles {
        return Err(RuleError::InvalidParameter(format!(
            "wall_procedure.seat_stacks total tiles ({stack_tiles}) does not match inventory length ({expected_tiles})"
        )));
    }
    Ok(())
}

fn check_duplicate_rule_ids(rules: &[Rule]) -> Result<(), RuleError> {
    let mut seen: BTreeSet<&RuleId> = BTreeSet::new();
    for rule in rules {
        if !seen.insert(&rule.id) {
            return Err(RuleError::DuplicateRuleId(rule.id.clone()));
        }
    }
    Ok(())
}

fn check_seat_count(rules: &[Rule]) -> Result<SeatCount, RuleError> {
    let mut found: Option<SeatCount> = None;
    for rule in rules {
        for clause in &rule.clauses {
            if let Effect::SetSeatCount(sc) = clause.effect {
                if found.is_some() {
                    return Err(RuleError::MultipleSeatCounts);
                }
                found = Some(sc);
            }
        }
    }
    found.ok_or(RuleError::MissingSeatCount)
}

fn check_fact_visibility(rules: &[Rule]) -> Result<(), RuleError> {
    for rule in rules {
        for clause in &rule.clauses {
            check_predicate_visibility(&rule.id, clause.hook, &clause.when)?;
            // Awards and win vetoes participate in eligibility even when attached
            // to a later hook. Validate that use as well as the declared hook.
            if matches!(
                clause.effect,
                Effect::Award(_) | Effect::DenyWin(_) | Effect::AcceptShape(_)
            ) {
                check_predicate_visibility(&rule.id, Hook::CheckWin, &clause.when)?;
            }
        }
    }
    Ok(())
}

fn check_predicate_visibility(
    rule_id: &RuleId,
    hook: Hook,
    predicate: &Predicate,
) -> Result<(), RuleError> {
    match predicate {
        Predicate::Always | Predicate::Otherwise | Predicate::Matches(_) => Ok(()),
        Predicate::Fact(fact) => validate_fact_in_hook(rule_id, hook, fact),
        Predicate::Not(inner) => check_predicate_visibility(rule_id, hook, inner),
        Predicate::All(preds) | Predicate::Any(preds) => {
            for pred in preds {
                check_predicate_visibility(rule_id, hook, pred)?;
            }
            Ok(())
        }
    }
}

fn is_offer_context_hook(hook: Hook) -> bool {
    matches!(
        hook,
        Hook::Attempt(
            ActionKind::Chi
                | ActionKind::Pong
                | ActionKind::Kong
                | ActionKind::SpecialKong
                | ActionKind::Win
                | ActionKind::Pass
        ) | Hook::Restrict(
            ActionKind::Chi
                | ActionKind::Pong
                | ActionKind::Kong
                | ActionKind::SpecialKong
                | ActionKind::Win
                | ActionKind::Pass
        ) | Hook::CheckWin
            | Hook::ScoreWin
            | Hook::WinsResolved
    )
}

fn validate_fact_in_hook(rule_id: &RuleId, hook: Hook, fact: &Fact) -> Result<(), RuleError> {
    let vis = fact.visibility();
    if !matches!(
        hook,
        Hook::Settlement | Hook::WinsResolved | Hook::AfterRetirement | Hook::PostWinFlip
    ) && matches!(
        vis,
        FactVisibility::SettlementOnly | FactVisibility::HiddenWall
    ) {
        return Err(RuleError::HiddenFactInActionHook {
            rule: rule_id.clone(),
            fact: format!("{fact:?}"),
        });
    }
    if vis == FactVisibility::OfferContext && !is_offer_context_hook(hook) {
        return Err(RuleError::HiddenFactInActionHook {
            rule: rule_id.clone(),
            fact: format!("{fact:?}"),
        });
    }
    Ok(())
}

// A conservative proof: alternatives must all be incompatible, whereas one
// incompatible conjunct suffices. Unknown relationships are not disjoint.
fn disjoint(a: &Predicate, b: &Predicate) -> bool {
    use Predicate::*;
    let incompatible = |left: &Predicate, right: &Predicate| match left {
        Not(inner) => inner.as_ref() == right,
        All(parts) => parts.iter().any(|p| disjoint(p, right)),
        Any(parts) => parts.iter().all(|p| disjoint(p, right)),
        Fact(f) => {
            use mahjong_types::Fact::*;
            let phase = |v: &mahjong_types::Fact| {
                matches!(
                    v,
                    OwnDrawTurn | OwnDiscardTurn | DiscardResponse | RobKongResponse | OpeningPhase
                )
            };
            matches!(right, Fact(g) if f != g && phase(f) && phase(g))
                || matches!((f, right), (ClosedHand, Fact(OpenHand)))
                || matches!((f, right), (Declared(x), Fact(NotDeclared(y))) if x == y)
                || matches!((f, right), (WildcardCountEq(x), Fact(WildcardCountEq(y))) if x != y)
        }
        _ => false,
    };
    incompatible(a, b) || incompatible(b, a)
}

fn check_action_clause_disjointness(rules: &[Rule]) -> Result<(), RuleError> {
    let mut prior: BTreeMap<Hook, Vec<&Clause>> = BTreeMap::new();
    for clause in rules.iter().flat_map(|rule| &rule.clauses) {
        let hook = clause.hook;
        if !matches!(hook, Hook::Attempt(_) | Hook::Restrict(_))
            || !matches!(
                clause.effect,
                Effect::Legal | Effect::Impossible(_) | Effect::Punish(_)
            )
        {
            continue;
        }
        let guards = prior.entry(hook).or_default();
        for other in guards.iter() {
            let conflict = match (&clause.when, &other.when) {
                (Predicate::Otherwise, Predicate::Otherwise) => true,
                (Predicate::Otherwise, _) | (_, Predicate::Otherwise) => false,
                _ if matches!(hook, Hook::Restrict(_))
                    && (clause.effect == Effect::Legal || other.effect == Effect::Legal) =>
                {
                    false
                }
                // Two independent prohibitions agree on the outcome. The
                // classifier reports their lowest rule ID in either file order.
                _ if matches!(hook, Hook::Restrict(_))
                    && matches!(
                        (&clause.effect, &other.effect),
                        (
                            Effect::Impossible(mahjong_types::BlockReason::RestrictedBy(_)),
                            Effect::Impossible(mahjong_types::BlockReason::RestrictedBy(_))
                        )
                    ) =>
                {
                    false
                }
                (a, b) => a == b || (clause.effect != other.effect && !disjoint(a, b)),
            };
            if conflict {
                return Err(RuleError::ConflictingEffect(format!(
                    "overlapping rulings on {hook:?}"
                )));
            }
        }
        guards.push(clause);
    }
    Ok(())
}

fn check_continuation_exclusivity(rules: &[Rule]) -> Result<(), RuleError> {
    let mut has_retire = false;
    let mut has_keep_active = false;
    let mut explicit_mode: Option<ContinuationMode> = None;

    for rule in rules {
        for clause in &rule.clauses {
            match clause.effect {
                Effect::RetireWinners => has_retire = true,
                Effect::KeepWinnersActive => has_keep_active = true,
                Effect::ConfigureContinuation(mode) => {
                    if let Some(prev) = explicit_mode {
                        if prev != mode {
                            return Err(RuleError::ConflictingContinuation);
                        }
                    } else {
                        explicit_mode = Some(mode);
                    }
                }
                _ => {}
            }
        }
    }

    if has_retire && has_keep_active {
        return Err(RuleError::ConflictingContinuation);
    }

    if let Some(mode) = explicit_mode {
        if has_retire && !matches!(mode, ContinuationMode::XueZhanDaoDi { .. }) {
            return Err(RuleError::ConflictingContinuation);
        }
        if has_keep_active && !matches!(mode, ContinuationMode::XueLiuChengHe { .. }) {
            return Err(RuleError::ConflictingContinuation);
        }
    }

    Ok(())
}

fn check_competing_kong_policies(rules: &[Rule]) -> Result<(), RuleError> {
    let mut has_transfer = false;
    let mut has_cancel = false;

    for rule in rules {
        for clause in &rule.clauses {
            match &clause.effect {
                Effect::AdjustKong(KongPaymentRule::TransferToWinners) => {
                    has_transfer = true;
                }
                Effect::AdjustKong(KongPaymentRule::CancelOnGangShangPao) => {
                    has_cancel = true;
                }
                _ => {}
            }
        }
    }

    if has_transfer && has_cancel {
        return Err(RuleError::ConflictingEffect(
            "competing kong payment adjustment policies: TransferToWinners and CancelOnGangShangPao cannot both be enabled".into(),
        ));
    }

    Ok(())
}

fn check_violation_plans(rules: &[Rule], seat_count: SeatCount) -> Result<(), RuleError> {
    for rule in rules {
        for clause in &rule.clauses {
            if let Effect::Punish(plan) = &clause.effect {
                // Only a simultaneous claim resolution supplies winners. Attempt and
                // restriction rulings on the same action use the same payment context.
                let can_pay_winners = match clause.hook {
                    Hook::ObligationExpired => false,
                    Hook::Attempt(action) | Hook::Restrict(action) => {
                        matches!(
                            action,
                            ActionKind::Chi
                                | ActionKind::Pong
                                | ActionKind::Kong
                                | ActionKind::Win
                                | ActionKind::Declare
                                | ActionKind::Pass
                        ) && [Fact::DiscardResponse, Fact::RobKongResponse]
                            .into_iter()
                            .any(|phase| !disjoint(&clause.when, &Predicate::Fact(phase)))
                    }
                    _ => true,
                };
                if plan.penalty.recipients == Recipients::Winners && !can_pay_winners {
                    return Err(RuleError::IncompleteViolationPlan(rule.id.clone()));
                }
                validate_violation_plan(&rule.id, plan, seat_count)?;
            }
        }
    }
    Ok(())
}

fn validate_violation_plan(
    rule_id: &RuleId,
    plan: &ViolationPlan,
    seat_count: SeatCount,
) -> Result<(), RuleError> {
    if plan.code.0.trim().is_empty() || plan.rule.0.trim().is_empty() {
        return Err(RuleError::IncompleteViolationPlan(rule_id.clone()));
    }

    let valid_amount = match plan.penalty.amount {
        AmountFormula::EachBeans(r) | AmountFormula::TotalBeans(r) => r.is_positive(),
        AmountFormula::EachNative(n) | AmountFormula::TotalNative(n) => n.0 > 0,
    };
    if !valid_amount {
        return Err(RuleError::IncompleteViolationPlan(rule_id.clone()));
    }

    if let Payer::Seat(s) = plan.penalty.payer {
        if !seat_count.contains(s) {
            return Err(RuleError::IncompleteViolationPlan(rule_id.clone()));
        }
    }
    if let Recipients::Seat(s) = plan.penalty.recipients {
        if !seat_count.contains(s) {
            return Err(RuleError::IncompleteViolationPlan(rule_id.clone()));
        }
    }
    if let (Payer::Seat(a), Recipients::Seat(b)) = (plan.penalty.payer, plan.penalty.recipients) {
        if a == b {
            return Err(RuleError::IncompleteViolationPlan(rule_id.clone()));
        }
    }

    Ok(())
}
