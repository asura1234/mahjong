//! Hand-only shallow tree search bot (`TreeSearchBot`, 初学者 & Stage-2 baseline).
//!
//! Strictly obeys the information boundary in `docs/engineering/tree-search-bot.md`:
//! operates exclusively on [`TreeSearchInput`] (own hand, own melds, own restrictions,
//! minimal `SeatScoringContext`, and resolved ruleset) with zero river/opponent history.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use mahjong_rules_core::{expand_inventory, is_valid_meld_chi, score_win, shanten_with_wildcards};
use mahjong_types::{
    Action, CompletedHand, DeclarationKind, DrawCause, EventId, ExactRatio, Kong, KongCandidate,
    Meld, MeldId, MeldKind, ResolvedRuleset, ScoringContext, SeatTileId, Suit, TileCounts,
    TileKind, TileRef, TreeSearchInput, WinSource,
};
use serde::{Deserialize, Serialize};

use crate::{Bot, BotError};

/// Configuration for [`TreeSearchBot`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreeSearchConfig {
    pub algorithm_version: String,
    pub max_depth: u8,
    pub node_budget: usize,
}

impl Default for TreeSearchConfig {
    fn default() -> Self {
        Self {
            algorithm_version: "tree-search-v1".to_owned(),
            max_depth: 2,
            node_budget: 256,
        }
    }
}

/// Evaluation result for a single legal root action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchEval {
    pub action: Action,
    pub win_prob: ExactRatio,
    pub expected_shanten_x100: i64,
    pub improving_copies: u32,
    pub waits: Vec<TileKind>,
}

/// Hand-only shallow tree search bot (初学者 & Stage-2 baseline).
#[derive(Debug, Clone)]
pub struct TreeSearchBot {
    ruleset: ResolvedRuleset,
    config: TreeSearchConfig,
    base_inventory: TileCounts,
    playable_kinds: Vec<TileKind>,
}

// Synthetic inputs may exceed the widths used for search counts and meld IDs.
// Preserve the low bits before comparing counts or building a candidate.
fn hand_count(len: usize) -> u32 {
    let [a, b, c, d, ..] = len.to_le_bytes();
    u32::from_le_bytes([a, b, c, d])
}

fn next_meld_id(melds: &[Meld]) -> MeldId {
    let [lo, hi, ..] = melds.len().to_le_bytes();
    MeldId(u16::from_le_bytes([lo, hi]))
}

impl TreeSearchBot {
    pub fn new(ruleset: ResolvedRuleset) -> Self {
        Self::with_config(ruleset, TreeSearchConfig::default())
    }

    pub fn with_config(ruleset: ResolvedRuleset, config: TreeSearchConfig) -> Self {
        let mut base_inventory = TileCounts::new();
        for (_, kind) in expand_inventory(&ruleset.setup.tile_inventory) {
            base_inventory.add(kind, 1);
        }
        let playable_kinds: Vec<TileKind> = base_inventory
            .iter()
            .filter_map(|(kind, copies)| (copies > 0).then_some(kind))
            .collect();
        Self {
            ruleset,
            config,
            base_inventory,
            playable_kinds,
        }
    }

    #[cfg(test)]
    pub(crate) fn ruleset(&self) -> &ResolvedRuleset {
        &self.ruleset
    }

    pub fn config(&self) -> &TreeSearchConfig {
        &self.config
    }

    /// Evaluate and rank legal actions in `input` using exact rational arithmetic.
    ///
    /// Returns a single evaluation for an immediate legal win (including `WinKongCandidate`)
    /// or when only one legal action exists.
    pub fn evaluate_actions(&self, input: &TreeSearchInput) -> Result<Vec<SearchEval>, BotError> {
        if input.legal.is_empty() {
            return Err(BotError::NoLegalAction);
        }

        // Immediately accept any legal win action.
        for win_action in [
            Action::Win,
            Action::FlowerWin,
            Action::OpeningWin,
            Action::WinKongCandidate(KongCandidate::First),
            Action::WinKongCandidate(KongCandidate::Second),
        ] {
            if input.legal.contains(&win_action) {
                return Ok(vec![SearchEval {
                    action: win_action,
                    win_prob: ExactRatio::ONE,
                    expected_shanten_x100: -100,
                    improving_copies: 0,
                    waits: Vec::new(),
                }]);
            }
        }

        // Single legal action: skip search.
        if input.legal.len() == 1 {
            return Ok(vec![SearchEval {
                action: input.legal[0].clone(),
                win_prob: ExactRatio::ZERO,
                expected_shanten_x100: 0,
                improving_copies: 0,
                waits: Vec::new(),
            }]);
        }

        let handle_map: BTreeMap<SeatTileId, TileKind> =
            input.hand.iter().map(|t| (t.handle, t.kind)).collect();
        let hand_kinds: Vec<TileKind> = input.hand.iter().map(|t| t.kind).collect();

        // Setup actions: ChooseMissingSuit (定缺) and Exchange (换三张).
        if input
            .legal
            .iter()
            .all(|a| matches!(a, Action::ChooseMissingSuit(_)))
        {
            let mut evals: Vec<SearchEval> = input
                .legal
                .iter()
                .filter_map(|action| {
                    let Action::ChooseMissingSuit(suit) = *action else {
                        return None;
                    };
                    Some(self.eval_choose_missing_suit(
                        &hand_kinds,
                        &input.melds,
                        suit,
                        &input.scoring_context.wildcards,
                    ))
                })
                .collect();
            evals.sort_by(|a, b| compare_evals(a, b, &handle_map));
            return Ok(evals);
        }

        if input.legal.iter().all(|a| matches!(a, Action::Exchange(_))) {
            let mut evals: Vec<SearchEval> = input
                .legal
                .iter()
                .filter_map(|action| {
                    let Action::Exchange(handles) = *action else {
                        return None;
                    };
                    Some(self.eval_exchange(input, handles))
                })
                .collect();
            evals.sort_by(|a, b| compare_evals(a, b, &handle_map));
            return Ok(evals);
        }

        // Build imagined pool from ruleset inventory, subtracting own hand, own melds,
        // and the offered tile once (on both claim and pass branches).
        let base_pool = self.build_imagined_pool(input);

        // Collapse interchangeable copies only when their exact TileKind (including red flag) matches.
        let mut cache: BTreeMap<ActionKey, SearchEval> = BTreeMap::new();
        let mut root_states: Vec<(Action, ActionKey, Option<PostActionState>)> = Vec::new();
        let mut evals: Vec<SearchEval> = Vec::with_capacity(input.legal.len());

        for action in &input.legal {
            let key = action_equivalence_key(action, &handle_map);
            if let Some(cached) = cache.get(&key) {
                let mut cloned = cached.clone();
                cloned.action = action.clone();
                evals.push(cloned);
                continue;
            }

            let state = self.apply_root_action(input, action, &handle_map, &base_pool);
            let eval = match &state {
                Some(st) => self.eval_depth_one(input, action, st),
                None => SearchEval {
                    action: action.clone(),
                    win_prob: ExactRatio::ZERO,
                    expected_shanten_x100: 9900,
                    improving_copies: 0,
                    waits: Vec::new(),
                },
            };
            cache.insert(key.clone(), eval.clone());
            root_states.push((action.clone(), key, state));
            evals.push(eval);
        }

        // Depth 2: only attempt if max_depth >= 2, at least one root is within 1 shanten
        // of winning (promising candidate), AND we can complete the entire depth across all
        // distinct root choices within node_budget.
        if self.config.max_depth >= 2 && self.config.node_budget > 0 {
            let distinct_roots = root_states.len();
            let distinct_draws = base_pool.as_map().len();
            let estimated_nodes = distinct_roots.saturating_mul(distinct_draws);
            let has_promising_root = evals.iter().any(|e| e.expected_shanten_x100 <= 100);
            if has_promising_root
                && distinct_roots > 0
                && distinct_draws > 0
                && estimated_nodes <= self.config.node_budget
            {
                if let Some(depth2_cache) = self.try_eval_depth_two(input, &root_states) {
                    for ev in &mut evals {
                        let key = action_equivalence_key(&ev.action, &handle_map);
                        if let Some(d2) = depth2_cache.get(&key) {
                            ev.win_prob = d2.win_prob;
                            ev.expected_shanten_x100 = d2.expected_shanten_x100;
                        }
                    }
                }
            }
        }

        evals.sort_by(|a, b| compare_evals(a, b, &handle_map));
        Ok(evals)
    }

