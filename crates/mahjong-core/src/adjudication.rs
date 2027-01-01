//! Build the alternatives once, from the acting seat and public offer. The
//! frozen alternatives are also the authority when an attempt is submitted.
use crate::{
    arrangement,
    claims::Entry,
    game::{Game, Opening, Replacement, ResultOf},
};
use mahjong_rules_core::{
    classify_attempt_with_patterns, find_decompositions_with_wildcards, is_closed_hand,
    is_valid_meld_chi, quote_with_marker, shanten_with_wildcards, winning_tiles_with_wildcards,
    wuhan_neighbor, SetGroup,
};
use mahjong_types::{
    Action, ActionKind, BlockReason, CompletedHand, Declaration, DeclarationKind, Dragon,
    DrawCause, Effect, EngineError, EventId, EventKind, Fact, HandPattern, Hook, JokerSlot, Kong,
    KongCandidate, KongReplacementChoice, Meld, MeldId, MeldKind, Phase, Ruling, SeatId,
    SeatTileId, SortPlan, Suit, TileCounts, TileInventorySpec, TileKind, ViolationPlan, WinInput,
    WinSource, Wind,
};
use std::collections::BTreeSet;

fn kind(a: &Action) -> ActionKind {
    match a {
        Action::Draw => ActionKind::Draw,
        Action::Discard(_) => ActionKind::Discard,
        Action::Pong(_) => ActionKind::Pong,
        Action::Chi(_) => ActionKind::Chi,
        Action::Kong(Kong::SpecialSingle(_)) => ActionKind::SpecialKong,
        Action::Kong(_) => ActionKind::Kong,
        Action::ChooseKongReplacement(_) => ActionKind::ChooseKongReplacement,
        Action::WinKongCandidate(_) => ActionKind::WinKongCandidate,
        Action::Win => ActionKind::Win,
        Action::Pass => ActionKind::Pass,
        Action::EndTurn => ActionKind::EndTurn,
        Action::ExposeFlower(_) => ActionKind::ExposeFlower,
        Action::ExtractBonus(_) => ActionKind::ExtractBonus,
        Action::FlowerWin => ActionKind::FlowerWin,
        Action::OpeningWin => ActionKind::OpeningWin,
        Action::Riichi(_) => ActionKind::Riichi,
        Action::Declare(_) => ActionKind::Declare,
        Action::Arrange(_) => ActionKind::Arrange,
        Action::ChooseMissingSuit(_) => ActionKind::ChooseMissingSuit,
        Action::Exchange(_) => ActionKind::Exchange,
    }
}
pub(crate) fn classify_action(game: &Game, e: &Entry, a: &Action) -> ResultOf<Ruling> {
    if let Action::Arrange(edit) = a {
        let seat = game.seat(e.key.seat);
        arrangement::apply_edit(
            &mut seat.layout.clone(),
            edit,
            &seat.hand.iter().map(|t| t.1).collect::<Vec<_>>(),
        )?;
    }
    if e.legal.contains(a) {
        return Ok(Ruling::Legal);
    }
    if *a == Action::Win {
        if let Some(reason) = &e.blocked_win {
            return Ok(Ruling::Impossible(reason.clone()));
        }
    }
    if let Some((_, plan)) = e.mistakes.iter().find(|(b, _)| a == b) {
        return Ok(Ruling::Punishable(plan.clone()));
    }
    if a == &Action::EndTurn && game.s.phase == Phase::Discard && game.s.expired {
        return Err(EngineError::DuplicateReply);
    }
    if !game.supports(kind(a)) {
        return Ok(Ruling::Impossible(BlockReason::UnsupportedAction));
    }
    if let Action::Discard(h) = a {
        if game.s.phase == Phase::Discard {
            let p = e.key.seat;
            if !game.seat(p).hand.iter().any(|t| t.1 == *h) {
                return Err(EngineError::InvalidArgument);
            }
            if let Ruling::Impossible(r) = game.rule_ruling(p, a, true) {
                return Ok(Ruling::Impossible(r));
            }
            return Ok(Ruling::Impossible(BlockReason::RestrictedBy(
                "discard_restriction".into(),
            )));
        }
    }
    if e.legal.iter().any(|b| kind(b) == kind(a))
        && !matches!(
            a,
            Action::Chi(None) | Action::Pong(None) | Action::Kong(Kong::Unspecified)
        )
    {
        return Err(EngineError::InvalidArgument);
    }
    if let Ruling::Impossible(reason) = game.rule_ruling(e.key.seat, a, false) {
        if matches!(reason, BlockReason::RestrictedBy(_))
            || *a == Action::EndTurn && game.has_attempt(ActionKind::EndTurn)
        {
            return Ok(Ruling::Impossible(reason));
        }
    }
    Ok(Ruling::Impossible(BlockReason::WrongPhase))
}

