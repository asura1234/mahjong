//! Build the alternatives once, from the acting seat and public offer. The
//! frozen alternatives are also the authority when an attempt is submitted.
use crate::{
    arrangement,
    claims::Entry,
    game::{Game, Opening, ResultOf},
};
use mahjong_rules_core::{
    classify_attempt, find_decompositions, is_closed_hand, is_valid_meld_chi, score_win, shanten,
    winning_tiles, SetGroup,
};
use mahjong_types::*;
use std::collections::BTreeSet;

fn kind(a: &Action) -> ActionKind {
    match a {
        Action::Draw => ActionKind::Draw,
        Action::Discard(_) => ActionKind::Discard,
        Action::Pong(_) => ActionKind::Pong,
        Action::Chi(_) => ActionKind::Chi,
        Action::Kong(Kong::SpecialSingle(_)) => ActionKind::SpecialKong,
        Action::Kong(_) => ActionKind::Kong,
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
    fn rule_ruling(&self, p: SeatId, a: &Action, valid: bool) -> Ruling {
        use Fact::*;
        let seat = self.seat(p);
        let r = &seat.restrictions;
        let selected = match a {
            Action::Discard(h)
            | Action::Kong(Kong::SpecialSingle(h))
            | Action::ExposeFlower(h)
            | Action::ExtractBonus(h)
            | Action::Riichi(h) => seat.hand.iter().find(|t| t.1 == *h).map(|t| t.2),
            _ => self.s.window.offer.map(|o| o.kind),
        };
        let wild = || {
            seat.hand
                .iter()
                .filter(|t| self.s.wildcards.contains(&t.2))
                .count() as u8
        };
        let phase = self.s.phase;
        let eval = |f: &Fact| match f {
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
            FlowerCountGte(n) => self.s.bonuses[p.index()].len() >= *n as usize,
            WildcardCountEq(n) => wild() == *n,
            WildcardCountGte(n) => wild() >= *n,
            IsReady
            | CanSelfDrawWin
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
            Custom { name, .. } => match name.as_str() {
                "si_xi" => self.opening_types(p)[0],
                "ban_ban_hu" => self.opening_types(p)[1],
                "que_yi_se" => self.opening_types(p)[2],
                "liu_liu_shun" => self.opening_types(p)[3],
                "selected_hong_zhong" => selected == Some(TileKind::Dragon(Dragon::Red)),
                "selected_fa_cai" => selected == Some(TileKind::Dragon(Dragon::Green)),
                "selected_pi" | "selected_pi_zi" => self.s.markers.iter().any(|t| {
                    Some(t.1) == selected
                        || selected.is_some() && crate::game::wuhan_neighbor(t.1, false) == selected
                }),
                "can_qiang_jin" => self
                    .gold_win_input(p)
                    .is_some_and(|input| score_win(&self.rules, &input).is_ok()),
                "tile_is_jin" | "selected_lai_zi" | "selected_wildcard" => {
                    selected.is_some_and(|t| self.s.wildcards.contains(&t))
                }
                "selected_north" | "holds_north" | "can_extract_north" => {
                    selected == Some(TileKind::Wind(Wind::North))
                }
                _ => false,
            },
            _ => false,
        };
        classify_attempt(&self.rules, kind(a), eval)
    }
    fn plan(&self, p: SeatId, a: &Action, claim: bool) -> ViolationPlan {
        let code = match a {
            Action::Win => "false_win",
            Action::Chi(_) => "wrong_chi",
            Action::Kong(_) => "wrong_kong",
            Action::Pong(_) => "wrong_pong",
            _ => "missed_discard",
        };
        let mut plan = match self.rule_ruling(p, a, false) {
            Ruling::Punishable(plan) => plan,
            _ => self
                .rules
                .rules
                .iter()
                .flat_map(|r| &r.clauses)
                .find_map(|c| match &c.effect {
                    Effect::Punish(v)
                        if c.hook == Hook::Attempt(kind(a))
                            || a == &Action::EndTurn && c.hook == Hook::ObligationExpired =>
                    {
                        Some(v.clone())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| ViolationPlan {
                    rule: "practice".into(),
                    code: code.into(),
                    penalty: Penalty {
                        payer: Payer::Actor,
                        recipients: Recipients::OtherStartingSeats,
                        amount: AmountFormula::TotalBeans(ExactRatio::from_int(600)),
                        timing: PaymentTiming::Now,
                    },
                    recovery: Recovery::RetrySameObligation,
                }),
        };
        if plan.recovery != Recovery::EndHand {
            plan.recovery = if claim {
                Recovery::ForfeitClaim
            } else {
                Recovery::RetrySameObligation
            };
            plan.penalty.timing = if claim {
                PaymentTiming::AtResolution
            } else {
                PaymentTiming::Now
            };
        }
        plan
    }
    pub(crate) fn enumerate(&self, e: &mut Entry) {
        let p = e.key.seat;
        let seat = self.seat(p);
        let legal = &mut e.legal;
        match self.s.phase {
            Phase::Setup => match self.s.opening {
                Opening::Bonus => {
                    if self.rule_ruling(p, &Action::OpeningWin, true) == Ruling::Legal {
                        legal.push(Action::OpeningWin);
                    }
                    legal.push(Action::Pass);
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
            Phase::Draw => legal.push(Action::Draw),
            Phase::Discard => self.turn_choices(p, legal),
            Phase::DiscardClaims | Phase::RobKong => self.response_choices(p, legal),
            Phase::Settlement => (),
        }
        if matches!(self.s.phase, Phase::Setup | Phase::Draw) {
            return;
        }
        // A declared restriction may disallow an otherwise valid combination.
        // The final self-draw-only circuit has no discard or call.
        legal.retain(|a| {
            if matches!(a, Action::Arrange(_) | Action::Pass | Action::FlowerWin) {
                return true;
            }
            let has_hook = self
                .rules
                .rules
                .iter()
                .flat_map(|r| &r.clauses)
                .any(|c| c.hook == Hook::Attempt(kind(a)));
            !has_hook || self.rule_ruling(p, a, true) == Ruling::Legal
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
                || (a == Action::EndTurn && (claim || self.s.expired))
                || (self.s.phase == Phase::RobKong && a != Action::Win)
                || (self.s.phase == Phase::DiscardClaims
                    && a == Action::Win
                    && self.rules.actions.priority.forbid_ordinary_discard_win)
                || (!claim
                    && matches!(a, Action::Chi(_) | Action::Kong(_))
                    && !matches!(self.rule_ruling(p, &a, false), Ruling::Punishable(_)))
            {
                continue;
            }
            e.mistakes.push((a.clone(), self.plan(p, &a, claim)));
        }
    }
    fn restrict_discards(&self, p: SeatId, legal: &mut Vec<Action>) {
        let seat = self.seat(p);
        match self.rules.id.as_str() {
            "wuhan-hongzhong-gang"
            | "wuhan-hongzhong-facai-gang"
            | "wuhan-kaikoufan"
            | "wuhan-qipi-silai" => {
                // Only 开口翻 offers an optional 赖杠. All other selected
                // special tiles must be cleared before a discard or win.
                let forced = |a: &Action| {
                    matches!(a, Action::Kong(Kong::SpecialSingle(h))
                    if self.rules.id.as_str() != "wuhan-kaikoufan"
                    || seat.hand.iter().any(|t| t.1 == *h && t.2 == TileKind::Dragon(Dragon::Red)))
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
                if shanten(&self.rules, &hand, &seat.melds, None) <= 0 {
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
        if shanten(
            &self.rules,
            &tiles,
            &seat.melds,
            seat.restrictions.missing_suit,
        ) > 0
        {
            return vec![];
        }
        winning_tiles(
            &self.rules,
            &tiles,
            &seat.melds,
            &self.flowers(p),
            seat.restrictions.missing_suit,
            None,
        )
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
    fn turn_choices(&self, p: SeatId, out: &mut Vec<Action>) {
        let seat = self.seat(p);
        let r = &seat.restrictions;
        let missing = r
            .missing_suit
            .filter(|s| seat.hand.iter().any(|t| t.2.suit() == Some(*s)));
        let replacement = self.can_replace(p);
        let mut mandatory = false;
        for &(_, h, k) in &seat.hand {
            if let Some(b) = self.bonus(k) {
                if b.auto_replace {
                    mandatory = true;
                    if replacement || !self.s.wall.procedure().allow_discard_unreplaced_flower {
                        out.push(Action::ExposeFlower(h));
                    }
                    if b.allow_discard || self.s.wall.procedure().allow_discard_unreplaced_flower {
                        out.push(Action::Discard(h));
                    }
                } else if replacement && (!r.riichi_locked || seat.drawn == Some(h)) {
                    out.push(Action::ExtractBonus(h));
                }
            }
        }
        if self.rules.winning.allow_flower_win
            && self
                .win_input(p, true)
                .is_some_and(|i| score_win(&self.rules, &i).is_ok())
        {
            out.push(Action::FlowerWin);
        }
        if !mandatory {
            if self.supports(ActionKind::Win)
                && self
                    .win_input(p, false)
                    .is_some_and(|i| score_win(&self.rules, &i).is_ok())
            {
                out.push(Action::Win);
            }
            let mut seen = BTreeSet::new();
            for &(_, h, k) in &seat.hand {
                if (!r.riichi_locked || seat.drawn == Some(h))
                    && (missing.is_none() || k.suit() == missing)
                    && r.post_chi_forbidden.map(TileKind::base_kind) != Some(k.base_kind())
                {
                    out.push(Action::Discard(h));
                    if r.declared.is_empty() {
                        let mut ready = None;
                        for d in &self.rules.actions.declarations {
                            if d.requires_closed && !is_closed_hand(&seat.melds)
                                || d.kind == DeclarationKind::ChiTing
                                    && self.s.after_call != Some(MeldKind::Chi)
                                || d.kind == DeclarationKind::PongTing
                                    && self.s.after_call != Some(MeldKind::Pong)
                                || d.requires_ready
                                    && !*ready
                                        .get_or_insert_with(|| !self.waits(p, Some(h)).is_empty())
                            {
                                continue;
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
        if (!riichi && !decl.contains(&DeclarationKind::LiangDao))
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
                find_decompositions(&self.rules, &hand, wait, &seat.melds, &flowers)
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
            == winning_tiles(
                &self.rules,
                &rest,
                &melds,
                &flowers,
                seat.restrictions.missing_suit,
                None,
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
        let o = self.s.window.offer.unwrap();
        let seat = self.seat(p);
        let r = &seat.restrictions;
        if self.supports(ActionKind::Win)
            && !r.in_furiten
            && self
                .win_input(p, false)
                .and_then(|i| score_win(&self.rules, &i).ok())
                .is_some_and(|s| {
                    !r.missed_win_pass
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
            && !self
                .s
                .passed_pong
                .get(p)
                .is_some_and(|v| v.contains(&o.kind.base_kind()));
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
                if !self.callable(p, a.2) || !self.callable(p, b.2) {
                    continue;
                }
                let mut pair = [a.2, b.2];
                pair.sort();
                if !seen.insert(pair) {
                    continue;
                }
                let handles = [a.1, b.1];
                let (meld, kind) = if pong
                    && pair.iter().all(|k| k.base_kind() == o.kind.base_kind())
                {
                    out.push(Action::Pong(Some(handles)));
                    (MeldKind::Pong, DeclarationKind::PongTing)
                } else if self.supports(ActionKind::Chi) && is_valid_meld_chi(&[a.2, b.2, o.kind]) {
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
                    if !winning_tiles(
                        &self.rules,
                        &rest,
                        &melds,
                        &self.flowers(p),
                        r.missing_suit,
                        None,
                    )
                    .is_empty()
                    {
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