    fn build_imagined_pool(&self, input: &TreeSearchInput) -> TileCounts {
        let mut pool = self.base_inventory.clone();
        for t in &input.hand {
            pool.remove(t.kind, 1);
        }
        for m in &input.melds {
            for &t in &m.tiles {
                pool.remove(t, 1);
            }
        }
        for &f in &input.scoring_context.flowers {
            pool.remove(f, 1);
        }
        if let Some(offered) = input.offered {
            if let Some(kind) = offered.kind {
                pool.remove(kind, 1);
            }
        }
        pool
    }

    fn declarations_lock_hand(&self, declared: &[DeclarationKind]) -> bool {
        declared.iter().any(|kind| {
            self.ruleset
                .actions
                .declarations
                .iter()
                .any(|cfg| cfg.kind == *kind && cfg.locks_hand)
        })
    }

    fn eval_choose_missing_suit(
        &self,
        hand_kinds: &[TileKind],
        melds: &[Meld],
        suit: Suit,
        wildcards: &[TileKind],
    ) -> SearchEval {
        let s = shanten_with_wildcards(&self.ruleset, hand_kinds, melds, Some(suit), wildcards);
        let suit_count = hand_kinds.iter().filter(|t| t.suit() == Some(suit)).count();
        let retained_non_missing =
            hand_count(hand_kinds.len()).saturating_sub(hand_count(suit_count));
        SearchEval {
            action: Action::ChooseMissingSuit(suit),
            win_prob: ExactRatio::ZERO,
            expected_shanten_x100: i64::from(s) * 100,
            improving_copies: retained_non_missing,
            waits: Vec::new(),
        }
    }

    fn eval_exchange(&self, input: &TreeSearchInput, handles: [SeatTileId; 3]) -> SearchEval {
        let remove_set: BTreeSet<SeatTileId> = handles.into_iter().collect();
        let remaining: Vec<TileKind> = input
            .hand
            .iter()
            .filter(|t| !remove_set.contains(&t.handle))
            .map(|t| t.kind)
            .collect();
        let s = shanten_with_wildcards(
            &self.ruleset,
            &remaining,
            &input.melds,
            input.own.missing_suit,
            &input.scoring_context.wildcards,
        );
        let connectivity = count_hand_connectivity(&remaining);
        SearchEval {
            action: Action::Exchange(handles),
            win_prob: ExactRatio::ZERO,
            expected_shanten_x100: i64::from(s) * 100,
            improving_copies: connectivity,
            waits: Vec::new(),
        }
    }

    fn apply_kong(
        input: &TreeSearchInput,
        kong: &Kong,
        hand: &mut Vec<TileRef>,
        melds: &mut Vec<Meld>,
    ) -> Option<()> {
        match *kong {
            Kong::Open(tri) => {
                let offered_kind = input.offered.and_then(|o| o.kind)?;
                let mut tiles = vec![offered_kind];
                for h in tri {
                    tiles.push(remove_handle(hand, h)?);
                }
                melds.push(Meld {
                    id: next_meld_id(melds),
                    kind: MeldKind::OpenKong,
                    tiles,
                    claimed_tile: Some(offered_kind),
                    from: input.offered.map(|o| o.from),
                    concealed: false,
                });
            }
            Kong::Concealed(quad) => {
                let mut tiles = Vec::with_capacity(4);
                for h in quad {
                    tiles.push(remove_handle(hand, h)?);
                }
                melds.push(Meld {
                    id: next_meld_id(melds),
                    kind: MeldKind::ConcealedKong,
                    tiles,
                    claimed_tile: None,
                    from: None,
                    concealed: true,
                });
            }
            Kong::Added(meld_id, h) => {
                let k = remove_handle(hand, h)?;
                let target = melds.iter_mut().find(|m| m.id == meld_id)?;
                target.kind = MeldKind::AddedKong;
                target.tiles.push(k);
            }
            Kong::SpecialSingle(h) => {
                let k = remove_handle(hand, h)?;
                melds.push(Meld {
                    id: next_meld_id(melds),
                    kind: MeldKind::SpecialSingleKong,
                    tiles: vec![k],
                    claimed_tile: None,
                    from: None,
                    concealed: false,
                });
            }
            Kong::Unspecified => return None,
        }
        Some(())
    }

