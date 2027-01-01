//! Trusted `MahjongSession` orchestrating `Game`, private `SeatAccess`, `TreeSearchBot`,
//! strict visibility projections, rearrangement, timer expiry, undo branching, and replay export.

use mahjong_bots::{Bot, DrawDiscardBot, TreeSearchBot};
use mahjong_core::{Game, SeatAccess};
use mahjong_runner::Controller;
use mahjong_types::{
    Action, BlockReason, BranchId, Command, DecisionKey, EngineError, EventKind, GameConfig,
    GameId, GameStatus, HandId, LayoutEdit, NativeScore, ObligationId, Phase, ReplayPoint, Ruling,
    SeatCursor, SeatId, SeatMap, ShuffleSeed, SortPlan, StartingSeat, WindowId,
};

use crate::catalog::resolve_preset;
use crate::error::BindingError;
use crate::history::{
    clean_boundary_point, derive_session_phase, export_replay_bundle, fork_game_at,
    load_game_from_position, load_game_from_replay, reconstruct_undo_points,
};
use crate::projection::{
    action_kind_label, build_controllers, build_god_view_response, compute_drawn_slot,
    infer_human_seat, lookup_preset_name, normalize_action, plan_rearrange_edits,
    simulate_rearrange_edits,
};
use crate::wire::{
    BotProfile, BotStepRecord, ExpireHumanRequest, ExportReplayResponse, GodViewResponse,
    HumanDecisionSummary, LoadPositionRequest, LoadReplayRequest, NewGameRequest,
    PunishableAttempt, RearrangeRequest, SeatProjectionResponse, StepBotsRequest, StepResult,
    SubmitActionRequest, UndoPointSummary, UndoRequest, VisibleDeltaResponse,
};

const MAX_AUTO_BOT_STEPS: u32 = 512;

/// Trusted host session wrapping one live [`Game`] and private [`SeatAccess`] bindings.
pub struct MahjongSession {
    game: Game,
    preset_name: String,
    access: SeatMap<SeatAccess>,
    controllers: SeatMap<Controller>,
    human_seat: SeatId,
    bot_profile: BotProfile,
    tree_bot: TreeSearchBot,
    draw_discard_bot: DrawDiscardBot,
    event_cursor: Option<SeatCursor>,
    practice_god_view_used: bool,
    undo_points: Vec<UndoPointSummary>,
    current_undo_window: Option<(HandId, BranchId, WindowId)>,
}

impl MahjongSession {
    /// Start a new deterministic game from a built-in preset and seed.
    pub fn new_game(request: NewGameRequest) -> Result<Self, BindingError> {
        let (preset, resolved) = resolve_preset(&request.preset_id, &request.rule_changes)?;
        let expected_seats = resolved.seat_count();
        if let Some(requested_count) = request.seat_count {
            if requested_count != expected_seats.as_u8() {
                return Err(BindingError::InvalidConfig(format!(
                    "preset {} requires {} seats, got {}",
                    preset.id,
                    expected_seats.as_u8(),
                    requested_count
                )));
            }
        }

        let human_seat = request.human_seat.unwrap_or(SeatId::EAST);
        let dealer = request.dealer.unwrap_or(SeatId::EAST);
        if !expected_seats.contains(human_seat) || !expected_seats.contains(dealer) {
            return Err(BindingError::InvalidConfig(
                "human_seat or dealer out of range for preset seat count".to_owned(),
            ));
        }

        let starting_score = request.starting_score.unwrap_or(NativeScore::ZERO);
        let human_sort = request.human_sort_plan.unwrap_or(SortPlan::Manual);
        let seats: Vec<StartingSeat> = expected_seats
            .seats()
            .map(|seat| StartingSeat {
                seat,
                id: if seat == human_seat {
                    "human".to_owned()
                } else {
                    format!("bot-{}", seat.0)
                },
                starting_score,
                is_bot_placeholder: seat != human_seat,
            })
            .collect();
        let sorting: SeatMap<SortPlan> = expected_seats
            .seats()
            .map(|seat| {
                let plan = if seat == human_seat {
                    human_sort
                } else {
                    SortPlan::Automatic
                };
                (seat, plan)
            })
            .collect();

        let game_id = request
            .game_id
            .unwrap_or_else(|| format!("game-{}-{}", preset.id.as_str(), request.seed));
        let config = GameConfig {
            id: GameId::new(game_id),
            ruleset: resolved,
            seats,
            sorting,
            dealer,
            dealer_streak: 0,
            honba: 0,
            seed: ShuffleSeed(request.seed),
        };
        let (game, _transition) = Game::start(config)?;
        Self::from_live_game(game, preset.name, human_seat, request.bot_profile, false)
    }