impl Game {
    fn supports(&self, k: ActionKind) -> bool {
        self.rules.actions.supported_actions.contains(&k)
            || matches!(
                k,
                ActionKind::Draw
                    | ActionKind::Discard
                    | ActionKind::Arrange
                    | ActionKind::Pass
                    | ActionKind::EndTurn
            )
    }
    pub(crate) fn opening_types(&self, p: SeatId) -> [bool; 4] {
        let tiles = TileCounts::from_tiles(self.seat(p).hand.iter().map(|t| t.2.base_kind()));
        let types = [
            tiles.iter().any(|(_, n)| n == 4),
            tiles
                .iter()
                .all(|(t, _)| !matches!(t.rank(), Some(2 | 5 | 8))),
            Suit::ALL
                .iter()
                .any(|s| tiles.iter().all(|(t, _)| t.suit() != Some(*s))),
            tiles.iter().filter(|(_, n)| *n >= 3).count() >= 2,
        ];
        types
    }
    fn pi(&self, k: TileKind) -> bool {
        self.s
            .public_indicators
            .iter()
            .any(|&m| m == k || matches!(wuhan_neighbor(m, false), Some(n) if n == k))
    }
    pub(crate) fn forced_special(&self, k: TileKind) -> bool {
        k == TileKind::Dragon(Dragon::Red)
            || self.rules.id.as_str() == "wuhan-hongzhong-facai-gang"
                && k == TileKind::Dragon(Dragon::Green)
            || self.rules.id.as_str() == "wuhan-qipi-silai" && self.pi(k)
    }
    pub(crate) fn can_flower_win(&self, p: SeatId) -> bool {
        self.rules.winning.allow_flower_win
            && self.rule_ruling(p, &Action::FlowerWin, true) == Ruling::Legal
            && self
                .win_input(p, true)
                .is_some_and(|input| self.score(&input).is_ok())
    }
    fn has_attempt(&self, action: ActionKind) -> bool {
        self.rules
            .rules
            .iter()
            .flat_map(|r| &r.clauses)
            .any(|c| c.hook == Hook::Attempt(action))
    }

    fn custom_action_fact(
        &self,
        p: SeatId,
        a: &Action,
        selected: Option<TileKind>,
        held_flower: bool,
        name: &str,
    ) -> bool {
        let seat = self.seat(p);
        let held_or_winning = move |matches: fn(TileKind) -> bool| {
            seat.hand.iter().any(|t| matches(t.2))
                || *a == Action::Win && selected.is_some_and(matches)
        };
        match name {
            "si_xi" => self.opening_types(p)[0],
            "ban_ban_hu" => self.opening_types(p)[1],
            "que_yi_se" => self.opening_types(p)[2],
            "liu_liu_shun" => self.opening_types(p)[3],
            "selected_hong_zhong" => selected == Some(TileKind::Dragon(Dragon::Red)),
            "selected_fa_cai" => selected == Some(TileKind::Dragon(Dragon::Green)),
            "selected_pi" | "selected_pi_zi" => selected.is_some_and(|k| self.pi(k)),
            "holds_hong_zhong" => held_or_winning(|k| k == TileKind::Dragon(Dragon::Red)),
            "holds_fa_cai" => held_or_winning(|k| k == TileKind::Dragon(Dragon::Green)),
            "holds_pi" => {
                seat.hand.iter().any(|t| self.pi(t.2))
                    || *a == Action::Win && selected.is_some_and(|k| self.pi(k))
            }
            "passed_win_face" => selected.is_some_and(|k| {
                self.s
                    .passed_win
                    .get(p)
                    .is_some_and(|v| v.contains(&k.base_kind()))
            }),
            "passed_pong_face" => selected.is_some_and(|k| {
                self.s
                    .passed_pong
                    .get(p)
                    .is_some_and(|v| v.contains(&k.base_kind()))
            }),
            "flower_win_pending" => {
                held_flower || self.s.flower_offer.is_some_and(|o| o.owner == p)
            }
            "other_seat_exposes_eighth_flower" => self.s.flower_offer.is_some_and(|o| o.owner != p),
            "deferred_seven_flower_win" => self.s.deferred_seven.contains(&p),
            "can_qiang_jin" => self
                .qiang_jin_input(p)
                .and_then(|input| self.score(&input).ok())
                .is_some_and(|score| {
                    score
                        .patterns
                        .iter()
                        .any(|award| award.pattern.as_str() == "qiang_jin")
                }),
            "tile_is_jin" | "selected_lai_zi" | "selected_wildcard" => {
                selected.is_some_and(|t| self.s.wildcards.contains(&t))
            }
            "selected_north" | "holds_north" | "can_extract_north" => {
                selected == Some(TileKind::Wind(Wind::North))
            }
            _ => false,
        }
    }