    fn apply_root_action(
        &self,
        input: &TreeSearchInput,
        action: &Action,
        handle_map: &BTreeMap<SeatTileId, TileKind>,
        base_pool: &TileCounts,
    ) -> Option<PostActionState> {
        let mut hand: Vec<TileRef> = input.hand.clone();
        let mut melds: Vec<Meld> = input.melds.clone();
        let mut flowers: Vec<TileKind> = input.scoring_context.flowers.clone();
        let mut declared: Vec<DeclarationKind> = input.own.declared.clone();
        let missing_suit = input.own.missing_suit;
        let mut draw_cause = DrawCause::Ordinary;
        let mut hand_locked = input.own.riichi_locked || self.declarations_lock_hand(&declared);

        match action {
            Action::Discard(h) => {
                remove_handle(&mut hand, *h)?;
            }
            Action::Riichi(h) => {
                remove_handle(&mut hand, *h)?;
                if !declared.contains(&DeclarationKind::Riichi) {
                    declared.push(DeclarationKind::Riichi);
                }
                hand_locked = true;
            }
            Action::Pass | Action::Draw | Action::EndTurn => {}
            Action::Declare(decl) => {
                // A hand reveal such as Liang Dao keeps the exposed tiles in hand.
                if matches!(
                    decl.kind,
                    DeclarationKind::ChiTing | DeclarationKind::PongTing
                ) && input.offered.is_some()
                    && !decl.exposed_tiles.is_empty()
                {
                    let offered_kind = input.offered.and_then(|o| o.kind)?;
                    let mut tiles = vec![offered_kind];
                    for h in &decl.exposed_tiles {
                        tiles.push(remove_handle(&mut hand, *h)?);
                    }
                    let meld_kind = if decl.kind == DeclarationKind::ChiTing {
                        tiles.sort();
                        MeldKind::Chi
                    } else {
                        MeldKind::Pong
                    };
                    melds.push(Meld {
                        id: next_meld_id(&melds),
                        kind: meld_kind,
                        tiles,
                        claimed_tile: Some(offered_kind),
                        from: input.offered.map(|o| o.from),
                        concealed: false,
                    });
                }
                if let Some(discard_h) = decl.discard {
                    remove_handle(&mut hand, discard_h)?;
                }
                if !declared.contains(&decl.kind) {
                    declared.push(decl.kind);
                }
                if self.declarations_lock_hand(&[decl.kind]) {
                    hand_locked = true;
                }
            }
            Action::ExposeFlower(h) => {
                let exposed = remove_handle(&mut hand, *h)?;
                flowers.push(exposed);
                draw_cause = DrawCause::FlowerReplacement(EventId(0));
            }
            Action::ExtractBonus(h) => {
                let exposed = remove_handle(&mut hand, *h)?;
                flowers.push(exposed);
                draw_cause = DrawCause::OtherReplacement(EventId(0));
            }
            Action::Chi(Some([a, b])) | Action::Pong(Some([a, b])) => {
                let offered_kind = input.offered.and_then(|o| o.kind)?;
                let pair = [remove_handle(&mut hand, *a)?, remove_handle(&mut hand, *b)?];
                let mut tiles = vec![offered_kind, pair[0], pair[1]];
                let kind = if matches!(action, Action::Chi(_)) {
                    tiles.sort();
                    MeldKind::Chi
                } else {
                    MeldKind::Pong
                };
                melds.push(Meld {
                    id: next_meld_id(&melds),
                    kind,
                    tiles,
                    claimed_tile: Some(offered_kind),
                    from: input.offered.map(|o| o.from),
                    concealed: false,
                });
                // The forced discard precedes the next draw.
                let hand_kinds: Vec<TileKind> = hand.iter().map(|t| t.kind).collect();
                let template = PostActionState {
                    concealed: Vec::new(),
                    melds,
                    flowers,
                    pool: base_pool.clone(),
                    missing_suit,
                    declared,
                    draw_cause,
                    hand_locked,
                };
                let (concealed, _) = self.select_best_continuation(
                    input,
                    action,
                    &hand_kinds,
                    &template,
                    Some(pair),
                )?;
                return Some(PostActionState {
                    concealed,
                    ..template
                });
            }
            Action::Kong(kong) => {
                draw_cause = DrawCause::KongReplacement(EventId(0));
                Self::apply_kong(input, kong, &mut hand, &mut melds)?;
            }
            Action::Chi(None)
            | Action::Pong(None)
            | Action::Exchange(_)
            | Action::ChooseMissingSuit(_)
            | Action::Win
            | Action::FlowerWin
            | Action::OpeningWin
            | Action::ChooseKongReplacement(_)
            | Action::WinKongCandidate(_)
            | Action::Arrange(_) => {
                let _ = handle_map;
                return None;
            }
        }

        let concealed = hand.into_iter().map(|t| t.kind).collect();
        Some(PostActionState {
            concealed,
            melds,
            flowers,
            pool: base_pool.clone(),
            missing_suit,
            declared,
            draw_cause,
            hand_locked,
        })
    }

    fn select_best_continuation(
        &self,
        input: &TreeSearchInput,
        action: &Action,
        hand: &[TileKind],
        base_state: &PostActionState,
        claimed_pair: Option<[TileKind; 2]>,
    ) -> Option<(Vec<TileKind>, Option<SearchEval>)> {
        let wildcards = &input.scoring_context.wildcards;
        let mut distinct_kinds: BTreeSet<TileKind> = hand.iter().copied().collect();
        // The root action persists at depth two, but only the immediate discard has a pair.
        if let Some([a, b]) =
            claimed_pair.filter(|_| self.ruleset.actions.priority.post_chi_same_tile_forbidden)
        {
            let offered = input.offered?.kind?.base_kind();
            distinct_kinds.retain(|&discard| {
                discard.base_kind() != offered
                    && !(matches!(action, Action::Chi(_)) && is_valid_meld_chi(&[a, b, discard]))
            });
        }
        let mut best_shanten = i8::MAX;
        let mut tied: Vec<(TileKind, Vec<TileKind>)> = Vec::new();
        let mut candidate = Vec::with_capacity(hand.len().saturating_sub(1));

        for discard_kind in distinct_kinds {
            candidate.clear();
            let mut removed = false;
            for &k in hand {
                if !removed && k == discard_kind {
                    removed = true;
                    continue;
                }
                candidate.push(k);
            }
            let s = shanten_with_wildcards(
                &self.ruleset,
                &candidate,
                &base_state.melds,
                base_state.missing_suit,
                wildcards,
            );
            if s < best_shanten {
                best_shanten = s;
                tied.clear();
                tied.push((discard_kind, candidate.clone()));
            } else if s == best_shanten {
                tied.push((discard_kind, candidate.clone()));
            }
        }

        if tied.len() <= 1 {
            return Some((tied.pop()?.1, None));
        }

        if best_shanten <= 0 || claimed_pair.is_some() {
            let mut best: Option<(TileKind, Vec<TileKind>, SearchEval)> = None;
            for (discard_kind, cand_hand) in tied {
                let cand_state = PostActionState {
                    concealed: cand_hand.clone(),
                    melds: base_state.melds.clone(),
                    flowers: base_state.flowers.clone(),
                    pool: base_state.pool.clone(),
                    missing_suit: base_state.missing_suit,
                    declared: base_state.declared.clone(),
                    draw_cause: base_state.draw_cause,
                    hand_locked: base_state.hand_locked,
                };
                let eval = self.eval_depth_one(input, action, &cand_state);
                let is_better = match &best {
                    None => true,
                    Some((best_kind, _, best_eval)) => {
                        let cand_missing = base_state
                            .missing_suit
                            .is_some_and(|ms| discard_kind.suit() == Some(ms));
                        let best_missing = base_state
                            .missing_suit
                            .is_some_and(|ms| best_kind.suit() == Some(ms));
                        eval.win_prob
                            .cmp(&best_eval.win_prob)
                            .then_with(|| {
                                best_eval
                                    .expected_shanten_x100
                                    .cmp(&eval.expected_shanten_x100)
                            })
                            .then_with(|| eval.improving_copies.cmp(&best_eval.improving_copies))
                            .then_with(|| cand_missing.cmp(&best_missing))
                            == Ordering::Greater
                    }
                };
                if is_better {
                    best = Some((discard_kind, cand_hand, eval));
                }
            }
            let (_, best_hand, best_eval) = best?;
            return Some((best_hand, Some(best_eval)));
        }

        if let Some(ms) = base_state.missing_suit {
            if let Some(pos) = tied.iter().position(|(k, _)| k.suit() == Some(ms)) {
                return Some((tied.swap_remove(pos).1, None));
            }
        }
        Some((tied.into_iter().next()?.1, None))
    }