    /// Construct a session around an already-initialized [`Game`] (used by fixtures and loaders).
    pub(crate) fn from_live_game(
        mut game: Game,
        preset_name: String,
        human_seat: SeatId,
        bot_profile: BotProfile,
        practice_god_view_used: bool,
    ) -> Result<Self, BindingError> {
        let seat_count = game.ruleset().seat_count();
        if !seat_count.contains(human_seat) {
            return Err(BindingError::InvalidConfig(
                "human_seat out of range for loaded game".to_owned(),
            ));
        }
        let access = game.bind_seats();
        let controllers = build_controllers(game.ruleset(), human_seat, bot_profile);
        let tree_bot = TreeSearchBot::new(game.ruleset().clone());
        let (undo_points, current_undo_window) = reconstruct_undo_points(&game, human_seat)?;

        let mut session = Self {
            game,
            preset_name,
            access,
            controllers,
            human_seat,
            bot_profile,
            tree_bot,
            draw_discard_bot: DrawDiscardBot::new(),
            event_cursor: None,
            practice_god_view_used,
            undo_points,
            current_undo_window,
        };
        session.record_current_human_boundary()?;
        Ok(session)
    }

    /// Load a saved game from local (`game.json` + `events.jsonl`) or archive `ReplayJsonl`.
    pub fn load_replay(request: LoadReplayRequest) -> Result<Self, BindingError> {
        let game = load_game_from_replay(&request)?;
        let human_seat = request
            .human_seat
            .unwrap_or_else(|| infer_human_seat(&game));
        let preset_name = lookup_preset_name(game.ruleset().id.as_str());
        Self::from_live_game(
            game,
            preset_name,
            human_seat,
            request.bot_profile,
            request.practice_god_view_used,
        )
    }

    /// Resume a fresh game from a serialized `SavedPosition` JSONL line.
    pub fn load_position(request: LoadPositionRequest) -> Result<Self, BindingError> {
        let game = load_game_from_position(&request)?;
        let human_seat = request
            .human_seat
            .unwrap_or_else(|| infer_human_seat(&game));
        let preset_name = lookup_preset_name(game.ruleset().id.as_str());
        Self::from_live_game(
            game,
            preset_name,
            human_seat,
            request.bot_profile,
            request.practice_god_view_used,
        )
    }

