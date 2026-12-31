//! Static validation of declarative rules, fact visibility, action clause disjointness,
//! continuation exclusivity, kong adjustment compatibility, violation plans, and wall geometry.

use std::collections::{BTreeMap, BTreeSet};

use mahjong_types::{
    ActionKind, AmountFormula, ContinuationMode, Effect, Fact, FactVisibility, Hook,
    KongPaymentRule, Payer, Predicate, Recipients, ReferenceWinSpec, Rule, RuleError, RuleId,
    SeatCount, SettlementRule, TileInventorySpec, ViolationPlan, WallProcedure,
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
    if spec.reference_native_gain.0 <= 0 || !spec.target_beans.is_positive() {
        return Err(RuleError::InvalidReferenceWin);
    }
    spec.target_beans
        .checked_div(mahjong_types::ExactRatio::from_int(
            spec.reference_native_gain.0,
        ))
        .map_err(|_| RuleError::InvalidReferenceWin)
}

/// Validate that `wall_procedure.seat_stacks` (when non-empty) matches both `seat_count`
/// and the expanded tile inventory length.
pub fn validate_wall_geometry(
    seat_count: SeatCount,
    inventory: &TileInventorySpec,
    wall: &WallProcedure,
) -> Result<(), RuleError> {
    if wall.seat_stacks.is_empty() {
        return Ok(());
    }
    if wall.seat_stacks.len() != seat_count.as_usize() {
        return Err(RuleError::InvalidParameter(format!(
            "wall_procedure.seat_stacks length ({}) does not match seat_count ({})",
            wall.seat_stacks.len(),
            seat_count.as_usize()
        )));
    }
    let stack_tiles: usize = wall.seat_stacks.iter().map(|&s| (s as usize) * 2).sum();
    let expected_tiles = inventory_len(inventory);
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

fn is_action_or_shape_hook(hook: Hook) -> bool {
    matches!(
        hook,
        Hook::Attempt(_) | Hook::Restrict(_) | Hook::CheckShape | Hook::CheckWin
    )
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
    if is_action_or_shape_hook(hook)
        && matches!(
            vis,
            FactVisibility::SettlementOnly | FactVisibility::HiddenWall
        )
    {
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

fn check_action_clause_disjointness(rules: &[Rule]) -> Result<(), RuleError> {
    let mut guards_by_hook: BTreeMap<Hook, Vec<&Predicate>> = BTreeMap::new();
    for rule in rules {
        for clause in &rule.clauses {
            if matches!(clause.hook, Hook::Attempt(_) | Hook::Restrict(_)) {
                guards_by_hook
                    .entry(clause.hook)
                    .or_default()
                    .push(&clause.when);
            }
        }
    }

    for (hook, guards) in guards_by_hook {
        let mut otherwise_count = 0usize;
        let mut always_count = 0usize;
        let mut non_otherwise_count = 0usize;
        let mut seen_guards: BTreeSet<&Predicate> = BTreeSet::new();

        for guard in guards {
            match guard {
                Predicate::Otherwise => {
                    otherwise_count += 1;
                    if otherwise_count > 1 {
                        return Err(RuleError::ConflictingEffect(format!(
                            "multiple Otherwise fallback clauses on {hook:?}"
                        )));
                    }
                }
                Predicate::Always => {
                    always_count += 1;
                    non_otherwise_count += 1;
                    if always_count > 1 {
                        return Err(RuleError::ConflictingEffect(format!(
                            "multiple unconditional Always clauses on {hook:?}"
                        )));
                    }
                }
                other => {
                    non_otherwise_count += 1;
                    if !seen_guards.insert(other) {
                        return Err(RuleError::ConflictingEffect(format!(
                            "duplicate identical guard on {hook:?}: {other:?}"
                        )));
                    }
                }
            }
        }

        if always_count > 0 && non_otherwise_count > 1 {
            return Err(RuleError::ConflictingEffect(format!(
                "unconditional Always clause overlaps with guarded clause on {hook:?}"
            )));
        }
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
                Effect::AdjustKong(KongPaymentRule::TransferToWinners)
                | Effect::ConfigureSettlement(SettlementRule::HuJiaoZhuanYi) => {
                    has_transfer = true;
                }
                Effect::AdjustKong(KongPaymentRule::CancelOnGangShangPao)
                | Effect::ConfigureSettlement(SettlementRule::CancelGangOnGangShangPao) => {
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