    fn eval_depth_one(
        &self,
        input: &TreeSearchInput,
        action: &Action,
        state: &PostActionState,
    ) -> SearchEval {
        let wildcards = &input.scoring_context.wildcards;
        let base_shanten = shanten_with_wildcards(
            &self.ruleset,
            &state.concealed,
            &state.melds,
            state.missing_suit,
            wildcards,
        );
        let total_remaining = state.pool.total();
        if total_remaining == 0 {
            return SearchEval {
                action: action.clone(),
                win_prob: ExactRatio::ZERO,
                expected_shanten_x100: i64::from(base_shanten) * 100,
                improving_copies: 0,
                waits: Vec::new(),
            };
        }

        let mut win_copies: u32 = 0;
        let mut improving_copies: u32 = 0;
        let mut weighted_shanten_sum: i64 = 0;
        let mut waits: Vec<TileKind> = Vec::new();
        let mut next_hand = Vec::with_capacity(state.concealed.len() + 1);
        next_hand.extend_from_slice(&state.concealed);

        for &draw_kind in &self.playable_kinds {
            let copies = state.pool.get(draw_kind);
            if copies == 0 {
                continue;
            }
            if draw_kind.is_bonus() {
                weighted_shanten_sum += i64::from(base_shanten) * i64::from(copies);
                continue;
            }

            next_hand.push(draw_kind);
            let next_s = shanten_with_wildcards(
                &self.ruleset,
                &next_hand,
                &state.melds,
                state.missing_suit,
                wildcards,
            );
            next_hand.pop();

            let is_legal_win = base_shanten <= 0
                && next_s <= -1
                && self.is_legal_draw_win(input, state, draw_kind);
            if is_legal_win {
                win_copies += copies;
                improving_copies += copies;
                waits.push(draw_kind);
                weighted_shanten_sum += -i64::from(copies);
            } else {
                let effective_s = next_s.max(0);
                if effective_s < base_shanten {
                    improving_copies += copies;
                }
                weighted_shanten_sum += i64::from(effective_s) * i64::from(copies);
            }
        }

        let win_prob = ExactRatio::new(i128::from(win_copies), i128::from(total_remaining))
            .unwrap_or(ExactRatio::ZERO);
        let expected_shanten_x100 = (weighted_shanten_sum * 100) / i64::from(total_remaining);

        SearchEval {
            action: action.clone(),
            win_prob,
            expected_shanten_x100,
            improving_copies,
            waits,
        }
    }