    /// Build the strict `SeatAccess`-projected view for the human seat.
    ///
    /// Never leaks opponents' concealed hands, remaining wall tiles, or shuffle seeds.
    pub fn seat_view(&self) -> Result<SeatProjectionResponse, BindingError> {
        let human_access = self.human_access()?;
        let view = self.game.view(human_access)?;
        let status = self.game.status();
        let record = self.game.full_record();
        let snapshot = self.game.snapshot();

        let human_decision = self.build_human_decision(&status)?;
        let sample_legal = self.sample_legal_actions(&status);
        let phase = derive_session_phase(view.phase, &status, sample_legal.as_deref());

        let pending_bot_seats = match &status {
            GameStatus::Waiting(keys) => keys
                .iter()
                .filter(|key| key.seat != self.human_seat)
                .map(|key| key.seat)
                .collect(),
            GameStatus::Finished(_) => Vec::new(),
        };
        let result = match &status {
            GameStatus::Finished(res) => Some(res.clone()),
            GameStatus::Waiting(_) => None,
        };
        let settlement = if matches!(status, GameStatus::Finished(_)) {
            snapshot.events.iter().rev().find_map(|ev| {
                if ev.branch == snapshot.branch {
                    if let EventKind::HandSettled(settled) = &ev.kind {
                        return Some(settled.clone());
                    }
                }
                None
            })
        } else {
            None
        };
        let layout_revision = snapshot
            .seat_states
            .get(self.human_seat.index())
            .map_or(0, |seat| seat.layout_revision);
        let drawn_slot = compute_drawn_slot(&view.layout, view.drawn);

        Ok(SeatProjectionResponse {
            game_id: record.meta.game_id,
            preset_id: self.game.ruleset().id.clone(),
            preset_name: self.preset_name.clone(),
            branch: snapshot.branch,
            branches: record.meta.branches,
            hand: snapshot.hand,
            seat_count: self.game.ruleset().seat_count().as_u8(),
            human_seat: self.human_seat,
            layout_revision,
            phase,
            raw_phase: view.phase,
            exchange_direction: self
                .game
                .ruleset()
                .setup
                .exchange
                .map(|spec| spec.direction_rule),
            dice_rolls: snapshot.wall.dice_rolls,
            practice_god_view_used: self.practice_god_view_used,
            undo_points: self.undo_points.clone(),
            seat_view: view,
            drawn_slot,
            human_decision,
            pending_bot_seats,
            status,
            result,
            settlement,
            seat_controllers: self.controllers.clone(),
        })
    }

    /// Return the explicit developer-only God View exposing all concealed hands and remaining wall
    /// count (keeping unrevealed wall order hidden).
    ///
    /// Permanently marks `practice_god_view_used = true` on a live game while leaving RNG,
    /// legal actions, seat observations, and bot decisions untouched.
    pub fn god_view(&mut self) -> Result<GodViewResponse, BindingError> {
        let status = self.game.status();
        if matches!(status, GameStatus::Waiting(_)) {
            self.practice_god_view_used = true;
        }
        let snapshot = self.game.snapshot();
        let sample_legal = self.sample_legal_actions(&status);
        let phase = derive_session_phase(snapshot.phase, &status, sample_legal.as_deref());
        Ok(build_god_view_response(
            snapshot,
            phase,
            self.practice_god_view_used,
        ))
    }

    /// Fetch incremental visible events for the human seat via `Game::visible_since`.
    pub fn visible_since(
        &mut self,
        reset_cursor: bool,
    ) -> Result<VisibleDeltaResponse, BindingError> {
        if reset_cursor {
            self.event_cursor = None;
        }
        let human_access = self.human_access()?;
        let delta = self
            .game
            .visible_since(human_access, self.event_cursor.as_ref())?;
        let scope = delta.next.scope();
        let cursor_offset = delta.next.offset();
        self.event_cursor = Some(delta.next);
        Ok(VisibleDeltaResponse {
            branch: scope.branch,
            hand: scope.hand,
            seat: scope.seat,
            cursor_offset,
            events: delta.events,
        })
    }

    /// Classify a candidate human action (`Impossible | Legal | Punishable`) without mutating state.
    pub fn classify_action(&self, action: &Action) -> Result<Ruling, BindingError> {
        let key = self.current_human_key()?;
        let human_access = self.human_access()?;
        let normalized = normalize_action(action);
        Ok(self.game.classify(human_access, &key, &normalized)?)
    }

