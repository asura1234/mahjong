//! Score each legal interpretation independently. A quote is built from its
//! actual payer amounts, so the ledger and displayed total use the same rounding.
use crate::solver::{
    count_roots, full, hand_has_missing_suit, has_yaojiu, is_closed_hand, is_flush_clean,
    is_flush_mixed, ordinary, roles, solve, treasure_draw, winning_tiles_with_wildcards,
    Decomposition, SetGroup, WaitRole,
};
use mahjong_types::{
    Account, ActionKind, AwardValue, BonusRole, Clause, DeclarationKind, DirectKongLiability,
    Dragon, DrawCause, Effect, ExactRatio, Fact, Flower, HandPattern, Hook, MeldKind, NativeAmount,
    PatternAward, PatternAwardSpec, PaymentReason, Predicate, ResolvedRuleset, RobbedKongPayment,
    ScoreError, ScoringContext, SeatId, SelfDrawPaymentRule, SettlementRule, Suit, TileCounts,
    TileInventorySpec, TileKind, Transfer, WinInput, WinOrigin, WinScore, WinSource, Wind,
};
use std::collections::{BTreeSet, HashSet};
mod patterns;
mod payments;
pub use payments::horse_hits;

pub trait ResolvedRulesetExt {
    fn score_win(&self, input: &WinInput) -> Result<WinScore, ScoreError>;
}
impl ResolvedRulesetExt for ResolvedRuleset {
    fn score_win(&self, input: &WinInput) -> Result<WinScore, ScoreError> {
        score_win(self, input)
    }
}
pub fn score_win(ruleset: &ResolvedRuleset, input: &WinInput) -> Result<WinScore, ScoreError> {
    quote_with_marker(ruleset, input, None).map(|(s, _)| s)
}
/// Reproduce the payer-specific amounts for a previously returned quote.
/// A mismatched or stale quote cannot be posted.
pub fn compute_win_transfers(
    ruleset: &ResolvedRuleset,
    input: &WinInput,
    score: &WinScore,
) -> Vec<Transfer> {
    match quote_with_marker(ruleset, input, None) {
        Ok((current, transfers)) if current == *score => transfers,
        _ => vec![],
    }
}
fn supplier(input: &WinInput) -> Option<SeatId> {
    match input.source {
        WinSource::Discard { from, .. } | WinSource::RobKong { from, .. } => Some(from),
        WinSource::SelfDraw { .. } | WinSource::Other(_) => None,
    }
}
struct Interpretation<'a> {
    r: &'a ResolvedRuleset,
    input: &'a WinInput,
    marker: Option<TileKind>,
    rob_added: bool,
    rob_concealed: bool,
    d: &'a Decomposition,
    wait: WaitRole,
    all: &'a [TileKind],
    physical: &'a [TileKind],
    runs: Vec<TileKind>,
    pungs: Vec<TileKind>,
    closed: bool,
    locked: usize,
}
impl Interpretation<'_> {
    fn mcr(&self) -> bool {
        matches!(
            self.r.payments.self_draw,
            SelfDrawPaymentRule::McrStandard { .. }
        )
    }
    fn has_pattern(&self, name: &str) -> bool {
        self.r
            .scoring
            .patterns
            .iter()
            .any(|a| a.pattern.as_str() == name)
    }
    fn sichuan(&self) -> bool {
        self.r.setup.require_missing_suit && self.has_pattern("gen")
    }
    fn riichi(&self) -> bool {
        self.r
            .actions
            .declarations
            .iter()
            .any(|d| d.kind == DeclarationKind::Riichi)
            || self.has_pattern("pinfu")
    }
    fn draw(&self) -> bool {
        matches!(self.input.source, WinSource::SelfDraw { .. })
    }
    fn seven(&self) -> bool {
        matches!(self.d.pattern, HandPattern::SevenPairs { .. })
    }
    fn all_runs(&self) -> bool {
        matches!(self.d.pattern, HandPattern::SetsAndPair { .. })
            && !self.runs.is_empty()
            && self.pungs.is_empty()
    }
    fn all_pungs(&self) -> bool {
        matches!(self.d.pattern, HandPattern::SetsAndPair { .. })
            && !self.pungs.is_empty()
            && self.runs.is_empty()
    }
    fn kong_draw(&self) -> bool {
        matches!(
            self.input.source,
            WinSource::SelfDraw {
                cause: DrawCause::KongReplacement(_),
                ..
            }
        )
    }
    fn declared(&self, k: DeclarationKind) -> bool {
        self.input.context.declared.contains(&k)
            || (k == DeclarationKind::Riichi
                && self
                    .input
                    .context
                    .declared
                    .contains(&DeclarationKind::DoubleRiichi))
    }
    fn remaining_tiles(&self) -> Option<u16> {
        let c = &self.input.context;
        c.drawable_tiles_remaining
            .or((c.is_last_wall_tile || c.is_last_discard).then_some(0))
    }
    fn fact(&self, f: &Fact) -> bool {
        let c = &self.input.context;
        let h = &self.input.hand;
        let holds = |face| h.winning_tile == face || h.concealed.contains(&face);
        match f {
            Fact::Custom { name, .. } if name == "holds_hong_zhong" => {
                holds(TileKind::Dragon(Dragon::Red))
            }
            Fact::Custom { name, .. } if name == "holds_fa_cai" => {
                holds(TileKind::Dragon(Dragon::Green))
            }
            Fact::Custom { name, .. } if name == "holds_pi" => self
                .marker
                .is_some_and(|m| holds(m) || wuhan_neighbor(m, false).is_some_and(holds)),
            Fact::ClosedHand => self.closed,
            Fact::OpenHand => !self.closed,
            Fact::SelfDraw => self.draw(),
            Fact::DiscardWin => matches!(self.input.source, WinSource::Discard { .. }),
            Fact::RobAddedKongWin => self.rob_added,
            Fact::RobConcealedKongWin => self.rob_concealed,
            Fact::RobKongResponse => matches!(self.input.source, WinSource::RobKong { .. }),
            Fact::DrawCauseKongReplacement => self.kong_draw(),
            Fact::DrawCauseFlowerReplacement => matches!(
                self.input.source,
                WinSource::SelfDraw {
                    cause: DrawCause::FlowerReplacement(_),
                    ..
                }
            ),
            Fact::WallRemainingEq(n) => self.remaining_tiles() == Some(*n),
            Fact::WallRemainingLte(n) => self.remaining_tiles().is_some_and(|left| left <= *n),
            Fact::LastWallTile => c.is_last_wall_tile,
            Fact::LastDiscard => c.is_last_discard,
            Fact::FirstDiscardAfterKong => c.first_discard_after_kong,
            Fact::ChainedKong => c.chained_kong,
            Fact::Declared(k) => self.declared(*k),
            Fact::NotDeclared(k) => !self.declared(*k),
            Fact::IsDealer => c.winner == c.dealer,
            Fact::HasConcealedKong => h.melds.iter().any(|m| m.kind == MeldKind::ConcealedKong),
            Fact::HasAddedKong => h.melds.iter().any(|m| m.kind == MeldKind::AddedKong),
            Fact::HasSpecialKong => h
                .melds
                .iter()
                .any(|m| m.kind == MeldKind::SpecialSingleKong),
            Fact::HasFlower => !h.flowers.is_empty(),
            Fact::FlowerCountGte(n) => h.flowers.len() >= *n as usize,
            Fact::WildcardCountGte(n) => self.d.wildcards_used >= *n,
            Fact::WildcardCountEq(n) => self.d.wildcards_used == *n,
            Fact::ActiveSeatsEq(n) => c.active_seats.len() == *n as usize,
            Fact::ActiveSeatsLte(n) => c.active_seats.len() <= *n as usize,
            Fact::OpeningHandWin | Fact::OpeningPhase => {
                matches!(self.input.source, WinSource::Other(WinOrigin::OpeningWin))
            }
            Fact::WinningHandHasMissingSuit | Fact::HoldsMissingSuit => c
                .missing_suit
                .is_some_and(|s| self.all.iter().any(|t| t.suit() == Some(s))),
            Fact::Custom { name, .. } if name == "other_seat_exposes_eighth_flower" => {
                matches!(self.input.source, WinSource::Discard { .. })
                    && h.winning_tile.is_flower()
                    && h.flowers.len() == 7
            }
            Fact::Custom { name, .. } => self.count(name).unwrap_or(0) > 0,
            Fact::OwnDrawTurn
            | Fact::OwnDiscardTurn
            | Fact::DiscardResponse
            | Fact::AfterClaim
            | Fact::TileIsMissingSuit
            | Fact::CanSelfDrawWin
            | Fact::IsReady
            | Fact::InFuriten
            | Fact::InMissedWinPass
            | Fact::PostChiSameTile
            | Fact::HasPairForOffered
            | Fact::HasTripletForOffered
            | Fact::HasSequenceForOffered
            | Fact::MayClaim
            | Fact::CanWinOnOffered
            | Fact::SeatHasMissingSuit
            | Fact::SeatIsReady
            | Fact::SeatIsWinner
            | Fact::ThirdWinnerTriggered
            | Fact::WallExhausted
            | Fact::HiddenWallTileMatches(_) => false,
        }
    }
    fn shape(&self, p: &HandPattern) -> bool {
        use HandPattern::{
            AllHonors, AllOf, AnyOf, Custom, FlowerHand, Not, SetsAndPair, SevenPairs,
            ThirteenOrphans,
        };
        match p {
            SetsAndPair {
                sets,
                require_sequences,
                forbid_sequences,
                pair_ranks,
            } => {
                self.d.sets.len() == *sets as usize
                    && self.d.pair.is_some()
                    && (!require_sequences || self.all_runs())
                    && (!forbid_sequences || self.all_pungs())
                    && pair_ranks.as_ref().is_none_or(|r| {
                        self.d
                            .pair
                            .and_then(TileKind::rank)
                            .is_some_and(|v| r.contains(&v))
                    })
            }
            SevenPairs { allow_duplicates } => {
                self.seven() && (*allow_duplicates || count_roots(self.all, &[]) == 0)
            }
            AllHonors => self.all.iter().all(|t| t.is_honor()),
            FlowerHand { min_flowers } => self.input.hand.flowers.len() >= *min_flowers as usize,
            ThirteenOrphans => matches!(self.d.pattern, ThirteenOrphans),
            Custom(id) => self.count(id.as_str()).unwrap_or(0) > 0 || *p == self.d.pattern,
            AnyOf(v) => v.iter().any(|q| self.shape(q)),
            AllOf(v) => v.iter().all(|q| self.shape(q)),
            Not(q) => !self.shape(q),
        }
    }
    fn guard(&self, p: &Predicate) -> bool {
        crate::eval_predicate_with_patterns(p, &|f| self.fact(f), &|h| self.shape(h))
    }

    fn guards_pass(&self, clauses: &[&Clause], applies: impl Fn(&Effect) -> bool) -> bool {
        let mut guards = clauses
            .iter()
            .filter_map(|c| match &c.effect {
                Effect::Award(_) | Effect::AcceptShape(_) => applies(&c.effect).then_some(&c.when),
                Effect::Legal
                | Effect::Impossible(_)
                | Effect::Punish(_)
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
                | Effect::ConfigureContinuation(_) => None,
            })
            .peekable();
        guards.peek().is_none() || guards.any(|p| self.guard(p))
    }
    fn award_value(&self, spec: &PatternAwardSpec, repeat: u32) -> Option<PatternAward> {
        let name = spec.pattern.as_str();
        let (fan, points) = match spec.value {
            AwardValue::Fan(n) => {
                let reduction = u32::from(
                    !self.closed
                        && matches!(
                            name,
                            "sanshoku_doujun"
                                | "ittsu"
                                | "chanta"
                                | "honitsu"
                                | "junchan"
                                | "chinitsu"
                        ),
                );
                (n.saturating_sub(reduction).checked_mul(repeat)?, 0)
            }
            AwardValue::Points(n) => (0, n.checked_mul(repeat.into())?),
            AwardValue::FixedBeans(beans) => {
                let native = beans.checked_div(self.r.reference_rate).ok()?;
                if native.den() != 1 {
                    return None;
                }
                (0, native.num().checked_mul(repeat.into())?)
            }
            AwardValue::Multiplier(_) => (0, 0),
        };
        Some(PatternAward {
            pattern: spec.pattern.clone(),
            fan,
            points,
            qualifying: spec.qualifying,
        })
    }
    fn awards(&self, shape: &HandPattern) -> Option<Vec<PatternAward>> {
        let clauses: Vec<_> = self.r.rules.iter().flat_map(|rule| &rule.clauses).collect();
        if !self.guards_pass(
            &clauses,
            |effect| matches!(effect, Effect::AcceptShape(p) if p == shape),
        ) {
            return None;
        }
        if clauses
            .iter()
            .any(|c| matches!(c.effect, Effect::DenyWin(_)) && self.guard(&c.when))
        {
            return None;
        }
        let mut candidates = vec![];
        let mut seen = HashSet::new();
        for spec in &self.r.scoring.patterns {
            // Equal award clauses are alternative guards for the same award.
            if !seen.insert(spec) {
                continue;
            }
            if !self.guards_pass(
                &clauses,
                |effect| matches!(effect, Effect::Award(a) if a == spec),
            ) {
                continue;
            }
            let name = spec.pattern.as_str();
            let repeat = self.count(name).unwrap_or(1);
            if repeat == 0 {
                continue;
            }
            candidates.push((spec, self.award_value(spec, repeat)?));
        }
        // Traverse through excluded intermediate patterns even if their own
        // predicate was false. Keep the result independent of clause ordering.
        let mut excluded = BTreeSet::new();
        for (origin, _) in &candidates {
            let mut visited = BTreeSet::from([&origin.pattern]);
            let mut pending: Vec<_> = origin.excludes.iter().collect();
            while let Some(id) = pending.pop() {
                // MCR 23 and 24 are mutually exclusive. Following the back
                // edge must never cancel the originating award itself.
                if !visited.insert(id) {
                    continue;
                }
                excluded.insert(id);
                for spec in self.r.scoring.patterns.iter().filter(|s| s.pattern == *id) {
                    pending.extend(&spec.excludes);
                }
            }
        }
        let mut result: Vec<_> = candidates
            .into_iter()
            .filter(|(s, _)| !excluded.contains(&s.pattern))
            .map(|(_, a)| a)
            .collect();
        if self.mcr()
            && result
                .iter()
                .any(|a| a.qualifying && !patterns::chicken(a.pattern.as_str()))
        {
            result.retain(|a| !patterns::chicken(a.pattern.as_str()));
        }
        if self.mcr() {
            // Two-group combinations cannot repeatedly reuse both groups.
            let mut available = self.runs.len().saturating_sub(1) as i128;
            for a in &mut result {
                if matches!(
                    a.pattern.as_str(),
                    "yi_ban_gao" | "xi_xiang_feng" | "lian_liu" | "lao_shao_fu"
                ) {
                    a.points = a.points.min(available);
                    available -= a.points;
                }
            }
            result.retain(|a| a.points != 0 || a.fan != 0);
        }
        if self.riichi() && result.iter().any(|a| a.qualifying && a.fan >= 13) {
            result.retain(|a| a.qualifying && a.fan >= 13)
        }
        if self.d.wildcards_used == 0 && !result.iter().any(|a| a.pattern.as_str() == "sha_gui") {
            for fan in self
                .r
                .setup
                .wildcards
                .iter()
                .filter_map(|w| w.no_wildcard_bonus_fan)
            {
                result.push(PatternAward {
                    pattern: "no_wildcard".into(),
                    fan,
                    points: 0,
                    qualifying: false,
                });
            }
        }
        // WRC §11.5.4: renho is a standalone mangan. Dora can raise the
        // ordinary alternative only if that hand has its own yaku.
        if self.riichi() {
            if let Some(i) = result.iter().position(|a| a.pattern.as_str() == "renho") {
                let renho = result.remove(i);
                if !result.iter().any(|a| a.qualifying)
                    || self.share(&result)? <= self.share(std::slice::from_ref(&renho))?
                {
                    result = vec![renho];
                }
            }
        }
        self.qualifies(&result).then_some(result)
    }

    fn qualifies(&self, result: &[PatternAward]) -> bool {
        let bonus = self.bonus();
        let min = self.r.winning.min_score_points;
        let mut qualifying = 0;
        let mut qualified = false;
        for a in result {
            if a.qualifying || !self.r.winning.min_score_excludes_bonus {
                qualifying += i128::from(a.fan) + a.points;
            }
            qualified |= a.qualifying;
        }
        if !self.r.winning.min_score_excludes_bonus
            && !result.iter().any(|a| a.pattern.as_str() == "hua_pai")
        {
            qualifying += bonus.1;
            qualified |= bonus.1 > 0
        }
        qualifying >= min && (!self.r.winning.require_qualifying_pattern || qualified)
    }

    fn bonus(&self) -> (i128, i128) {
        let mut total = 0;
        let mut eligible = 0;
        let h = &self.input.hand;
        for b in &self.r.setup.bonuses {
            let n = h
                .flowers
                .iter()
                .copied()
                .chain(h.animals.iter().copied().map(TileKind::Animal))
                .filter(|t| b.bonus_tiles.contains(t))
                .count();
            let points = n as i128 * b.score_per_bonus;
            total += points;
            if b.counts_toward_minimum {
                eligible += points
            }
        }
        (total, eligible)
    }
}