    fn try_eval_depth_two(
        &self,
        input: &TreeSearchInput,
        root_states: &[(Action, ActionKey, Option<PostActionState>)],
    ) -> Option<BTreeMap<ActionKey, SearchEval>> {
        let mut budget_left = self.config.node_budget;
        let mut out = BTreeMap::new();
        let wildcards = &input.scoring_context.wildcards;

        for (action, key, maybe_state) in root_states {
            let Some(state) = maybe_state else {
                continue;
            };
            let total_remaining = state.pool.total();
            if total_remaining <= 1 {
                return None;
            }

            let base_shanten = shanten_with_wildcards(
                &self.ruleset,
                &state.concealed,
                &state.melds,
                state.missing_suit,
                wildcards,
            );
            let mut total_win_prob = ExactRatio::ZERO;
            let mut weighted_shanten_x100_sum: i128 = 0;

            let mut after_draw = Vec::with_capacity(state.concealed.len() + 1);
            after_draw.extend_from_slice(&state.concealed);

            for &draw_kind in &self.playable_kinds {
                let copies = state.pool.get(draw_kind);
                if copies == 0 {
                    continue;
                }
                if budget_left == 0 {
                    return None;
                }
                budget_left -= 1;

                let draw_weight =
                    ExactRatio::new(i128::from(copies), i128::from(total_remaining)).ok()?;

                if draw_kind.is_bonus() {
                    let mut next_pool = state.pool.clone();
                    next_pool.remove(draw_kind, 1);
                    let mut next_flowers = state.flowers.clone();
                    next_flowers.push(draw_kind);
                    let repl_cause = if matches!(draw_kind, TileKind::Flower(_)) {
                        DrawCause::FlowerReplacement(EventId(0))
                    } else {
                        DrawCause::OtherReplacement(EventId(0))
                    };
                    let repl_state = PostActionState {
                        concealed: state.concealed.clone(),
                        melds: state.melds.clone(),
                        flowers: next_flowers,
                        pool: next_pool,
                        missing_suit: state.missing_suit,
                        declared: state.declared.clone(),
                        draw_cause: repl_cause,
                        hand_locked: state.hand_locked,
                    };
                    let repl_eval = self.eval_depth_one(input, action, &repl_state);
                    let weighted_repl_win = draw_weight.checked_mul(repl_eval.win_prob).ok()?;
                    total_win_prob = total_win_prob.checked_add(weighted_repl_win).ok()?;
                    weighted_shanten_x100_sum +=
                        i128::from(repl_eval.expected_shanten_x100) * i128::from(copies);
                    continue;
                }

                after_draw.push(draw_kind);
                let next_s = shanten_with_wildcards(
                    &self.ruleset,
                    &after_draw,
                    &state.melds,
                    state.missing_suit,
                    wildcards,
                );

                if base_shanten <= 0
                    && next_s <= -1
                    && self.is_legal_draw_win(input, state, draw_kind)
                {
                    after_draw.pop();
                    total_win_prob = total_win_prob.checked_add(draw_weight).ok()?;
                    weighted_shanten_x100_sum += -100 * i128::from(copies);
                    continue;
                }

                // Choose best continuation discard after drawing `draw_kind`.
                let mut next_pool = state.pool.clone();
                next_pool.remove(draw_kind, 1);

                let cont_template = PostActionState {
                    concealed: Vec::new(),
                    melds: state.melds.clone(),
                    flowers: state.flowers.clone(),
                    pool: next_pool,
                    missing_suit: state.missing_suit,
                    declared: state.declared.clone(),
                    draw_cause: DrawCause::Ordinary,
                    hand_locked: state.hand_locked,
                };
                let cont_eval = if state.hand_locked {
                    after_draw.pop();
                    let cont_state = PostActionState {
                        concealed: state.concealed.clone(),
                        ..cont_template
                    };
                    self.eval_depth_one(input, action, &cont_state)
                } else {
                    let (best_cont_concealed, maybe_eval) = self.select_best_continuation(
                        input,
                        action,
                        &after_draw,
                        &cont_template,
                        None,
                    )?;
                    after_draw.pop();
                    match maybe_eval {
                        Some(ev) => ev,
                        None => {
                            let cont_state = PostActionState {
                                concealed: best_cont_concealed,
                                ..cont_template
                            };
                            self.eval_depth_one(input, action, &cont_state)
                        }
                    }
                };
                let weighted_cont_win = draw_weight.checked_mul(cont_eval.win_prob).ok()?;
                total_win_prob = total_win_prob.checked_add(weighted_cont_win).ok()?;
                weighted_shanten_x100_sum +=
                    i128::from(cont_eval.expected_shanten_x100) * i128::from(copies);
            }

            let expected_shanten_x100 =
                i64::try_from(weighted_shanten_x100_sum / i128::from(total_remaining)).ok()?;
            out.insert(
                key.clone(),
                SearchEval {
                    action: action.clone(),
                    win_prob: total_win_prob,
                    expected_shanten_x100,
                    improving_copies: 0,
                    waits: Vec::new(),
                },
            );
        }

        Some(out)
    }

    fn is_legal_draw_win(
        &self,
        input: &TreeSearchInput,
        state: &PostActionState,
        draw_kind: TileKind,
    ) -> bool {
        let sc = &input.scoring_context;
        let win_input = mahjong_types::WinInput {
            hand: CompletedHand {
                concealed: state.concealed.clone(),
                winning_tile: draw_kind,
                melds: state.melds.clone(),
                flowers: state.flowers.clone(),
                animals: Vec::new(),
            },
            source: WinSource::SelfDraw {
                draw: EventId(0),
                cause: state.draw_cause,
            },
            context: ScoringContext {
                ippatsu_eligible: false,
                dealer_opening_hand: false,
                first_uninterrupted_draw: false,
                direct_kong_supplier: None,
                visible_copies_of_winning_tile: 0,
                wait_count: 0,
                nine_gates_true_wait: false,
                drawable_tiles_remaining: None,
                dealer_streak: 0,
                honba: 0,
                winner: sc.seat,
                dealer: sc.dealer,
                active_seats: sc.active_seats.clone(),
                starting_seat_count: self.ruleset.setup.seat_count,
                seat_wind: sc.seat_wind,
                round_wind: sc.round_wind,
                missing_suit: state.missing_suit,
                declared: state.declared.clone(),
                is_last_wall_tile: sc.is_last_wall_tile,
                is_last_discard: false,
                first_discard_after_kong: false,
                chained_kong: false,
                linked_kong_event: None,
                dora_indicators: sc.dora_indicators.clone(),
                ura_dora_indicators: Vec::new(),
                wildcards: sc.wildcards.clone(),
                post_win_flips: Vec::new(),
            },
        };
        score_win(&self.ruleset, &win_input).is_ok()
    }
}

impl Bot<TreeSearchInput> for TreeSearchBot {
    fn choose(&self, input: &TreeSearchInput) -> Result<Action, BotError> {
        let evals = self.evaluate_actions(input)?;
        evals
            .into_iter()
            .next()
            .map(|e| e.action)
            .ok_or(BotError::NoLegalAction)
    }
}