    /// Submit a human gameplay action (`discard`, `碰`, `杠`, `吃`, `胡`, `过`, `换三张`, `定缺`).
    pub fn submit_action(
        &mut self,
        request: SubmitActionRequest,
    ) -> Result<StepResult, BindingError> {
        self.record_current_human_boundary()?;
        let key = match request.key {
            Some(explicit) => explicit,
            None => self.current_human_key()?,
        };
        let human_access = self
            .access
            .get(self.human_seat)
            .ok_or(BindingError::Engine(EngineError::AccessDenied))?;
        let normalized_action = normalize_action(&request.action);
        let _transition = self.game.submit(
            human_access,
            Command::Attempt {
                key,
                action: normalized_action,
            },
        )?;

        let bot_steps = if request.step_bots_after {
            self.run_bot_steps(request.max_bot_steps, false)?
        } else {
            Vec::new()
        };
        self.record_current_human_boundary()?;
        let visible_delta = self.visible_since(false)?;
        let view = self.seat_view()?;
        Ok(StepResult {
            bot_steps,
            visible_delta,
            view,
        })
    }

    /// Rearrange the human seat's 1–2 row hand layout via `Action::Arrange` (on own discard turn)
    /// or `Command::Rearrange` (off-turn), keeping `drawn` in the lower row (`rows.last()`).
    pub fn rearrange(&mut self, request: RearrangeRequest) -> Result<StepResult, BindingError> {
        if let Some(expected_rev) = request.expected_revision {
            let current_rev = self.human_layout_revision()?;
            if current_rev != expected_rev {
                return Err(BindingError::Engine(EngineError::StaleDecision));
            }
        }
        let view = self.game.view(self.human_access()?)?;
        let edits = plan_rearrange_edits(&view.layout, &request.operation)?;
        if edits.is_empty() {
            return Err(BindingError::Engine(EngineError::InvalidArgument));
        }

        self.prevalidate_rearrange_edits(&view, &edits)?;

        for edit in edits {
            self.apply_single_layout_edit(edit)?;
        }

        let visible_delta = self.visible_since(false)?;
        let updated_view = self.seat_view()?;
        Ok(StepResult {
            bot_steps: Vec::new(),
            visible_delta,
            view: updated_view,
        })
    }

    /// Trigger rules-deadline expiry (`漏打` fine once on own discard turn / `过` on response window).
    pub fn expire_human(
        &mut self,
        request: ExpireHumanRequest,
    ) -> Result<StepResult, BindingError> {
        self.record_current_human_boundary()?;
        let key = match request.key {
            Some(explicit) => explicit,
            None => self.current_human_key()?,
        };
        let obligation = match request.obligation {
            Some(ob) => ob,
            None => self.current_human_obligation(&key)?,
        };
        let human_access = self
            .access
            .get(self.human_seat)
            .ok_or(BindingError::Engine(EngineError::AccessDenied))?;
        let _transition = self
            .game
            .submit(human_access, Command::Expire { key, obligation })?;

        let bot_steps = if request.step_bots_after {
            self.run_bot_steps(request.max_bot_steps, false)?
        } else {
            Vec::new()
        };
        self.record_current_human_boundary()?;
        let visible_delta = self.visible_since(false)?;
        let view = self.seat_view()?;
        Ok(StepResult {
            bot_steps,
            visible_delta,
            view,
        })
    }

    /// Advance pending bot decisions (`TreeSearchBot` `初学者` opponents) deterministically.
    pub fn step_bots(&mut self, request: StepBotsRequest) -> Result<StepResult, BindingError> {
        let bot_steps = self.run_bot_steps(request.max_steps, request.auto_draw_human)?;
        self.record_current_human_boundary()?;
        let visible_delta = self.visible_since(false)?;
        let view = self.seat_view()?;
        Ok(StepResult {
            bot_steps,
            visible_delta,
            view,
        })
    }