/// Quote with a table marker supplied by the trusted engine. The private
/// Harbin marker is never stored on WinInput or in wildcard metadata.
pub fn quote_with_marker(
    r: &ResolvedRuleset,
    input: &WinInput,
    marker: Option<TileKind>,
) -> Result<(WinScore, Vec<Transfer>), ScoreError> {
    quote_with_marker_and_rob(r, input, marker, None)
}

struct ValidatedHand {
    tiles: Vec<TileKind>,
    all: Vec<TileKind>,
    closed: bool,
    rob_modes: &'static [(bool, bool)],
}

fn validate_hand(
    r: &ResolvedRuleset,
    input: &WinInput,
    robbed_kong: Option<MeldKind>,
) -> Result<ValidatedHand, ScoreError> {
    use ScoreError::{IneligibleWin, InvalidContext, InvalidHand};
    let h = &input.hand;
    let c = &input.context;
    let active = &c.active_seats;
    let payer = supplier(input);
    if c.starting_seat_count != r.seat_count()
        || !c.starting_seat_count.contains(c.dealer)
        || active.len() < 2
        || !active.contains(&c.winner)
        || active.iter().any(|&s| !c.starting_seat_count.contains(s))
        || active.iter().collect::<BTreeSet<_>>().len() != active.len()
        || c.direct_kong_supplier
            .is_some_and(|p| !active.contains(&p) || p == c.winner)
        || payer.is_some_and(|p| !active.contains(&p) || p == c.winner)
    {
        return Err(InvalidContext);
    }
    let mut tiles = h.concealed.clone();
    tiles.push(h.winning_tile);
    if r.setup.require_missing_suit
        && c.missing_suit
            .is_none_or(|s| hand_has_missing_suit(&tiles, &h.melds, s))
    {
        return Err(IneligibleWin);
    }
    let priority = &r.actions.priority;
    let rob = matches!(input.source, WinSource::RobKong { .. });
    let rob_modes: &[(bool, bool)] = if !rob {
        &[(false, false)]
    } else {
        match (
            robbed_kong,
            priority.allow_rob_added_kong,
            priority.allow_rob_concealed_kong,
        ) {
            (None, true, true) => &[(true, false), (false, true)],
            (Some(MeldKind::AddedKong) | None, true, _) => &[(true, false)],
            (Some(MeldKind::ConcealedKong) | None, _, true) => &[(false, true)],
            _ => return Err(IneligibleWin),
        }
    };
    match input.source {
        WinSource::Discard { .. } if priority.forbid_ordinary_discard_win => {
            return Err(IneligibleWin)
        }
        WinSource::Other(WinOrigin::OpeningWin) if !r.winning.allow_opening_win => {
            return Err(IneligibleWin)
        }
        WinSource::Other(WinOrigin::FlowerWin) if !r.winning.allow_flower_win => {
            return Err(IneligibleWin)
        }
        WinSource::SelfDraw { .. }
        | WinSource::Discard { .. }
        | WinSource::RobKong { .. }
        | WinSource::Other(_) => {}
    }
    let closed = is_closed_hand(&h.melds);
    for &k in &c.declared {
        let config = r.actions.declarations.iter().find(|x| {
            x.kind == k || (k == DeclarationKind::DoubleRiichi && x.kind == DeclarationKind::Riichi)
        });
        if config.is_none_or(|x| x.requires_closed && !closed) {
            return Err(IneligibleWin);
        }
    }
    // Red and ordinary fives share a face, but use different physical stock.
    let copies = tiles.iter().chain(h.melds.iter().flat_map(|m| &m.tiles));
    if r.setup.tile_inventory == TileInventorySpec::RiichiRedFives136
        || copies.clone().any(|t| t.is_red())
    {
        let stock = TileCounts::from_tiles(
            crate::expand_inventory(&r.setup.tile_inventory)
                .into_iter()
                .map(|(_, t)| t),
        );
        let held = TileCounts::from_tiles(copies.copied());
        if held
            .iter()
            .any(|(t, n)| t.rank() == Some(5) && n > stock.get(t))
        {
            return Err(InvalidHand);
        }
    }
    let all = full(&tiles, &h.melds);
    if TileCounts::from_tiles(all.iter().copied())
        .iter()
        .any(|(_, n)| n > 4)
    {
        return Err(InvalidHand);
    }
    Ok(ValidatedHand {
        tiles,
        all,
        closed,
        rob_modes,
    })
}