    fn action_facts<'a>(
        &'a self,
        p: SeatId,
        a: &'a Action,
        valid: bool,
    ) -> impl Fn(&Fact) -> bool + 'a {
        use Fact::{
            ActiveSeatsEq, ActiveSeatsLte, AfterClaim, CanSelfDrawWin, CanWinOnOffered,
            ChainedKong, ClosedHand, Custom, Declared, DiscardResponse, DiscardWin,
            DrawCauseFlowerReplacement, DrawCauseKongReplacement, FirstDiscardAfterKong,
            FlowerCountGte, HasAddedKong, HasConcealedKong, HasFlower, HasPairForOffered,
            HasSequenceForOffered, HasSpecialKong, HasTripletForOffered, HiddenWallTileMatches,
            HoldsMissingSuit, InFuriten, InMissedWinPass, IsDealer, IsReady, LastDiscard,
            LastWallTile, MayClaim, NotDeclared, OpenHand, OpeningHandWin, OpeningPhase,
            OwnDiscardTurn, OwnDrawTurn, PostChiSameTile, RobAddedKongWin, RobConcealedKongWin,
            RobKongResponse, SeatHasMissingSuit, SeatIsReady, SeatIsWinner, SelfDraw,
            ThirdWinnerTriggered, TileIsMissingSuit, WallExhausted, WallRemainingEq,
            WallRemainingLte, WildcardCountEq, WildcardCountGte, WinningHandHasMissingSuit,
        };
        let seat = self.seat(p);
        let r = &seat.restrictions;
        let selected = match a {
            Action::Discard(h)
            | Action::Kong(Kong::SpecialSingle(h))
            | Action::ExposeFlower(h)
            | Action::ExtractBonus(h)
            | Action::Riichi(h) => seat.hand.iter().find(|t| t.1 == *h).map(|t| t.2),
            Action::Exchange(_)
            | Action::ChooseMissingSuit(_)
            | Action::Draw
            | Action::Chi(_)
            | Action::Pong(_)
            | Action::Kong(
                Kong::Unspecified | Kong::Open(_) | Kong::Concealed(_) | Kong::Added(..),
            )
            | Action::ChooseKongReplacement(_)
            | Action::WinKongCandidate(_)
            | Action::Win
            | Action::FlowerWin
            | Action::OpeningWin
            | Action::Pass
            | Action::Declare(_)
            | Action::Arrange(_)
            | Action::EndTurn => self.s.window.offer.map(|o| o.kind),
        };
        let held_flower = self.s.flower_offer.is_none()
            && seat
                .drawn
                .is_some_and(|h| seat.hand.iter().any(|t| t.1 == h && t.2.is_flower()));
        let wild = move || {
            if *a == Action::OpeningWin
                && self.rules.setup.tile_inventory == TileInventorySpec::Malaysian3p84
            {
                #[expect(
                    clippy::expect_used,
                    reason = "HandStarted records every seat's hand before flower replacements"
                )]
                let hand = if let EventKind::HandStarted(deal) = &self.events[0].kind {
                    deal.hands.get(p)
                } else {
                    None
                }
                .expect("Malaysian opening win requires the seat's initially dealt hand");
                return hand
                    .iter()
                    .filter(|t| t.1 == TileKind::Joker(JokerSlot::General))
                    .count()
                    .to_le_bytes()[0];
            }
            seat.hand
                .iter()
                .filter(|t| self.s.wildcards.contains(&t.2))
                .count()
                .to_le_bytes()[0]
        };
        let phase = self.s.phase;
        move |f: &Fact| match f {
            OwnDrawTurn => phase == Phase::Draw,
            OwnDiscardTurn => phase == Phase::Discard,
            OpeningPhase => phase == Phase::Setup,
            DiscardResponse => phase == Phase::DiscardClaims,
            RobKongResponse => phase == Phase::RobKong,
            AfterClaim => self.s.after_call.is_some(),
            IsDealer => p == self.dealer,
            ActiveSeatsEq(n) => self.active().len() == *n as usize,
            ActiveSeatsLte(n) => self.active().len() <= *n as usize,
            WallRemainingEq(n) => self.remaining() == *n,
            WallRemainingLte(n) => self.remaining() <= *n,
            ClosedHand => is_closed_hand(&seat.melds),
            OpenHand => !is_closed_hand(&seat.melds),
            HoldsMissingSuit | WinningHandHasMissingSuit => r
                .missing_suit
                .is_some_and(|s| seat.hand.iter().any(|t| t.2.suit() == Some(s))),
            TileIsMissingSuit => {
                r.missing_suit.is_some() && selected.and_then(TileKind::suit) == r.missing_suit
            }
            HasConcealedKong => matches!(a, Action::Kong(Kong::Concealed(_))),
            HasAddedKong => matches!(a, Action::Kong(Kong::Added(..))),
            HasSpecialKong => matches!(a, Action::Kong(Kong::SpecialSingle(_))),
            HasFlower => seat.hand.iter().any(|t| self.bonus(t.2).is_some()),
            FlowerCountGte(n) => {
                self.s.bonuses[p.index()].len() + usize::from(held_flower) >= *n as usize
            }
            WildcardCountEq(n) => wild() == *n,
            WildcardCountGte(n) => wild() >= *n,
            CanSelfDrawWin => self.can_self_draw_win(p),
            IsReady
            | CanWinOnOffered
            | HasPairForOffered
            | HasTripletForOffered
            | HasSequenceForOffered
            | MayClaim => valid,
            Declared(d) => r.declared.contains(d),
            NotDeclared(d) => !r.declared.contains(d),
            InFuriten => r.in_furiten,
            InMissedWinPass => r.missed_win_pass,
            PostChiSameTile => r
                .post_chi_forbidden
                .is_some_and(|k| selected.map(TileKind::base_kind) == Some(k.base_kind())),
            LastWallTile | LastDiscard => self.remaining() == 0,
            FirstDiscardAfterKong => self.s.linked.is_some(),
            Custom { name, .. } => self.custom_action_fact(p, a, selected, held_flower, name),
            SelfDraw
            | DiscardWin
            | RobAddedKongWin
            | RobConcealedKongWin
            | DrawCauseKongReplacement
            | DrawCauseFlowerReplacement
            | ChainedKong
            | OpeningHandWin
            | SeatHasMissingSuit
            | SeatIsReady
            | SeatIsWinner
            | ThirdWinnerTriggered
            | WallExhausted
            | HiddenWallTileMatches(_) => false,
        }
    }
    fn rule_ruling(&self, p: SeatId, a: &Action, valid: bool) -> Ruling {
        classify_attempt_with_patterns(
            &self.rules,
            kind(a),
            self.action_facts(p, a, valid),
            |pattern| self.matches_action_pattern(p, pattern, matches!(a, Action::Win)),
        )
    }

    pub(crate) fn matches_action_pattern(
        &self,
        p: SeatId,
        pattern: &HandPattern,
        include_offer: bool,
    ) -> bool {
        let seat = self.seat(p);
        let mut tiles: Vec<_> = seat.hand.iter().map(|t| t.2).collect();
        let offer = self.s.window.offer.filter(|_| include_offer);
        tiles.extend(offer.map(|o| o.kind));
        mahjong_rules_core::matches_action_pattern(
            &self.rules,
            pattern,
            &tiles,
            &seat.melds,
            &self.flowers(p),
            &self.s.wildcards,
            offer.is_some(),
        )
    }
    pub(crate) fn expiry_plan(&self, p: SeatId) -> Option<ViolationPlan> {
        let facts = self.action_facts(p, &Action::EndTurn, false);
        self.rules
            .rules
            .iter()
            .flat_map(|r| &r.clauses)
            .find_map(|c| {
                let Effect::Punish(plan) = &c.effect else {
                    return None;
                };
                (c.hook == Hook::ObligationExpired
                    && mahjong_rules_core::eval_predicate_with_patterns(
                        &c.when,
                        &facts,
                        &|pattern| self.matches_action_pattern(p, pattern, false),
                    ))
                .then(|| plan.clone())
            })
    }
    pub(crate) fn enumerate(&self, e: &mut Entry) {
        let p = e.key.seat;
        let seat = self.seat(p);
        let legal = &mut e.legal;
        if self.s.flower_offer.is_some() {
            legal.extend([Action::FlowerWin, Action::Pass]);
            return;
        }
        if let Some(replacement) = self.s.replacement {
            match replacement {
                Replacement::Choose(_) => legal.extend(
                    [
                        KongReplacementChoice::Single,
                        KongReplacementChoice::ExposeTwo,
                    ]
                    .map(Action::ChooseKongReplacement),
                ),
                Replacement::Candidates { .. } => {
                    for which in [KongCandidate::First, KongCandidate::Second] {
                        if self
                            .candidate_input(p, which)
                            .is_some_and(|i| self.score(&i).is_ok())
                        {
                            legal.push(Action::WinKongCandidate(which));
                        }
                    }
                    legal.push(Action::Pass);
                }
            }
            return;
        }
        match self.s.phase {
            Phase::Setup => match self.s.opening {
                Opening::Bonus => {
                    let can_win = self.rule_ruling(p, &Action::OpeningWin, true) == Ruling::Legal;
                    if can_win {
                        legal.push(Action::OpeningWin);
                    }
                    let mandatory_win = can_win
                        && (self.rules.setup.tile_inventory == TileInventorySpec::Malaysian3p84
                            || self.red_opening());
                    if !mandatory_win {
                        legal.push(Action::Pass);
                    }
                }
                Opening::Exchange => {
                    let tiles = seat
                        .hand
                        .iter()
                        .filter(|t| !self.s.wildcards.contains(&t.2))
                        .collect::<Vec<_>>();
                    for (i, a) in tiles.iter().enumerate() {
                        for (j, b) in tiles.iter().enumerate().skip(i + 1) {
                            for c in &tiles[j + 1..] {
                                if self.rules.setup.exchange.is_some_and(|s| !s.same_suit)
                                    || (a.2.is_suited()
                                        && a.2.suit() == b.2.suit()
                                        && b.2.suit() == c.2.suit())
                                {
                                    legal.push(Action::Exchange([a.1, b.1, c.1]));
                                }
                            }
                        }
                    }
                }
                Opening::Missing => legal.extend(Suit::ALL.map(Action::ChooseMissingSuit)),
                Opening::Done => (),
            },
            Phase::Draw => {
                legal.push(Action::Draw);
                if self.can_flower_win(p) {
                    legal.push(Action::FlowerWin)
                }
            }
            Phase::Discard => self.turn_choices(p, legal),
            Phase::DiscardClaims | Phase::RobKong => self.response_choices(p, legal),
            Phase::Settlement => (),
        }
        if matches!(self.s.phase, Phase::Setup | Phase::Draw) {
            return;
        }
        // A declared restriction may disallow an otherwise valid combination.
        // The final self-draw-only circuit has no discard or call.
        let scored_win = legal.contains(&Action::Win);
        legal.retain(|a| {
            if matches!(a, Action::Arrange(_) | Action::Pass | Action::FlowerWin) {
                return true;
            }
            if !self.has_attempt(kind(a)) {
                return true;
            }
            match self.rule_ruling(p, a, true) {
                Ruling::Legal => return true,
                Ruling::Impossible(reason) if *a == Action::Win => e.blocked_win = Some(reason),
                Ruling::Punishable(plan) if *a == Action::Win => {
                    e.mistakes.push((Action::Win, plan))
                }
                Ruling::Impossible(_) | Ruling::Punishable(_) => (),
            }
            false
        });
        if self.s.phase == Phase::Discard {
            self.restrict_discards(p, legal);
            if legal
                .iter()
                .any(|a| matches!(a, Action::Kong(Kong::SpecialSingle(_))))
                && !legal.iter().any(|a| matches!(a, Action::Discard(_)))
            {
                return;
            }
        }
        if self.s.phase == Phase::Discard
            && !legal
                .iter()
                .any(|a| matches!(a, Action::Discard(_) | Action::ExposeFlower(_)))
        {
            legal.retain(|a| matches!(a, Action::Win | Action::FlowerWin));
            legal.push(Action::Pass);
            return;
        }
        let claim = self.s.phase != Phase::Discard;
        for a in [
            Action::Pong(None),
            Action::Chi(None),
            Action::Kong(Kong::Unspecified),
            Action::Win,
            Action::EndTurn,
        ] {
            if !self.supports(kind(&a))
                || legal.iter().any(|b| kind(b) == kind(&a))
                || (a == Action::Win && scored_win)
                || (a == Action::EndTurn && (claim || self.s.expired))
                || (self.s.phase == Phase::RobKong && a != Action::Win)
                || (self.s.phase == Phase::DiscardClaims
                    && a == Action::Win
                    && self.rules.actions.priority.forbid_ordinary_discard_win)
            {
                continue;
            }
            let plan = match self.rule_ruling(p, &a, false) {
                Ruling::Punishable(plan) => Some(plan),
                Ruling::Impossible(BlockReason::UnsupportedAction)
                    if a == Action::EndTurn && !self.has_attempt(ActionKind::EndTurn) =>
                {
                    self.expiry_plan(p)
                }
                Ruling::Impossible(_) | Ruling::Legal => None,
            };
            if let Some(plan) = plan {
                e.mistakes.push((a, plan));
            }
        }
    }
    fn restrict_discards(&self, p: SeatId, legal: &mut Vec<Action>) {
        let seat = self.seat(p);
        match self.rules.id.as_str() {
            "wuhan-hongzhong-gang"
            | "wuhan-hongzhong-facai-gang"
            | "wuhan-kaikoufan"
            | "wuhan-qipi-silai" => {
                // Only the wildcard kong is optional. Forced specials must
                // leave the physical hand before a discard or win.
                let forced = |a: &Action| {
                    matches!(a,Action::Kong(Kong::SpecialSingle(h))
                    if seat.hand.iter().any(|t|t.1==*h && self.forced_special(t.2)))
                };
                if legal.iter().any(forced) {
                    legal.retain(forced);
                }
            }
            "kawuxing-suizhou"
                if self.s.first_liang_dao.is_some()
                    && !seat
                        .restrictions
                        .declared
                        .contains(&DeclarationKind::LiangDao) =>
            {
                let hand = seat.hand.iter().map(|t| t.2).collect::<Vec<_>>();
                if shanten_with_wildcards(&self.rules, &hand, &seat.melds, None, &self.s.wildcards)
                    <= 0
                {
                    return;
                }
                let waits = self
                    .s
                    .seats
                    .iter()
                    .filter(|other| {
                        other
                            .restrictions
                            .declared
                            .contains(&DeclarationKind::LiangDao)
                    })
                    .flat_map(|other| self.waits(other.seat, other.drawn))
                    .collect::<BTreeSet<_>>();
                let safe = |h| seat.hand.iter().any(|t| t.1 == h && !waits.contains(&t.2));
                if legal
                    .iter()
                    .any(|a| matches!(a, Action::Discard(h) if safe(*h)))
                {
                    legal.retain(|a| !matches!(a, Action::Discard(h) if !safe(*h)));
                }
            }
            _ => {}
        }
    }
    pub(crate) fn waits(&self, p: SeatId, skip: Option<SeatTileId>) -> Vec<TileKind> {
        let seat = self.seat(p);
        let tiles = seat
            .hand
            .iter()
            .filter(|t| Some(t.1) != skip)
            .map(|t| t.2)
            .collect::<Vec<_>>();
        self.shape_waits(p, &tiles, &seat.melds)
    }
    fn shape_waits(&self, p: SeatId, tiles: &[TileKind], melds: &[Meld]) -> Vec<TileKind> {
        let missing = self.seat(p).restrictions.missing_suit;
        if shanten_with_wildcards(&self.rules, tiles, melds, missing, &self.s.wildcards) > 0 {
            return vec![];
        }
        winning_tiles_with_wildcards(
            &self.rules,
            tiles,
            melds,
            &self.flowers(p),
            missing,
            None,
            &self.s.wildcards,
        )
    }

    fn declaration_ready(
        &self,
        p: SeatId,
        kind: DeclarationKind,
        concealed: Vec<TileKind>,
        melds: &[Meld],
    ) -> bool {
        let waits = self.shape_waits(p, &concealed, melds);
        if self.rules.id.as_str() != "harbin" {
            return !waits.is_empty();
        }
        // A ready declaration needs a natural scoring wait before the treasure is revealed.
        if concealed.len() <= 1 || waits.is_empty() {
            return false;
        }
        let mut context = self.context(p);
        context.declared.push(kind);
        let mut input = WinInput {
            hand: CompletedHand {
                concealed,
                winning_tile: waits[0],
                melds: melds.to_vec(),
                flowers: self.flowers(p),
                animals: vec![],
            },
            source: WinSource::SelfDraw {
                draw: EventId(0),
                cause: DrawCause::Ordinary,
            },
            context,
        };
        waits.into_iter().any(|tile| {
            input.hand.winning_tile = tile;
            quote_with_marker(&self.rules, &input, None).is_ok()
        })
    }
    pub(crate) fn refresh_furiten(&mut self, p: SeatId) {
        if self.rules.actions.priority.furiten_blocks_discard_win {
            let waits = self.waits(p, None);
            let blocked = self
                .seat(p)
                .discards
                .iter()
                .any(|d| waits.iter().any(|k| k.base_kind() == d.tile.base_kind()));
            self.seat_mut(p).restrictions.in_furiten = blocked;
        }
    }
    fn must_replace_bonus(&self, p: SeatId) -> bool {
        self.seat(p)
            .hand
            .iter()
            .any(|t| self.bonus(t.2).is_some_and(|b| b.auto_replace))
    }
    fn can_self_draw_win(&self, p: SeatId) -> bool {
        self.s.phase == Phase::Discard
            && self.supports(ActionKind::Win)
            && !self.must_replace_bonus(p)
            && self
                .win_input(p, false)
                .is_some_and(|input| self.score(&input).is_ok())
    }
    fn discard_declarations(&self, p: SeatId, h: SeatTileId, out: &mut Vec<Action>) {
        let seat = self.seat(p);
        for d in &self.rules.actions.declarations {
            if d.requires_closed && !is_closed_hand(&seat.melds)
                || d.kind == DeclarationKind::ChiTing && self.s.after_call != Some(MeldKind::Chi)
                || d.kind == DeclarationKind::PongTing && self.s.after_call != Some(MeldKind::Pong)
            {
                continue;
            }
            if d.requires_ready {
                let rest = seat.hand.iter().filter(|t| t.1 != h).map(|t| t.2).collect();
                if !self.declaration_ready(p, d.kind, rest, &seat.melds) {
                    continue;
                }
            }
            if d.kind == DeclarationKind::Riichi {
                out.push(Action::Riichi(h));
            } else {
                let exposed_tiles = if d.exposes_hand {
                    seat.hand.iter().filter(|t| t.1 != h).map(|t| t.1).collect()
                } else {
                    vec![]
                };
                out.push(Action::Declare(Declaration {
                    kind: d.kind,
                    discard: Some(h),
                    exposed_tiles,
                }));
            }
        }
    }

    fn turn_choices(&self, p: SeatId, out: &mut Vec<Action>) {
        let seat = self.seat(p);
        let r = &seat.restrictions;
        let missing = r
            .missing_suit
            .filter(|s| seat.hand.iter().any(|t| t.2.suit() == Some(*s)));
        let replacement = self.can_replace(p);
        let mandatory = self.must_replace_bonus(p);
        for &(_, h, k) in &seat.hand {
            if let Some(b) = self.bonus(k) {
                if b.auto_replace {
                    if replacement || !self.s.wall.procedure().allow_discard_unreplaced_flower {
                        out.push(Action::ExposeFlower(h));
                    }
                    if b.allow_discard || self.s.wall.procedure().allow_discard_unreplaced_flower {
                        out.push(Action::Discard(h));
                    }
                } else if !mandatory && replacement && (!r.riichi_locked || seat.drawn == Some(h)) {
                    out.push(Action::ExtractBonus(h));
                }
            }
        }
        if self.can_flower_win(p) {
            out.push(Action::FlowerWin);
        }
        if self.can_self_draw_win(p) {
            out.push(Action::Win);
        }
        if !mandatory {
            let mut seen = BTreeSet::new();
            for &(_, h, k) in &seat.hand {
                if (!r.riichi_locked || seat.drawn == Some(h))
                    && (missing.is_none() || k.suit() == missing)
                    && !r.post_chi_forbidden.is_some_and(|face| {
                        face.base_kind() == k.base_kind()
                            || self.s.after_call == Some(MeldKind::Chi)
                                && seat.melds.last().is_some_and(|m| {
                                    swap_end(face, [m.tiles[0], m.tiles[1]]) == Some(k.base_kind())
                                })
                    })
                {
                    out.push(Action::Discard(h));
                    if r.declared.is_empty() {
                        self.discard_declarations(p, h, out);
                    }
                }
                if !replacement || self.s.after_call.is_some() {
                    continue;
                }
                if !r.riichi_locked
                    && self.supports(ActionKind::SpecialKong)
                    && self.rule_ruling(p, &Action::Kong(Kong::SpecialSingle(h)), true)
                        == Ruling::Legal
                {
                    out.push(Action::Kong(Kong::SpecialSingle(h)));
                }
                if !self.supports(ActionKind::Kong) || !self.callable(p, k) {
                    continue;
                }
                for m in &seat.melds {
                    if !r.riichi_locked
                        && m.kind == MeldKind::Pong
                        && !m.tiles.iter().any(|v| v.is_joker())
                        && m.tiles[0].base_kind() == k.base_kind()
                    {
                        out.push(Action::Kong(Kong::Added(m.id, h)));
                    }
                }
                if seen.insert(k.base_kind()) {
                    let hs = seat
                        .hand
                        .iter()
                        .filter(|t| t.2.base_kind() == k.base_kind())
                        .map(|t| t.1)
                        .collect::<Vec<_>>();
                    if let Ok(four) = hs.try_into() {
                        if !r.riichi_locked || self.locked_kong(p, four, k) {
                            out.push(Action::Kong(Kong::Concealed(four)));
                        }
                    }
                }
            }
        }
        if r.arrange_edits_remaining != Some(0) && self.sorting.get(p) != Some(&SortPlan::Automatic)
        {
            out.extend(seat.layout.edits().into_iter().map(Action::Arrange));
        }
    }
    fn locked_kong(&self, p: SeatId, hs: [SeatTileId; 4], k: TileKind) -> bool {
        let seat = self.seat(p);
        let decl = &seat.restrictions.declared;
        let riichi = decl.contains(&DeclarationKind::Riichi);
        if (!riichi
            && !decl.contains(&DeclarationKind::LiangDao)
            && !(decl.contains(&DeclarationKind::BaoTing) && self.rules.id.as_str() == "shenyang"))
            || !seat.drawn.is_some_and(|h| hs.contains(&h))
        {
            return false;
        }
        let before = self.waits(p, seat.drawn);
        if before.is_empty() {
            return false;
        }
        let flowers = self.flowers(p);
        let hand = seat
            .hand
            .iter()
            .filter(|t| Some(t.1) != seat.drawn)
            .map(|t| t.2)
            .collect::<Vec<_>>();
        if riichi
            && before.iter().any(|&wait| {
                find_decompositions_with_wildcards(
                    &self.rules,
                    &hand,
                    wait,
                    &seat.melds,
                    &flowers,
                    &self.s.wildcards,
                )
                .iter()
                .any(|d| !d.sets.contains(&SetGroup::Triplet(k.base_kind())))
            })
        {
            return false;
        }
        let rest = seat
            .hand
            .iter()
            .filter(|t| !hs.contains(&t.1))
            .map(|t| t.2)
            .collect::<Vec<_>>();
        let mut melds = seat.melds.clone();
        melds.push(Meld {
            id: MeldId(self.s.next_meld),
            kind: MeldKind::ConcealedKong,
            tiles: seat
                .hand
                .iter()
                .filter(|t| hs.contains(&t.1))
                .map(|t| t.2)
                .collect(),
            claimed_tile: None,
            from: None,
            concealed: true,
        });
        before
            == winning_tiles_with_wildcards(
                &self.rules,
                &rest,
                &melds,
                &flowers,
                seat.restrictions.missing_suit,
                None,
                &self.s.wildcards,
            )
    }
    fn callable(&self, p: SeatId, k: TileKind) -> bool {
        (self.rules.id.as_str() == "nanchang" || !self.s.wildcards.contains(&k))
            && !self.bonus(k).is_some_and(|b| b.auto_replace)
            && self
                .seat(p)
                .restrictions
                .missing_suit
                .is_none_or(|s| k.suit() != Some(s))
    }
    fn response_choices(&self, p: SeatId, out: &mut Vec<Action>) {
        let Some(o) = self.s.window.offer else {
            return;
        };
        let seat = self.seat(p);
        let r = &seat.restrictions;
        if self.supports(ActionKind::Win)
            && !r.in_furiten
            && self
                .win_input(p, false)
                .and_then(|i| self.score(&i).ok())
                .is_some_and(|s| {
                    !r.missed_win_pass
                        || self.s.passed_win.contains_key(p)
                        || self
                            .s
                            .missed_value
                            .get(p)
                            .is_some_and(|v| s.native_gain > *v)
                })
        {
            out.push(Action::Win);
        }
        out.push(Action::Pass);
        if self.s.phase == Phase::RobKong
            || self.remaining() == 0
            || r.riichi_locked
            || !self.callable(p, o.kind)
        {
            return;
        }
        let same = seat
            .hand
            .iter()
            .filter(|t| t.2.base_kind() == o.kind.base_kind())
            .map(|t| t.1)
            .collect::<Vec<_>>();
        if self.supports(ActionKind::Kong) && same.len() == 3 && self.can_replace(p) {
            out.push(Action::Kong(Kong::Open([same[0], same[1], same[2]])));
        }
        let pong = self.supports(ActionKind::Pong)
            && !(self.rules.setup.require_missing_suit
                && self
                    .s
                    .passed_pong
                    .get(p)
                    .is_some_and(|v| v.contains(&o.kind.base_kind())));
        let ting = self
            .rules
            .actions
            .declarations
            .iter()
            .any(|d| matches!(d.kind, DeclarationKind::ChiTing | DeclarationKind::PongTing));
        let chi = self.supports(ActionKind::Chi) && self.ordered(o.from).first() == Some(&p);
        if !pong && !chi && !ting {
            return;
        }
        let mut seen = BTreeSet::new();
        for (i, a) in seat.hand.iter().enumerate() {
            for b in &seat.hand[i + 1..] {
                let fly = |k| {
                    self.rules.setup.tile_inventory == TileInventorySpec::Malaysian3p84
                        && k == TileKind::Joker(JokerSlot::General)
                };
                if ![a.2, b.2].iter().all(|&k| self.callable(p, k) || fly(k)) {
                    continue;
                }
                let mut pair = [a.2, b.2];
                pair.sort();
                if !seen.insert(pair) {
                    continue;
                }
                let handles = [a.1, b.1];
                let can_discard = |meld| {
                    !self.rules.actions.priority.post_chi_same_tile_forbidden
                        || seat.hand.iter().any(|t| {
                            !handles.contains(&t.1)
                                && t.2.base_kind() != o.kind.base_kind()
                                && (meld != MeldKind::Chi
                                    || swap_end(o.kind, pair) != Some(t.2.base_kind()))
                        })
                };
                let fly_run = pair.iter().filter(|&&k| fly(k)).count() == 1
                    && pair.iter().any(|&k| {
                        k.suit() == Some(Suit::Tong)
                            && o.kind.suit() == Some(Suit::Tong)
                            && k.rank()
                                .zip(o.kind.rank())
                                .is_some_and(|(a_rank, offered_rank)| {
                                    matches!(a_rank.abs_diff(offered_rank), 1 | 2)
                                })
                    });
                let (meld, kind) = if pong
                    && can_discard(MeldKind::Pong)
                    && pair
                        .iter()
                        .all(|k| fly(*k) || k.base_kind() == o.kind.base_kind())
                {
                    out.push(Action::Pong(Some(handles)));
                    (MeldKind::Pong, DeclarationKind::PongTing)
                } else if self.supports(ActionKind::Chi)
                    && can_discard(MeldKind::Chi)
                    && (fly_run || is_valid_meld_chi(&[a.2, b.2, o.kind]))
                {
                    if chi {
                        out.push(Action::Chi(Some(handles)));
                    }
                    (MeldKind::Chi, DeclarationKind::ChiTing)
                } else {
                    continue;
                };
                if !ting
                    || self.declaration(kind).is_err()
                    || !r.declared.is_empty()
                    || seat.hand.len() <= 4
                {
                    continue;
                }
                let mut melds = seat.melds.clone();
                melds.push(Meld {
                    id: MeldId(self.s.next_meld),
                    kind: meld,
                    tiles: vec![a.2, b.2, o.kind],
                    claimed_tile: Some(o.kind),
                    from: Some(o.from),
                    concealed: false,
                });
                for &(_, discard, tile) in &seat.hand {
                    if handles.contains(&discard)
                        || meld == MeldKind::Chi
                            && self.rules.actions.priority.post_chi_same_tile_forbidden
                            && tile.base_kind() == o.kind.base_kind()
                    {
                        continue;
                    }
                    let rest = seat
                        .hand
                        .iter()
                        .filter(|t| !handles.contains(&t.1) && t.1 != discard)
                        .map(|t| t.2)
                        .collect::<Vec<_>>();
                    if self.declaration_ready(p, kind, rest, &melds) {
                        out.push(Action::Declare(Declaration {
                            kind,
                            discard: Some(discard),
                            exposed_tiles: handles.to_vec(),
                        }));
                    }
                }
            }
        }
    }
}

/// The other face that completes the same two retained run members.
fn swap_end(offered: TileKind, pair: [TileKind; 2]) -> Option<TileKind> {
    let suit = offered.suit()?;
    let rank = offered.rank()?;
    let a = pair[0].rank()?;
    let b = pair[1].rank()?;
    if a.abs_diff(b) != 1 {
        return None;
    }
    let other = if rank < a.min(b) {
        rank + 3
    } else {
        rank.checked_sub(3)?
    };
    (1..=9)
        .contains(&other)
        .then(|| TileKind::suited(suit, other))
}