    /// Multi-step `悔棋`: rewind to an earlier human decision boundary and fork a new branch,
    /// preserving the original branch and `practice_god_view_used` intact.
    pub fn undo(&mut self, request: UndoRequest) -> Result<StepResult, BindingError> {
        let target = self.resolve_undo_target(&request)?;
        let forked = fork_game_at(&self.game, target)?;
        self.game = forked;
        self.access = self.game.bind_seats();
        self.event_cursor = None;
        let (undo_points, current_undo_window) =
            reconstruct_undo_points(&self.game, self.human_seat)?;
        self.undo_points = undo_points;
        self.current_undo_window = current_undo_window;
        self.record_current_human_boundary()?;

        let visible_delta = self.visible_since(true)?;
        let view = self.seat_view()?;
        Ok(StepResult {
            bot_steps: Vec::new(),
            visible_delta,
            view,
        })
    }

    /// Export full local, archive, seat-projected, and saved-position JSONL via `ReplayJsonl`.
    pub fn export_replay(&self) -> Result<ExportReplayResponse, BindingError> {
        export_replay_bundle(&self.game, self.human_seat, self.practice_god_view_used)
    }

    fn human_access(&self) -> Result<&SeatAccess, BindingError> {
        self.access
            .get(self.human_seat)
            .ok_or(BindingError::Engine(EngineError::AccessDenied))
    }

    fn current_human_key(&self) -> Result<DecisionKey, BindingError> {
        match self.game.status() {
            GameStatus::Waiting(keys) => keys
                .into_iter()
                .find(|key| key.seat == self.human_seat)
                .ok_or(BindingError::NoPendingDecision),
            GameStatus::Finished(_) => Err(BindingError::NoPendingDecision),
        }
    }

    fn current_human_obligation(&self, key: &DecisionKey) -> Result<ObligationId, BindingError> {
        let human_access = self.human_access()?;
        let decision = self.game.decision(human_access, key.clone())?;
        Ok(decision.obligation)
    }

    fn human_layout_revision(&self) -> Result<u64, BindingError> {
        let snapshot = self.game.snapshot();
        snapshot
            .seat_states
            .get(self.human_seat.index())
            .map(|seat| seat.layout_revision)
            .ok_or(BindingError::Engine(EngineError::UnknownSeat))
    }

    fn prevalidate_rearrange_edits(
        &self,
        view: &mahjong_types::SeatView,
        edits: &[LayoutEdit],
    ) -> Result<(), BindingError> {
        simulate_rearrange_edits(&view.layout, edits)?;
        let snapshot = self.game.snapshot();
        let on_own_discard_turn =
            snapshot.phase == Phase::Discard && snapshot.turn == Some(self.human_seat);
        if on_own_discard_turn {
            if let Some(rem) = view.own.arrange_edits_remaining {
                if edits.len() > usize::from(rem) {
                    return Err(BindingError::Engine(EngineError::Impossible(
                        BlockReason::WrongPhase,
                    )));
                }
            }
            let key = self.current_human_key()?;
            let first = *edits
                .first()
                .ok_or(BindingError::Engine(EngineError::InvalidArgument))?;
            if let Ruling::Impossible(reason) =
                self.game
                    .classify(self.human_access()?, &key, &Action::Arrange(first))?
            {
                return Err(BindingError::Engine(EngineError::Impossible(reason)));
            }
        }
        Ok(())
    }

    fn apply_single_layout_edit(&mut self, edit: LayoutEdit) -> Result<(), BindingError> {
        let snapshot = self.game.snapshot();
        let on_own_discard_turn =
            snapshot.phase == Phase::Discard && snapshot.turn == Some(self.human_seat);
        let command = if on_own_discard_turn {
            let key = self.current_human_key()?;
            Command::Attempt {
                key,
                action: Action::Arrange(edit),
            }
        } else {
            let revision = self.human_layout_revision()?;
            Command::Rearrange {
                hand: HandId(snapshot.hand.0),
                branch: snapshot.branch,
                revision,
                edit,
            }
        };
        let human_access = self
            .access
            .get(self.human_seat)
            .ok_or(BindingError::Engine(EngineError::AccessDenied))?;
        let _transition = self.game.submit(human_access, command)?;
        Ok(())
    }

