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
    if expected_tiles > u16::MAX as usize
        || wall.seat_stacks.contains(&0)
        || !wall.dead_wall.has_valid_indicator_capacity(expected_tiles)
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
    use Predicate::{All, Always, Any, Fact, Matches, Not, Otherwise};
    let incompatible = |left: &Predicate, right: &Predicate| match left {
        Not(inner) => inner.as_ref() == right,
        All(parts) => parts.iter().any(|p| disjoint(p, right)),
        Any(parts) => parts.iter().all(|p| disjoint(p, right)),
        Fact(f) => {
            use mahjong_types::Fact::{
                ClosedHand, Declared, DiscardResponse, NotDeclared, OpenHand, OpeningPhase,
                OwnDiscardTurn, OwnDrawTurn, RobKongResponse, WildcardCountEq,
            };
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
        Always | Otherwise | Matches(_) => false,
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
                | Effect::ConfigureReferenceWin(_) => {}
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
                Effect::Legal
                | Effect::Impossible(_)
                | Effect::Punish(_)
                | Effect::Award(_)
                | Effect::AdjustKong(
                    KongPaymentRule::PayImmediate | KongPaymentRule::RefundIfUnready,
                )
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
                | Effect::ConfigureContinuation(_) => {}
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

// An explicit ruling displaces Otherwise only if its guard is guaranteed
// to match the phase, independently of the player's tiles and other facts.
fn covers_phase(guard: &Predicate, phase: &Predicate) -> bool {
    match guard {
        Predicate::Always => true,
        Predicate::Any(parts) => parts.iter().any(|p| covers_phase(p, phase)),
        Predicate::All(parts) => parts.iter().all(|p| covers_phase(p, phase)),
        Predicate::Not(inner) => disjoint(inner, phase),
        Predicate::Otherwise | Predicate::Fact(_) | Predicate::Matches(_) => guard == phase,
    }
}

fn confined_to_claims(clause: &Clause, rules: &[Rule]) -> bool {
    let (Hook::Attempt(action) | Hook::Restrict(action)) = clause.hook else {
        return false;
    };
    if !matches!(
        action,
        ActionKind::Chi
            | ActionKind::Pong
            | ActionKind::Kong
            | ActionKind::Win
            | ActionKind::Declare
            | ActionKind::Pass
    ) {
        return false;
    }
    let possible = |fact| {
        let phase = Predicate::Fact(fact);
        if clause.when != Predicate::Otherwise {
            return !disjoint(&clause.when, &phase);
        }
        !rules.iter().flat_map(|r| &r.clauses).any(|other| {
            other.hook == clause.hook
                && matches!(
                    other.effect,
                    Effect::Legal | Effect::Impossible(_) | Effect::Punish(_)
                )
                && covers_phase(&other.when, &phase)
        })
    };
    ![Fact::OpeningPhase, Fact::OwnDrawTurn, Fact::OwnDiscardTurn]
        .into_iter()
        .any(possible)
        && [Fact::DiscardResponse, Fact::RobKongResponse]
            .into_iter()
            .any(possible)
}

fn check_violation_plans(rules: &[Rule], seat_count: SeatCount) -> Result<(), RuleError> {
    for rule in rules {
        for clause in &rule.clauses {
            if let Effect::Punish(plan) = &clause.effect {
                if plan.penalty.recipients == Recipients::Winners
                    && !confined_to_claims(clause, rules)
                {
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

#[cfg(test)]
mod tests {
    use super::*;
    use mahjong_types::{NativeAmount, PaymentTiming, Penalty, Recovery};

    #[test]
    fn winner_fine_requires_all_individual_turns_to_be_excluded() {
        let hook = Hook::Attempt(ActionKind::Pong);
        let fine = Clause {
            hook,
            when: Predicate::Otherwise,
            effect: Effect::Punish(ViolationPlan {
                rule: "pong".into(),
                code: "wrong_pong".into(),
                penalty: Penalty {
                    payer: Payer::Actor,
                    recipients: Recipients::Winners,
                    amount: AmountFormula::TotalNative(NativeAmount(1)),
                    timing: PaymentTiming::AtResolution,
                },
                recovery: Recovery::ForfeitClaim,
            }),
        };
        let mut rule = Rule {
            id: "pong".into(),
            clauses: vec![
                fine,
                Clause {
                    hook,
                    when: Predicate::Any(vec![
                        Predicate::Fact(Fact::OwnDrawTurn),
                        Predicate::Fact(Fact::OwnDiscardTurn),
                        Predicate::Fact(Fact::OpeningPhase),
                    ]),
                    effect: Effect::Impossible(mahjong_types::BlockReason::WrongPhase),
                },
            ],
        };
        let check =
            |rule: &Rule| check_violation_plans(std::slice::from_ref(rule), SeatCount::Four);
        assert_eq!(check(&rule), Ok(()));
        rule.clauses[1].hook = Hook::Restrict(ActionKind::Pong);
        let invalid = Err(RuleError::IncompleteViolationPlan(rule.id.clone()));
        assert_eq!(check(&rule), invalid);
        rule.clauses[0].when = Predicate::Any(vec![
            Predicate::Fact(Fact::DiscardResponse),
            Predicate::Fact(Fact::OwnDiscardTurn),
        ]);
        assert_eq!(check(&rule), invalid);
        rule.clauses[0].when = Predicate::Fact(Fact::DiscardResponse);
        assert_eq!(check(&rule), Ok(()));
    }
}