fn wins_on_discarded_flower(r: &ResolvedRuleset, input: &WinInput) -> bool {
    let h = &input.hand;
    matches!(input.source, WinSource::Discard { .. })
        && h.winning_tile.is_flower()
        && h.flowers.len() == 7
        && !h.flowers.contains(&h.winning_tile)
        && r.scoring
            .patterns
            .iter()
            .any(|s| s.pattern.as_str() == "qi_qiang_yi")
}

/// Quote with the engine's table marker and the kind of kong being robbed.
/// Without an offer kind, score each enabled kong kind separately and
/// return the best eligible quote. Awards from different offers never stack.
pub fn quote_with_marker_and_rob(
    r: &ResolvedRuleset,
    input: &WinInput,
    marker: Option<TileKind>,
    robbed_kong: Option<MeldKind>,
) -> Result<(WinScore, Vec<Transfer>), ScoreError> {
    use ScoreError::{IneligibleWin, InvalidContext, InvalidHand};
    let h = &input.hand;
    let c = &input.context;
    let ValidatedHand {
        tiles,
        all,
        closed,
        rob_modes,
    } = validate_hand(r, input, robbed_kong)?;
    let locked = h.melds.iter().filter(|m| ordinary(m)).count();
    let flower_ron = wins_on_discarded_flower(r, input);
    let mut exposed = h.flowers.clone();
    if flower_ron {
        exposed.push(h.winning_tile)
    }
    let mut ds = solve(
        r,
        &tiles,
        &h.melds,
        &exposed,
        &c.wildcards,
        Some(&input.source),
    );
    if let Some(treasure) = treasure_draw(r, input, marker) {
        ds.push((treasure, None));
    }
    if matches!(input.source, WinSource::Other(WinOrigin::OpeningWin)) && ds.is_empty() {
        let wildcards_used = u8::try_from(
            tiles
                .iter()
                .filter(|t| {
                    r.setup.wildcards.iter().any(|w| w.wildcards.contains(t))
                        || c.wildcards.contains(t)
                })
                .count(),
        )
        .map_err(|_out_of_range| InvalidHand)?;
        ds.push((
            Decomposition {
                pattern: HandPattern::Custom("opening".into()),
                locked,
                represented_tiles: None,
                sets: vec![],
                pair: None,
                wildcards_used,
            },
            None,
        ));
    }
    if ds.is_empty() {
        return Err(InvalidHand);
    }
    let mut best = None;
    for (d, shape) in &ds {
        if matches!(d.pattern, HandPattern::FlowerHand { .. })
            != (flower_ron || matches!(input.source, WinSource::Other(WinOrigin::FlowerWin)))
        {
            continue;
        }
        let represented = if d.wildcards_used > 0 {
            d.represented()
        } else {
            None
        };
        let interpreted = represented.as_deref().unwrap_or(&all);
        if r.setup.require_missing_suit
            && c.missing_suit
                .is_some_and(|s| hand_has_missing_suit(interpreted, &[], s))
        {
            continue;
        }
        let interpretations = roles(d, h.winning_tile, d.locked)
            .into_iter()
            .flat_map(|wait| rob_modes.iter().map(move |&mode| (wait, mode)));
        for (wait, (rob_added, rob_concealed)) in interpretations {
            let mut runs = vec![];
            let mut pungs = vec![];
            for &g in &d.sets {
                match g {
                    SetGroup::Sequence(t) => runs.push(t),
                    SetGroup::Triplet(t) | SetGroup::Kong(t) => pungs.push(t),
                }
            }
            let a = Interpretation {
                r,
                input,
                marker,
                rob_added,
                rob_concealed,
                d,
                wait,
                all: interpreted,
                physical: &all,
                runs,
                pungs,
                closed,
                locked: d.locked,
            };
            if matches!(input.source, WinSource::Other(WinOrigin::OpeningWin))
                && !r.rules.iter().flat_map(|rule| &rule.clauses).any(|cl| {
                    matches!(
                        cl.hook,
                        Hook::OpeningWin | Hook::Attempt(ActionKind::OpeningWin)
                    ) && matches!(cl.effect, Effect::Legal)
                        && a.guard(&cl.when)
                })
            {
                continue;
            }
            let Some(patterns) = a.awards(shape.unwrap_or(&d.pattern)) else {
                continue;
            };
            // A nondealer's extra opening tile is the Fuzhou marker. It
            // must complete 抢金 and cannot count as a third held 金.
            if matches!(input.source, WinSource::Other(WinOrigin::OpeningWin))
                && c.winner != c.dealer
                && h.concealed.len() == usize::from(r.setup.starting_hand_size)
                && a.has_pattern("qiang_jin")
                && !patterns.iter().any(|p| p.pattern.as_str() == "qiang_jin")
            {
                continue;
            }
            let Some(transfers) = a.price(&patterns) else {
                continue;
            };
            let gain = transfers
                .iter()
                .try_fold(ExactRatio::ZERO, |sum, t| sum.checked_add(t.native))
                .map_err(|_overflow| InvalidContext)?;
            // A win quote is integral even when later side payments split a receipt.
            if gain.den() != 1 {
                return Err(InvalidContext);
            }
            let gain = gain.num();
            let native_gain = NativeAmount(gain);
            let score = WinScore {
                patterns,
                native_gain,
                gold_beans: r.native_to_beans(native_gain),
            };
            if best
                .as_ref()
                .is_none_or(|(previous, _): &(WinScore, Vec<Transfer>)| {
                    previous.native_gain.0 < gain
                })
            {
                best = Some((score, transfers))
            }
        }
    }
    best.ok_or(IneligibleWin)
}