    fn run_bot_steps(
        &mut self,
        max_steps: Option<u32>,
        auto_draw_human: bool,
    ) -> Result<Vec<BotStepRecord>, BindingError> {
        let limit = max_steps
            .unwrap_or(MAX_AUTO_BOT_STEPS)
            .min(MAX_AUTO_BOT_STEPS);
        let mut steps = Vec::new();

        for _ in 0..limit {
            let GameStatus::Waiting(keys) = self.game.status() else {
                break;
            };
            if auto_draw_human && self.try_auto_draw_human(&keys)? {
                continue;
            }
            let Some(bot_key) = keys.into_iter().find(|key| key.seat != self.human_seat) else {
                break;
            };
            steps.push(self.execute_single_bot_key(bot_key)?);
        }
        Ok(steps)
    }

    fn try_auto_draw_human(&mut self, keys: &[DecisionKey]) -> Result<bool, BindingError> {
        if keys.len() != 1 {
            return Ok(false);
        }
        let Some(human_key) = keys.first().filter(|k| k.seat == self.human_seat) else {
            return Ok(false);
        };
        let decision = self
            .game
            .decision(self.human_access()?, human_key.clone())?;
        if decision.view().phase != Phase::Draw || decision.legal_actions() != [Action::Draw] {
            return Ok(false);
        }
        let human_access = self
            .access
            .get(self.human_seat)
            .ok_or(BindingError::Engine(EngineError::AccessDenied))?;
        let _t = self.game.submit(
            human_access,
            Command::Attempt {
                key: human_key.clone(),
                action: Action::Draw,
            },
        )?;
        Ok(true)
    }

    fn execute_single_bot_key(
        &mut self,
        bot_key: DecisionKey,
    ) -> Result<BotStepRecord, BindingError> {
        let seat = bot_key.seat;
        let access = self
            .access
            .get(seat)
            .ok_or(BindingError::Engine(EngineError::AccessDenied))?;
        let decision = self.game.decision(access, bot_key.clone())?;
        let raw_phase = decision.view().phase;
        let phase = derive_session_phase(
            raw_phase,
            &self.game.status(),
            Some(decision.legal_actions()),
        );

        let action = match self.bot_profile {
            BotProfile::BeginnerTreeSearch => {
                let input = decision.tree_search_input();
                let raw_choice = self.tree_bot.choose(&input)?;
                decision.meld_projection().restore(raw_choice)?
            }
            BotProfile::DrawDiscard => {
                let input = decision.draw_discard_input();
                self.draw_discard_bot.choose(&input)?
            }
        };
        let action_kind = action_kind_label(&action).to_owned();
        let submit_access = self
            .access
            .get(seat)
            .ok_or(BindingError::Engine(EngineError::AccessDenied))?;
        let _transition = self.game.submit(
            submit_access,
            Command::Attempt {
                key: bot_key,
                action,
            },
        )?;
        Ok(BotStepRecord {
            seat,
            phase,
            action_kind,
        })
    }

    fn build_human_decision(
        &self,
        status: &GameStatus,
    ) -> Result<Option<HumanDecisionSummary>, BindingError> {
        let GameStatus::Waiting(keys) = status else {
            return Ok(None);
        };
        let Some(key) = keys.iter().find(|k| k.seat == self.human_seat) else {
            return Ok(None);
        };
        let human_access = self.human_access()?;
        let decision = self.game.decision(human_access, key.clone())?;
        let mut punishable_attempts = Vec::new();
        for candidate in &decision.attempts {
            if let Ruling::Punishable(plan) = self.game.classify(human_access, key, candidate)? {
                punishable_attempts.push(PunishableAttempt {
                    action: candidate.clone(),
                    plan,
                });
            }
        }
        Ok(Some(HumanDecisionSummary {
            key: decision.key.clone(),
            obligation: decision.obligation,
            offered: decision.offered,
            legal_actions: decision.legal_actions().to_vec(),
            attempts: decision.attempts,
            punishable_attempts,
        }))
    }