#[derive(Debug, Clone)]
struct PostActionState {
    concealed: Vec<TileKind>,
    melds: Vec<Meld>,
    flowers: Vec<TileKind>,
    pool: TileCounts,
    missing_suit: Option<Suit>,
    declared: Vec<DeclarationKind>,
    draw_cause: DrawCause,
    hand_locked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum ActionKey {
    Discard(Option<TileKind>),
    Riichi(Option<TileKind>),
    Chi(Option<[Option<TileKind>; 2]>),
    Pong(Option<[Option<TileKind>; 2]>),
    KongOpen([Option<TileKind>; 3]),
    KongConcealed([Option<TileKind>; 4]),
    KongAdded(MeldId, Option<TileKind>),
    KongSpecial(Option<TileKind>),
    KongUnspecified,
    ExposeFlower(Option<TileKind>),
    ExtractBonus(Option<TileKind>),
    Pass,
    Draw,
    EndTurn,
    Declare {
        kind: DeclarationKind,
        discard: Option<TileKind>,
        exposed: Vec<Option<TileKind>>,
    },
    Other(String),
}

fn action_equivalence_key(
    action: &Action,
    handle_map: &BTreeMap<SeatTileId, TileKind>,
) -> ActionKey {
    let lookup = |h: SeatTileId| handle_map.get(&h).copied();
    match action {
        Action::Discard(h) => ActionKey::Discard(lookup(*h)),
        Action::Riichi(h) => ActionKey::Riichi(lookup(*h)),
        Action::Chi(Some([a, b])) => {
            let mut pair = [lookup(*a), lookup(*b)];
            pair.sort();
            ActionKey::Chi(Some(pair))
        }
        Action::Chi(None) => ActionKey::Chi(None),
        Action::Pong(Some([a, b])) => {
            let mut pair = [lookup(*a), lookup(*b)];
            pair.sort();
            ActionKey::Pong(Some(pair))
        }
        Action::Pong(None) => ActionKey::Pong(None),
        Action::Kong(Kong::Open([a, b, c])) => {
            let mut tri = [lookup(*a), lookup(*b), lookup(*c)];
            tri.sort();
            ActionKey::KongOpen(tri)
        }
        Action::Kong(Kong::Concealed([a, b, c, d])) => {
            let mut quad = [lookup(*a), lookup(*b), lookup(*c), lookup(*d)];
            quad.sort();
            ActionKey::KongConcealed(quad)
        }
        Action::Kong(Kong::Added(m, h)) => ActionKey::KongAdded(*m, lookup(*h)),
        Action::Kong(Kong::SpecialSingle(h)) => ActionKey::KongSpecial(lookup(*h)),
        Action::Kong(Kong::Unspecified) => ActionKey::KongUnspecified,
        Action::ExposeFlower(h) => ActionKey::ExposeFlower(lookup(*h)),
        Action::ExtractBonus(h) => ActionKey::ExtractBonus(lookup(*h)),
        Action::Pass => ActionKey::Pass,
        Action::Draw => ActionKey::Draw,
        Action::EndTurn => ActionKey::EndTurn,
        Action::Declare(d) => {
            let mut exposed: Vec<Option<TileKind>> =
                d.exposed_tiles.iter().map(|h| lookup(*h)).collect();
            exposed.sort();
            ActionKey::Declare {
                kind: d.kind,
                discard: d.discard.and_then(lookup),
                exposed,
            }
        }
        other @ (Action::Exchange(_)
        | Action::ChooseMissingSuit(_)
        | Action::WinKongCandidate(_)
        | Action::Win
        | Action::FlowerWin
        | Action::OpeningWin
        | Action::ChooseKongReplacement(_)
        | Action::Arrange(_)) => ActionKey::Other(format!("{other:?}")),
    }
}

fn remove_handle(hand: &mut Vec<TileRef>, handle: SeatTileId) -> Option<TileKind> {
    let idx = hand.iter().position(|t| t.handle == handle)?;
    Some(hand.remove(idx).kind)
}

fn count_hand_connectivity(tiles: &[TileKind]) -> u32 {
    let counts = TileCounts::from_tiles(tiles.iter().map(|t| t.base_kind()));
    let mut score = 0u32;
    for (kind, n) in counts.iter() {
        if n >= 3 {
            score += 3;
        } else if n == 2 {
            score += 2;
        }
        if let (Some(suit), Some(rank)) = (kind.suit(), kind.rank()) {
            if rank <= 8 && counts.get(TileKind::suited(suit, rank + 1)) > 0 {
                score += 1;
            }
            if rank <= 7 && counts.get(TileKind::suited(suit, rank + 2)) > 0 {
                score += 1;
            }
        }
    }
    score
}

fn action_tie_priority(action: &Action) -> u8 {
    match action {
        Action::Win | Action::FlowerWin | Action::OpeningWin | Action::WinKongCandidate(_) => 0,
        Action::Pass => 1, // Prefer Pass over equally good optional calls.
        Action::Discard(_) => 2,
        Action::Draw => 3,
        Action::ExposeFlower(_) | Action::ExtractBonus(_) => 4,
        Action::ChooseMissingSuit(_) | Action::Exchange(_) => 5,
        Action::Riichi(_) | Action::Declare(_) => 6,
        Action::Kong(_) | Action::ChooseKongReplacement(_) => 7,
        Action::Pong(_) => 8,
        Action::Chi(_) => 9,
        Action::EndTurn => 10,
        Action::Arrange(_) => 11,
    }
}

fn compare_evals(
    a: &SearchEval,
    b: &SearchEval,
    handle_map: &BTreeMap<SeatTileId, TileKind>,
) -> Ordering {
    // 1. Higher exact win_prob
    b.win_prob
        .cmp(&a.win_prob)
        // 2. Lower expected shanten
        .then_with(|| a.expected_shanten_x100.cmp(&b.expected_shanten_x100))
        // 3. Higher improving copies
        .then_with(|| b.improving_copies.cmp(&a.improving_copies))
        // 4. Prefer Pass over equally good optional calls
        .then_with(|| action_tie_priority(&a.action).cmp(&action_tie_priority(&b.action)))
        // 5. Canonical action/tile order
        .then_with(|| {
            action_equivalence_key(&a.action, handle_map)
                .cmp(&action_equivalence_key(&b.action, handle_map))
        })
        .then_with(|| format!("{:?}", a.action).cmp(&format!("{:?}", b.action)))
}

#[cfg(test)]
mod tests {
    use mahjong_types::*;

    use super::*;