/// Wuhan indicator cycle, skipping red in either direction.
pub fn wuhan_neighbor(k: TileKind, forward: bool) -> Option<TileKind> {
    if let TileKind::Suited { suit, rank, .. } = k {
        return Some(TileKind::suited(
            suit,
            (rank + if forward { 0 } else { 7 }) % 9 + 1,
        ));
    }
    let honors = Wind::ALL
        .map(TileKind::Wind)
        .into_iter()
        .chain(Dragon::ALL.map(TileKind::Dragon))
        .collect::<Vec<_>>();
    let mut i = honors.iter().position(|&v| v == k)?;
    loop {
        i = (i + if forward { 1 } else { honors.len() - 1 }) % honors.len();
        if honors[i] != TileKind::Dragon(Dragon::Red) {
            return Some(honors[i]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solver::standard;
    use crate::RulesetExt;
    use mahjong_types::{
        ChangePolicy, ClaimPriorityConfig, CompletedHand, EditionStatus, EventId, Rule, Ruleset,
        SeatCount,
    };

    fn robbery_rules(guard: Fact, allow_rob_added_kong: bool) -> Ruleset {
        Ruleset {
            id: "robbery".into(),
            version: "1".into(),
            name: "Robbery".into(),
            edition_status: EditionStatus::Provisional,
            allowed_changes: ChangePolicy::Locked,
            rules: vec![Rule {
                id: "win".into(),
                clauses: vec![
                    Clause {
                        hook: Hook::Setup,
                        when: Predicate::Always,
                        effect: Effect::SetSeatCount(SeatCount::Four),
                    },
                    Clause {
                        hook: Hook::Setup,
                        when: Predicate::Always,
                        effect: Effect::ConfigurePriority(ClaimPriorityConfig {
                            allow_rob_added_kong,
                            allow_rob_concealed_kong: true,
                            ..Default::default()
                        }),
                    },
                    Clause {
                        hook: Hook::CheckWin,
                        when: Predicate::Fact(guard),
                        effect: Effect::AcceptShape(standard(4)),
                    },
                ],
            }],
        }
    }

    fn robbery_input() -> WinInput {
        // The supplier can hold all four 3-wan. The offered copy completes 123.
        WinInput {
            hand: CompletedHand {
                concealed: [1, 2, 4, 5, 6, 7, 8, 9, 9, 9, 9, 5, 5]
                    .map(|rank| TileKind::suited(Suit::Wan, rank))
                    .into(),
                winning_tile: TileKind::suited(Suit::Wan, 3),
                melds: vec![],
                flowers: vec![],
                animals: vec![],
            },
            source: WinSource::RobKong {
                offer: EventId(1),
                from: SeatId::WEST,
            },
            context: ScoringContext {
                winner: SeatId::SOUTH,
                dealer: SeatId::EAST,
                active_seats: SeatCount::Four.seats().collect(),
                starting_seat_count: SeatCount::Four,
                seat_wind: Wind::South,
                round_wind: Wind::East,
                missing_suit: None,
                declared: vec![],
                is_last_wall_tile: false,
                is_last_discard: false,
                first_discard_after_kong: false,
                chained_kong: false,
                linked_kong_event: None,
                ippatsu_eligible: false,
                dealer_opening_hand: false,
                first_uninterrupted_draw: false,
                direct_kong_supplier: None,
                visible_copies_of_winning_tile: 0,
                wait_count: 1,
                nine_gates_true_wait: false,
                drawable_tiles_remaining: None,
                dealer_streak: 0,
                honba: 0,
                dora_indicators: vec![],
                ura_dora_indicators: vec![],
                wildcards: vec![],
                post_win_flips: vec![],
            },
        }
    }

    #[test]
    fn robbery_awards_apply_to_only_one_offer_even_when_the_kind_is_unknown() {
        let input = robbery_input();
        for (added, concealed) in [(2, 2), (2, 5), (5, 2)] {
            let mut rules = robbery_rules(Fact::RobKongResponse, true);
            for (guard, name, points) in [
                (Fact::RobAddedKongWin, "added", added),
                (Fact::RobConcealedKongWin, "concealed", concealed),
            ] {
                rules.rules[0].clauses.push(Clause {
                    hook: Hook::ScoreWin,
                    when: Predicate::Fact(guard),
                    effect: Effect::Award(PatternAwardSpec {
                        pattern: name.into(),
                        value: AwardValue::Points(points),
                        qualifying: true,
                        excludes: vec![],
                    }),
                });
            }
            let r = rules.resolve(&[]).unwrap();
            let explicit = |kind| {
                quote_with_marker_and_rob(&r, &input, None, Some(kind))
                    .unwrap()
                    .0
            };
            let promotion = explicit(MeldKind::AddedKong);
            let hidden = explicit(MeldKind::ConcealedKong);
            assert_eq!(promotion.native_gain, NativeAmount(1 + added));
            assert_eq!(hidden.native_gain, NativeAmount(1 + concealed));
            let best = score_win(&r, &input).unwrap();
            assert_eq!(best.patterns.len(), 1);
            assert_eq!(
                best,
                if added >= concealed {
                    promotion
                } else {
                    hidden
                }
            );
        }
    }

    #[test]
    fn concealed_only_guard_rejects_an_added_kong_even_when_both_can_be_robbed() {
        let input = robbery_input();
        let quote = |r: &Ruleset, kind| {
            let r = r.resolve(&[]).unwrap();
            crate::quote_with_marker_and_rob(&r, &input, None, kind).map(|(s, _)| s.native_gain)
        };
        let added = Some(MeldKind::AddedKong);
        let concealed = Some(MeldKind::ConcealedKong);
        let rejected = Err(ScoreError::IneligibleWin);
        let accepted = Ok(NativeAmount(1));
        let rules = robbery_rules(Fact::RobConcealedKongWin, true);
        assert_eq!(quote(&rules, added), rejected);
        assert_eq!(quote(&rules, concealed), accepted);
        assert_eq!(quote(&rules, None), accepted);

        let rules = robbery_rules(Fact::RobAddedKongWin, true);
        assert_eq!(quote(&rules, added), accepted);
        assert_eq!(quote(&rules, concealed), rejected);
        assert_eq!(
            quote(&robbery_rules(Fact::RobAddedKongWin, false), None),
            rejected
        );

        let rules = robbery_rules(Fact::RobKongResponse, false);
        assert_eq!(quote(&rules, added), rejected);
        assert_eq!(quote(&rules, concealed), accepted);
        assert_eq!(quote(&rules, None), accepted);
        assert_eq!(quote(&rules, Some(MeldKind::OpenKong)), rejected);

        let mut resolved = rules.resolve(&[]).unwrap();
        resolved.actions.priority.allow_rob_concealed_kong = false;
        assert_eq!(score_win(&resolved, &input), Err(ScoreError::IneligibleWin));
        resolved.actions.priority.allow_rob_added_kong = true;
        assert_eq!(
            score_win(&resolved, &input).map(|s| s.native_gain),
            accepted
        );
    }
}