    fn sample_legal_actions(&self, status: &GameStatus) -> Option<Vec<Action>> {
        let GameStatus::Waiting(keys) = status else {
            return None;
        };
        let key = keys
            .iter()
            .find(|k| k.seat == self.human_seat)
            .or_else(|| keys.first())?;
        let access = self.access.get(key.seat)?;
        let decision = self.game.decision(access, key.clone()).ok()?;
        Some(decision.legal_actions().to_vec())
    }

    fn record_current_human_boundary(&mut self) -> Result<(), BindingError> {
        let status = self.game.status();
        let GameStatus::Waiting(keys) = &status else {
            self.current_undo_window = None;
            return Ok(());
        };
        let Some(human_key) = keys.iter().find(|k| k.seat == self.human_seat) else {
            self.current_undo_window = None;
            return Ok(());
        };
        let window_key = (human_key.hand, human_key.branch, human_key.window);
        if self.current_undo_window == Some(window_key) {
            return Ok(());
        }
        let point = clean_boundary_point(&self.game)?;
        if self.undo_points.iter().any(|entry| entry.point == point) {
            self.current_undo_window = Some(window_key);
            return Ok(());
        }
        let decision = self
            .game
            .decision(self.human_access()?, human_key.clone())?;
        let phase = derive_session_phase(
            decision.view().phase,
            &status,
            Some(decision.legal_actions()),
        );
        let step_index = u32::try_from(self.undo_points.len()).unwrap_or(u32::MAX);
        self.undo_points.push(UndoPointSummary {
            point,
            phase,
            step_index,
        });
        self.current_undo_window = Some(window_key);
        Ok(())
    }

    fn resolve_undo_target(&self, request: &UndoRequest) -> Result<ReplayPoint, BindingError> {
        if let Some(explicit) = request.point {
            return Ok(explicit);
        }
        let steps = request.steps.unwrap_or(1);
        if steps == 0 {
            return Err(BindingError::InvalidConfig(
                "undo steps must be >= 1".to_owned(),
            ));
        }
        let current_boundary = clean_boundary_point(&self.game)?;
        let active_window = match self.game.status() {
            GameStatus::Waiting(keys) => keys
                .into_iter()
                .find(|k| k.seat == self.human_seat)
                .map(|k| (k.hand, k.branch, k.window)),
            GameStatus::Finished(_) => None,
        };
        let exclude_last_window =
            active_window.is_some() && active_window == self.current_undo_window;
        let last_idx = self.undo_points.len().checked_sub(1);
        let eligible: Vec<&UndoPointSummary> = self
            .undo_points
            .iter()
            .enumerate()
            .filter(|(idx, entry)| {
                entry.point != current_boundary && !(exclude_last_window && Some(*idx) == last_idx)
            })
            .map(|(_, entry)| entry)
            .collect();
        if eligible.len() < steps {
            return Err(BindingError::NothingToUndo);
        }
        let target_idx = eligible.len() - steps;
        eligible
            .get(target_idx)
            .map(|entry| entry.point)
            .ok_or(BindingError::NothingToUndo)
    }
}

#[cfg(test)]
mod tests {
    use crate::fixtures::{list_fixtures, load_fixture};
    use crate::wire::LoadFixtureRequest;

    #[test]
    fn all_fixtures_conserve_tiles_and_ledger() {
        for summary in list_fixtures() {
            let session = load_fixture(&LoadFixtureRequest {
                fixture_id: summary.id.clone(),
                seed: None,
                preset_id: None,
            })
            .unwrap_or_else(|err| panic!("fixture {} failed: {err}", summary.id));
            session
                .game
                .verify_tile_conservation()
                .unwrap_or_else(|err| panic!("tile conservation in {}: {err}", summary.id));
            session
                .game
                .verify_ledger_conservation()
                .unwrap_or_else(|err| panic!("ledger conservation in {}: {err}", summary.id));
        }
    }
}