    fn sichuan_108_ruleset() -> ResolvedRuleset {
        ResolvedRuleset {
            id: RulesetId::new("test-sichuan-108"),
            version: RulesetVersion::new("1.0"),
            rules: Vec::new(),
            setup: SetupRules {
                seat_count: SeatCount::Four,
                starting_hand_size: 13,
                tile_inventory: TileInventorySpec::Standard108,
                wall_procedure: WallProcedure::sichuan_practice(),
                exchange: None,
                require_missing_suit: true,
                bonuses: Vec::new(),
                wildcards: Vec::new(),
            },
            actions: ActionRules {
                supported_actions: vec![ActionKind::Pong, ActionKind::Kong, ActionKind::Win],
                declarations: Vec::new(),
                priority: ClaimPriorityConfig::default(),
                timing: ClaimTimingConfig::default(),
            },
            winning: WinRules {
                accepted_shapes: vec![
                    HandPattern::SetsAndPair {
                        sets: 4,
                        require_sequences: false,
                        forbid_sequences: false,
                        pair_ranks: None,
                    },
                    HandPattern::SevenPairs {
                        allow_duplicates: true,
                    },
                ],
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
            payments: PaymentRules {
                self_draw: SelfDrawPaymentRule::AllActiveEqual,
                kong_rules: Vec::new(),
                settlement_rules: Vec::new(),
                reference_win: ReferenceWinSpec {
                    description: "test".to_string(),
                    reference_native_gain: NativeAmount(1),
                    target_beans: ExactRatio::from_int(100),
                },
            },
            continuation: EndRules {
                continuation: ContinuationMode::XueLiuChengHe {
                    keep_win_area: false,
                },
            },
            reference_rate: ExactRatio::from_int(100),
            provisional: true,
            edition_note: "test".to_string(),
        }
    }

    fn make_hand(kinds: &[TileKind]) -> Vec<TileRef> {
        kinds
            .iter()
            .enumerate()
            .map(|(i, &kind)| TileRef {
                handle: SeatTileId(i as u32),
                kind,
            })
            .collect()
    }

    fn base_scoring_context(seat_count: usize) -> SeatScoringContext {
        let active_seats = (0..seat_count).map(|i| SeatId(i as u8)).collect();
        SeatScoringContext {
            seat: SeatId(0),
            dealer: SeatId(0),
            active_seats,
            seat_wind: Wind::East,
            round_wind: Wind::East,
            is_last_wall_tile: false,
            dora_indicators: Vec::new(),
            wildcards: Vec::new(),
            flowers: Vec::new(),
        }
    }

    #[test]
    fn worked_discard_fixture_exact_10_over_94() {
        // docs/engineering/tree-search-bot.md#worked-discard:
        // 108-tile Sichuan hand with 条 cleared: 12345678万 + 234559筒
        let ruleset = sichuan_108_ruleset();
        let bot = TreeSearchBot::new(ruleset);

        let kinds = vec![
            TileKind::suited(Suit::Wan, 1),
            TileKind::suited(Suit::Wan, 2),
            TileKind::suited(Suit::Wan, 3),
            TileKind::suited(Suit::Wan, 4),
            TileKind::suited(Suit::Wan, 5),
            TileKind::suited(Suit::Wan, 6),
            TileKind::suited(Suit::Wan, 7),
            TileKind::suited(Suit::Wan, 8),
            TileKind::suited(Suit::Tong, 2),
            TileKind::suited(Suit::Tong, 3),
            TileKind::suited(Suit::Tong, 4),
            TileKind::suited(Suit::Tong, 5),
            TileKind::suited(Suit::Tong, 5),
            TileKind::suited(Suit::Tong, 9), // index 13 -> SeatTileId(13)
        ];
        let hand = make_hand(&kinds);
        let legal: Vec<Action> = hand.iter().map(|t| Action::Discard(t.handle)).collect();

        let input = TreeSearchInput {
            hand,
            drawn: Some(SeatTileId(13)),
            melds: Vec::new(),
            own: SeatRestrictions {
                missing_suit: Some(Suit::Tiao),
                ..Default::default()
            },
            scoring_context: base_scoring_context(4),
            rule_features: bot.ruleset().features(),
            phase: Phase::Discard,
            offered: None,
            legal,
        };

        let evals = bot.evaluate_actions(&input).expect("evaluation succeeds");
        let best = &evals[0];

        assert_eq!(best.action, Action::Discard(SeatTileId(13)));
        assert_eq!(
            best.win_prob,
            ExactRatio::new(10, 94).unwrap(),
            "expected exact 10/94 win probability"
        );
        assert_eq!(
            best.waits,
            vec![
                TileKind::suited(Suit::Wan, 3),
                TileKind::suited(Suit::Wan, 6),
                TileKind::suited(Suit::Wan, 9),
            ]
        );
        assert_eq!(bot.choose(&input), Ok(Action::Discard(SeatTileId(13))));
    }

    #[test]
    fn accepts_immediate_legal_win() {
        let bot = TreeSearchBot::new(sichuan_108_ruleset());
        let input = TreeSearchInput {
            hand: make_hand(&[TileKind::suited(Suit::Wan, 1)]),
            drawn: Some(SeatTileId(0)),
            melds: Vec::new(),
            own: SeatRestrictions::default(),
            scoring_context: base_scoring_context(4),
            rule_features: bot.ruleset().features(),
            phase: Phase::Discard,
            offered: None,
            legal: vec![Action::Discard(SeatTileId(0)), Action::Win, Action::Pass],
        };
        assert_eq!(bot.choose(&input), Ok(Action::Win));
    }

    #[test]
    fn winning_kong_candidates_use_stable_order_before_search() {
        let bot = TreeSearchBot::new(sichuan_108_ruleset());
        let first = Action::WinKongCandidate(KongCandidate::First);
        let input = TreeSearchInput {
            hand: Vec::new(),
            drawn: None,
            melds: Vec::new(),
            own: SeatRestrictions::default(),
            scoring_context: base_scoring_context(4),
            rule_features: bot.ruleset().features(),
            phase: Phase::Draw,
            offered: None,
            legal: vec![
                Action::Pass,
                Action::WinKongCandidate(KongCandidate::Second),
                first.clone(),
            ],
        };
        let evals = bot.evaluate_actions(&input).unwrap();
        assert_eq!(evals.len(), 1);
        assert_eq!(evals[0].action, first);
        assert_eq!(evals[0].win_prob, ExactRatio::ONE);
        assert_eq!(evals[0].expected_shanten_x100, -100);
    }

    #[test]
    fn chi_blocks_both_sequence_ends_only_until_the_next_draw() {
        let wan = |rank| TileKind::suited(Suit::Wan, rank);
        let dots = |rank| TileKind::suited(Suit::Tong, rank);
        let mut ruleset = sichuan_108_ruleset();
        ruleset.setup.require_missing_suit = false;
        ruleset.actions.supported_actions.push(ActionKind::Chi);
        ruleset.actions.priority.post_chi_same_tile_forbidden = true;
        // Claim 2p with 34p, leaving 1234567m + 2345p. Only two 1m draws remain.
        let mut kinds: Vec<_> = (1..=7).map(wan).collect();
        kinds.extend([dots(2), dots(3), dots(4), dots(5), dots(3), dots(4)]);
        let mut inventory = TileCounts::from_tiles(kinds.iter().copied());
        inventory.add(dots(2), 1);
        inventory.add(wan(1), 2);
        ruleset.setup.tile_inventory =
            TileInventorySpec::Custom(inventory.iter().map(|(kind, n)| (kind, n as u8)).collect());
        let chi = Action::Chi(Some([SeatTileId(11), SeatTileId(12)]));
        let input = TreeSearchInput {
            hand: make_hand(&kinds),
            drawn: None,
            melds: Vec::new(),
            own: SeatRestrictions::default(),
            scoring_context: base_scoring_context(4),
            rule_features: ruleset.features(),
            phase: Phase::DiscardClaims,
            offered: Some(OfferedTile {
                from: SeatId::NORTH,
                kind: Some(dots(2)),
                source: ClaimSource::Discard,
            }),
            legal: vec![Action::Pass, chi.clone()],
        };
        let evals = TreeSearchBot::new(ruleset.clone())
            .evaluate_actions(&input)
            .unwrap();
        let call = evals.iter().find(|e| e.action == chi).unwrap();
        // Discarding 2p or 5p would win on the first draw. After discarding 1m
        // and drawing it back, either end is legal and the second 1m wins.
        assert!(call.waits.is_empty());
        assert_eq!(call.win_prob, ExactRatio::ONE);

        ruleset.actions.priority.post_chi_same_tile_forbidden = false;
        let unrestricted = TreeSearchInput {
            rule_features: ruleset.features(),
            ..input
        };
        let evals = TreeSearchBot::new(ruleset)
            .evaluate_actions(&unrestricted)
            .unwrap();
        let call = evals.iter().find(|e| e.action == chi).unwrap();
        assert_eq!(call.waits, [wan(1)]);
    }

    #[test]
    fn prefers_pass_on_tie_over_optional_call() {
        let a = SearchEval {
            action: Action::Pong(Some([SeatTileId(0), SeatTileId(1)])),
            win_prob: ExactRatio::ZERO,
            expected_shanten_x100: 100,
            improving_copies: 8,
            waits: Vec::new(),
        };
        let b = SearchEval {
            action: Action::Pass,
            win_prob: ExactRatio::ZERO,
            expected_shanten_x100: 100,
            improving_copies: 8,
            waits: Vec::new(),
        };
        let mut evals = [a, b];
        let map = BTreeMap::new();
        evals.sort_by(|x, y| compare_evals(x, y, &map));
        assert_eq!(evals[0].action, Action::Pass);
    }

    #[test]
    fn chooses_weakest_missing_suit() {
        let bot = TreeSearchBot::new(sichuan_108_ruleset());
        // 6 Wan, 6 Tong, 1 Tiao -> should choose Tiao as missing suit.
        let kinds = vec![
            TileKind::suited(Suit::Wan, 1),
            TileKind::suited(Suit::Wan, 2),
            TileKind::suited(Suit::Wan, 3),
            TileKind::suited(Suit::Wan, 4),
            TileKind::suited(Suit::Wan, 5),
            TileKind::suited(Suit::Wan, 6),
            TileKind::suited(Suit::Tong, 1),
            TileKind::suited(Suit::Tong, 2),
            TileKind::suited(Suit::Tong, 3),
            TileKind::suited(Suit::Tong, 4),
            TileKind::suited(Suit::Tong, 5),
            TileKind::suited(Suit::Tong, 6),
            TileKind::suited(Suit::Tiao, 9),
        ];
        let input = TreeSearchInput {
            hand: make_hand(&kinds),
            drawn: None,
            melds: Vec::new(),
            own: SeatRestrictions::default(),
            scoring_context: base_scoring_context(4),
            rule_features: bot.ruleset().features(),
            phase: Phase::Setup,
            offered: None,
            legal: vec![
                Action::ChooseMissingSuit(Suit::Wan),
                Action::ChooseMissingSuit(Suit::Tong),
                Action::ChooseMissingSuit(Suit::Tiao),
            ],
        };
        assert_eq!(
            bot.choose(&input),
            Ok(Action::ChooseMissingSuit(Suit::Tiao))
        );
    }

    #[test]
    fn chooses_exchange_leaving_lowest_shanten() {
        let bot = TreeSearchBot::new(sichuan_108_ruleset());
        // Strong Wan sets + 3 isolated Tiao tiles (indices 10, 11, 12)
        let kinds = vec![
            TileKind::suited(Suit::Wan, 1),
            TileKind::suited(Suit::Wan, 2),
            TileKind::suited(Suit::Wan, 3),
            TileKind::suited(Suit::Wan, 4),
            TileKind::suited(Suit::Wan, 5),
            TileKind::suited(Suit::Wan, 6),
            TileKind::suited(Suit::Wan, 7),
            TileKind::suited(Suit::Wan, 8),
            TileKind::suited(Suit::Wan, 9),
            TileKind::suited(Suit::Tong, 5),
            TileKind::suited(Suit::Tiao, 1),
            TileKind::suited(Suit::Tiao, 5),
            TileKind::suited(Suit::Tiao, 9),
        ];
        let good_exchange = Action::Exchange([SeatTileId(10), SeatTileId(11), SeatTileId(12)]);
        let bad_exchange = Action::Exchange([SeatTileId(0), SeatTileId(1), SeatTileId(2)]);
        let input = TreeSearchInput {
            hand: make_hand(&kinds),
            drawn: None,
            melds: Vec::new(),
            own: SeatRestrictions::default(),
            scoring_context: base_scoring_context(4),
            rule_features: bot.ruleset().features(),
            phase: Phase::Setup,
            offered: None,
            legal: vec![bad_exchange, good_exchange.clone()],
        };
        assert_eq!(bot.choose(&input), Ok(good_exchange));
    }

    #[test]
    fn handles_three_seat_16_tile_and_deterministic_tie_breaking() {
        let mut ruleset = sichuan_108_ruleset();
        ruleset.setup.seat_count = SeatCount::Three;
        ruleset.setup.starting_hand_size = 16;
        ruleset.setup.tile_inventory = TileInventorySpec::Sanma108;
        ruleset.setup.require_missing_suit = false;
        ruleset.winning.accepted_shapes = vec![HandPattern::SetsAndPair {
            sets: 5,
            require_sequences: false,
            forbid_sequences: false,
            pair_ranks: None,
        }];
        let bot = TreeSearchBot::new(ruleset);

        let kinds = vec![
            TileKind::suited(Suit::Tong, 1),
            TileKind::suited(Suit::Tong, 2),
            TileKind::suited(Suit::Tong, 3),
            TileKind::suited(Suit::Tong, 4),
            TileKind::suited(Suit::Tong, 5),
            TileKind::suited(Suit::Tong, 6),
            TileKind::suited(Suit::Tiao, 1),
            TileKind::suited(Suit::Tiao, 2),
            TileKind::suited(Suit::Tiao, 3),
            TileKind::suited(Suit::Tiao, 4),
            TileKind::suited(Suit::Tiao, 5),
            TileKind::suited(Suit::Tiao, 6),
            TileKind::suited(Suit::Tiao, 7),
            TileKind::suited(Suit::Tiao, 8),
            TileKind::suited(Suit::Tiao, 9),
            TileKind::Wind(Wind::East),
            TileKind::Wind(Wind::South),
        ];
        let hand = make_hand(&kinds);
        let legal: Vec<Action> = hand.iter().map(|t| Action::Discard(t.handle)).collect();
        let input = TreeSearchInput {
            hand,
            drawn: Some(SeatTileId(16)),
            melds: Vec::new(),
            own: SeatRestrictions::default(),
            scoring_context: base_scoring_context(3),
            rule_features: bot.ruleset().features(),
            phase: Phase::Discard,
            offered: None,
            legal,
        };

        let first = bot.choose(&input).expect("choose succeeds");
        let second = bot.choose(&input).expect("deterministic repeat");
        assert_eq!(first, second);
    }
}
