# Shared Rust game engine

**Design status.** This contract covers deterministic simulation, engine tests and training self-play. The same deal and ordered inputs must produce the same game events, seat observations and 金豆 transfers on every host.

See the [source review and regression cases](engine-source-review.md) behind the visibility, claim and replay contracts.

## Responsibilities

| Component | Owns |
| --- | --- |
| Rust rules core | Resolved rules, fixed wall, physical tile ownership, decision windows, attempted actions, call priority, penalties, wins, settlement and replay |
| Rust seat access | Bind each recipient to one seat, project its visible history and build its decision input before dispatch |
| Rust replay module | Versioned JSONL serialization and deserialization, replay positions, snapshots and branches |
| Game runner | Seat controllers, routing replies, tracking deadlines, detecting stalled workers and saving diagnostics |
| Bot | Choosing one attempt from its seat’s observation and candidate list |

Each call to the core executes a bounded, synchronous transition. The core never reads a clock or invokes a controller. Identical commands have identical consequences regardless of their source.

The [host assigns seats](architecture.md#seat-assignment). The core requires no human seat. Headless tests can run four [tree-search bots](tree-search-bot.md) and self-play can run four seats sharing one policy. Three-seat rulesets use the same interface. A winner who leaves active play in 血战到底 never blocks the remaining seats.

## Proposed Rust API

The trusted runner calls `Game::start`, binds seats, reads pending decisions and calls `Game::submit` for each reply. It keeps the game handle and all seat bindings private. A bot receives one seat’s input and returns one action. It cannot inspect the game or mutate the wall.

### File map

Proposed paths are relative to the repository root. Each crate’s `src/lib.rs` re-exports its public types. The sketches below omit method bodies, derives and supporting value types. Collections describe the logical API and leave the GPU memory layout open.

| File under `crates/mahjong-core/src/` | Main types | Public methods |
| --- | --- | --- |
| `rule.rs` | `Rule`, `RuleId`, `Clause`, `Hook`, `Predicate`, `Effect`, `HandPattern` | Value types |
| `adjudication.rs` | `Ruling`, `BlockReason`, `ViolationPlan`, `Penalty`, `Recovery` | `Game::classify` |
| `rule_dsl.rs` | `RuleParser`, `ParseError` | `RuleParser::parse` |
| `ruleset.rs` | `Ruleset`, `RuleChange`, `ResolvedRuleset`, `SeatCount`, `RuleError` | `Ruleset::resolve`, `ResolvedRuleset::rules`, `seat_count`, `features` |
| `tile.rs` | `TileKind`, `TileRef`, `Meld`, `Kong` | Value types |
| `arrangement.rs` | `HandLayout`, `LayoutEdit`, `SortPlan`, `EditOrigin`, `ArrangementMode`, `ArrangementView`, `VisibleMovement` | `HandLayout::edits` |
| `state.rs` | `GameConfig`, `Phase`, `GameStatus` | Value types. Full hand and wall state stay private. |
| `access.rs` | `SeatAccess` | `Game::bind_seats` |
| `view.rs` | `SeatView`, `PublicSeat`, `VisibleMeld`, `VisibleDiscard`, `VisibleEvent`, `SeatCursor`, `SeatDelta` | `Game::view`, `visible_since` |
| `input.rs` | `PolicyInput`, `DiscardView`, `DiscardMode`, `DrawDiscardInput`, `TreeSearchInput`, `SeatScoringContext` | `Decision::policy_input`, `draw_discard_input`, `tree_search_input` |
| `claims.rs` | `ClaimSource`, `OfferedTile`, `Resolution` | Value types. The pending tile and private replies stay inside the core. |
| `action.rs` | `Action`, `DecisionKey`, `Decision`, `Command` | `Decision::legal_actions` |
| `game.rs` | `Game`, `Transition`, `EngineError` | `Game::start`, `status`, `ruleset`, `decision`, `submit` |
| `event.rs` | `Event`, `EventKind`, `Violation` | Full events stay private to the host |
| `scoring.rs` | `WinInput`, `WinSource`, `DrawCause`, `WinScore`, `ScoreError` | `ResolvedRuleset::score_win` |
| `settlement.rs` | `Transfer`, `Settlement` | Value types. Only committed transitions update balances. |
| `replay.rs` | `Snapshot`, `FullRecord`, `ReplayPoint` | `Game::snapshot`, `restore`, `replay`, `fork`, `resume_from` |
| `replay/jsonl.rs` | `ReplayJsonl`, `HistoryError`, `SavedPosition` | `ReplayJsonl::write_events`, `read_local`, `write_game`, `read_game`, `write_seat`, `read_seat`, `write_position`, `read_position` |

| File under `crates/mahjong-runner/src/` | Main types | Public methods |
| --- | --- | --- |
| `controller.rs` | `Controller`, `Bot` | `Bot::choose` |
| `runner.rs` | `Runner`, `RunMode`, `Dispatch`, `RunError` | `Runner::new`, `game`, `dispatch`, `reply`, `expire`, `retry` |
| `watchdog.rs` | `RunLimits`, `TimeoutInfo` | `Runner::check_progress` |

### Rules and rulesets

A **`Rule`** defines one reusable mechanic. 定缺 requires a missing-suit choice and restricts discards and wins. 血战到底 retires winners and determines when play ends. A **`Ruleset`** names and versions a collection of rules, such as [四川麻将](../product/rulesets.md#四川麻将-example). The same rule can belong to many rulesets.

```rust
// rule.rs
pub struct Rule { pub id: RuleId, pub clauses: Vec<Clause> }
pub struct Clause { pub hook: Hook, pub when: Predicate, pub effect: Effect }
pub enum Predicate {
    Always, Otherwise, Fact(Fact), Matches(HandPattern), Not(Box<Predicate>),
    All(Vec<Predicate>), Any(Vec<Predicate>),
}
// Representative hooks and effects
pub enum Hook {
    Setup, Opening, Attempt(ActionKind), Restrict(ActionKind), CheckShape, CheckWin, ScoreWin,
    WinsResolved, AfterRetirement, ObligationExpired, Settlement,
}
pub enum Effect {
    Legal, Impossible, Punish(ViolationCode, Penalty, Recovery),
    Award(PatternId, AwardValue), AdjustKong(KongPaymentRule),
    SetSeatCount(SeatCount), RequireMissingSuit, AcceptShape, DenyWin, RetireWinners, EndHand,
}

// rule_dsl.rs
impl RuleParser {
    pub fn parse(source: &str) -> Result<Rule, ParseError>;
}

// ruleset.rs
pub enum SeatCount { Three, Four }
pub struct Ruleset {
    pub id: RulesetId, pub version: RulesetVersion, pub name: String,
    pub rules: Vec<Rule>, pub allowed_changes: ChangePolicy,
}
pub enum RuleChange { Set(Rule), Remove(RuleId) }
impl Ruleset {
    pub fn resolve(&self, changes: &[RuleChange]) -> Result<ResolvedRuleset, RuleError>;
}
pub struct ResolvedRuleset {
    id: RulesetId, version: RulesetVersion, rules: Vec<Rule>,
    setup: SetupRules, actions: ActionRules, winning: WinRules,
    scoring: ScoringRules, payments: PaymentRules, continuation: EndRules,
}
impl ResolvedRuleset {
    pub fn rules(&self) -> &[Rule];
    pub fn seat_count(&self) -> SeatCount;
    pub fn features(&self) -> RuleFeatures;
}
```

Construct `Rule` values directly in Rust or parse the [rule language](rule-language.md). Both paths use the same validator. Resolve changes atomically before dealing. Reject duplicate IDs, forbidden changes, missing prerequisites and incompatible effects. For 四川麻将, replacing 血战到底 with 血流成河 leaves 定缺 intact. Enabling both continuation rules fails.

`ResolvedRuleset` is the immutable runtime form of that same ruleset. Its six sections index the validated rules. Save the exact resolved definitions and versions for replay. Give the model the effective rule features. Regional names and IDs serve as metadata only. A seat’s `Action::ChooseMissingSuit` records its choice for this hand, leaving the rule unchanged.

`ResolvedRuleset::features()` exposes a versioned description of the public rules. Derive it before dealing, independently of the wall and hands. The [feature contract](rule-language.md#rules-for-the-playing-model) applies to both DSL and Rust definitions. Seat-specific facts and available attempts remain separate inputs.

### Seat count

One setup rule defines the number of players. `Ruleset::resolve` requires exactly one `SetSeatCount` effect and freezes it in `SetupRules`. `Game::start` requires that many distinct starting seats and a dealer among them. Return `InvalidConfig` before dealing on a mismatch. Use `game.ruleset().seat_count()` for the original table size and include it in `RuleFeatures`.

Only assigned seats participate in turn order, claims, payments and observations. A three-player game has three seats. A four-player 血战到底 game still has four after a winner retires. `PublicSeat::active` changes independently. Retired seats retain their recorded hands and balances. Payment rules specify whether recipients include retired seats.

### Game state

```rust
// state.rs
pub struct GameConfig {
    pub id: GameId,
    pub ruleset: ResolvedRuleset,
    pub seats: Vec<StartingSeat>,
    pub sorting: SeatMap<SortPlan>,
    pub dealer: SeatId,
    pub seed: ShuffleSeed,
}
pub enum Phase { Setup, Draw, Discard, DiscardClaims, RobKong, Settlement }
pub enum GameStatus { Waiting(Vec<DecisionKey>), Finished(GameResult) }

// arrangement.rs
pub enum SortPlan { Manual, OpeningOnly, Automatic, PolicyWithFallback }
pub enum EditOrigin { Automatic, Voluntary }
pub struct HandLayout { pub rows: Vec<Vec<SeatTileId>> }
pub enum LayoutEdit {
    Move { tile: SeatTileId, row: u8, gap: u8 },
    Split { after: SeatTileId },
    Merge,
}
impl HandLayout {
    pub fn edits(&self) -> Vec<LayoutEdit>;
}
pub enum ArrangementMode { Hidden, LayoutOnly, WithMoves }
pub enum ArrangementView {
    Hidden, LayoutOnly(VisibleLayout),
    WithMoves { layout: VisibleLayout, moves: Vec<VisibleMovement> },
}

// tile.rs and view.rs
pub struct TileRef { pub handle: SeatTileId, pub kind: TileKind }
pub struct PublicSeat {
    pub seat: SeatId, pub active: bool, pub score: NativeScore,
    pub concealed_count: u8, pub melds: Vec<VisibleMeld>, pub discards: Vec<VisibleDiscard>,
    pub revealed: Vec<RevealedTile>,
}
pub struct SeatView {
    pub seat: SeatId, pub phase: Phase, pub dealer: SeatId, pub turn: Option<SeatId>,
    pub hand: Vec<TileRef>, pub drawn: Option<SeatTileId>, pub own: SeatRestrictions,
    pub layout: HandLayout, pub others: SeatMap<ArrangementView>,
    pub table: Vec<PublicSeat>, pub remaining: u16, pub history: Vec<VisibleEvent>,
}
```

`Game` owns the resolved rules, current hand, fixed wall and cursors, physical tile locations, active seats, pending responses, ledger and replay position. Only the trusted host holds `GameConfig` and full events. `drawn` references a tile already in `hand`. Seat-local handles distinguish identical copies without exposing wall identity. Apply the ruleset’s information rules to every seat observation, including concealed 杠.

### Seat access and bot inputs

**东 can see 西’s public discards and exposed melds. 东 cannot request 西’s private hand, even during 西’s turn.** Rust derives visibility from the recipient’s seat and the rules in force at the current event. The turn owner determines who acts. It never determines who receives another player’s private information.

```rust
// access.rs
pub struct SeatAccess { session: SessionBinding, seat: SeatId }
impl Game {
    pub fn bind_seats(&mut self) -> SeatMap<SeatAccess>;
}

// view.rs
pub struct SeatCursor { scope: ProjectionScope, offset: usize }
pub struct SeatDelta { pub events: Vec<VisibleEvent>, pub next: SeatCursor }
pub enum VisibleEvent {
    OwnDeal(Vec<TileRef>), PublicDeal { seat: SeatId, count: u8 },
    OwnDraw(TileRef), OtherDraw { seat: SeatId, revealed: Option<TileKind> },
    Offered(OfferedTile), Arranged(VisibleMovement), Public(PublicFact), Private(OwnFact),
}
impl Game {
    pub fn view(&self, access: &SeatAccess) -> Result<SeatView, EngineError>;
    pub fn visible_since(&self, access: &SeatAccess, after: Option<&SeatCursor>)
        -> Result<SeatDelta, EngineError>;
}

// input.rs
pub enum DiscardMode { OrderedBySeat, Pooled }
pub enum DiscardView {
    OrderedBySeat {
        piles: SeatMap<Vec<VisibleDiscard>>,
        history: Option<Vec<VisibleEvent>>,
    },
    Pooled { counts: TileCounts, coverage: Coverage },
}
pub struct PolicyInput {
    pub rule_features: RuleFeatures, pub hand: Vec<TileRef>,
    pub layout: HandLayout, pub others: SeatMap<ArrangementView>,
    pub drawn: Option<SeatTileId>, pub own: SeatRestrictions,
    pub table: TableFacts, pub discards: DiscardView,
    pub offered: Option<OfferedTile>, pub attempts: Vec<Action>,
}
pub struct DrawDiscardInput {
    pub drawn: Option<SeatTileId>, pub legal: Vec<Action>,
}
pub struct TreeSearchInput {
    pub hand: Vec<TileRef>, pub drawn: Option<SeatTileId>, pub melds: Vec<Meld>,
    pub own: SeatRestrictions, pub scoring_context: SeatScoringContext,
    pub rule_features: RuleFeatures, pub phase: Phase,
    pub offered: Option<OfferedTile>, pub legal: Vec<Action>,
}
impl Decision {
    pub fn policy_input(&self, mode: DiscardMode, arrangements: ArrangementMode) -> PolicyInput;
    pub fn draw_discard_input(&self) -> DrawDiscardInput;
    pub fn tree_search_input(&self) -> TreeSearchInput;
}
```

- **Bind once per live instance.** Only the trusted host holds `Game`. It binds each controller to one engine-issued `SeatAccess`. The fields are private. No public constructor or deserializer exists. A seat ID, decision key or recorded game ID confers no access. Rebinding, restore, replay, fork and mid-hand resume invalidate old bindings for the new instance. Never persist bindings or include them in deterministic state.
- **Check before lookup.** `view` derives its recipient solely from the binding. For `decision`, `classify` and `submit`, first verify the binding belongs to this instance and agrees with the key’s seat. A mismatch returns `AccessDenied` before looking up the requested decision or inspecting tiles. The response is identical whether 西 has a pending decision or not. No game event, penalty, consumed obligation or change to balances occurs.
- **Project inside Rust.** Build a fresh, owned input from the recipient’s hand, permitted observations and resolved rules. At each event include only facts already revealed to that seat. A hidden draw can change a count without disclosing its face. Project concealed 杠 and transparent tiles according to the ruleset. A later reveal never rewrites earlier evidence. Use seat-local handles and visible ordering. Exclude wall IDs, seeds, gaps in hidden event sequences, other seats’ pending replies and their private restrictions.
- **Send data only.** The bot receives `&PolicyInput`, `&DrawDiscardInput` or `&TreeSearchInput` and returns `Action`. No input carries a game reference, seat binding, dispatch key, lookup callback, full event, snapshot or replay reader. A bot cannot select a recipient or request another seat’s input. The tree-search bot gets only scoring facts permitted by its hand-only contract. Shared policy weights never imply shared per-seat history or inference state.

For two positions with identical evidence for 东, the engine must produce identical inputs for 东, including offered tiles, candidate order, legal subset and masks. This also applies to all four model heads during self-play, evaluation and resumed games. Enforce this when [validating rule predicates](rule-language.md#visibility-of-rule-facts). Keep hidden settlement checks inside the core. A policy may infer a wait from visible play. The bot can verify its inference only when the rules reveal the relevant evidence.

### Discard visibility

Before dispatch, test whether two histories compatible with the supplied evidence change a restriction such as 振听 or 漏胡. Only use a restriction the observer independently knows. For a photo, request that missing fact or limit advice to shared facts. For pooled training, exclude ambiguous decisions unless the restriction is independently supplied. Never expose the answer through a missing attempt, ordering, flag or legal label. Keep full rulings in the engine.

The trusted runner projects the authorized seat view into [one of two discard representations](../training/playing-model.md#two-ways-to-observe-discards). The required enum prevents providing both or neither. `TableFacts` holds the phase, seat, melds and other known public facts without discard lists, raw events or history-derived identifiers. Only the ordered variant can carry observed history. In pooled mode use tile counts by kind and mark coverage complete or partial. Omit ownership, order and linked movements before sending the payload to any head.

Preserve the full event log in the trusted engine for rule checks and replay. Reducing the evidence changes neither the engine’s rulings nor the original record. A confirmed empty pile is valid at the start of play. Missing evidence cannot be represented as a confirmed empty pile.

### Tile arrangement

Rust owns the order of each concealed hand. A seat can rearrange at any time in live play. This never grants permission to see another hand or edit a frozen response. A layout references each held tile exactly once, including the separate draw. Deal into one row. Append draws at the right of the last row. Moving the draw preserves its `drawn` identity. Remove played copies from their slots, preserve the other tiles’ order and drop empty rows. Exposed sets stay outside the layout.

Every active seat may arrange during live play, including outside its turn. `Action::Arrange` is an optional action while the seat owes a discard. Enumerate a single tile insertion (destination gap measured after removal), a split at an interior gap or a merge in row order. Allow a move into an empty second row. Reject no-ops, a third row, invalid gaps and foreign handles without changing state. Validate the final layout against the same physical hand. A successful edit records one `Arranged` event and issues a fresh decision key for the same seat and obligation. Preserve the deadline, draw cause, win eligibility, waits, balances and wall. It cannot pass, discard, open a claim or consume a post-杠 opportunity.

When an active seat has no discard obligation, `Command::Rearrange` uses the same validator and event. Bind it to the active seat, current hand, branch and layout revision. Advance the layout revision on every order or membership change, including draws and discards. Reject stale or duplicate edits. Keep already dispatched observations frozen, including the entire simultaneous claim window. Project the latest layout at the next decision boundary. This command cannot answer a pending decision. The runner accepts only dispatched attempts from a neural controller.

**Observation.** The trusted runner selects permitted arrangement evidence independently of discard mode. Always include the actor’s own layout. For opponents, project only visible slots and rule-revealed faces. A requested mode can only narrow the evidence allowed by the table and available from the source. A visible movement describes a seat and the observable change in rows and slots. Never send opponents’ private handles, hidden faces or internal sort keys. When disabled, strip positional evidence from every input including event history. With pooled discards, omit movements or links that could reconstruct discard attribution or order. A static layout remains possible.

### Visible event history

Build the visible events from a list of permitted fields, using one projector for live play, replay and saved-position restoration. Store a physical tile once even when multiple seats refer to it. The authorized recipient sees its own initial hand, draw and replacement draw. Others normally see only the seat and count change. `OtherDraw.revealed` is populated only when a rule explicitly exposes that tile. For 换三张, each seat learns what it sent and received. Reveal other exchanges and 定缺 declarations only as prescribed by the ruleset.

`visible_since` is an optional read-only optimization for the trusted runner. `None` starts at the beginning of the current hand. The cursor counts visible events only and is scoped to the session, hand, branch and recipient. Reject mismatched cursors. Repeating the same read at a frozen boundary yields the same events. Advance the caller’s cursor only after successful delivery. After a fork or restore, rebuild from the selected prefix. Concatenated deltas must equal `SeatView.history`. The model still gets the complete allowed context for each decision and never receives a cursor.

### Decisions and submission

```rust
// action.rs
pub struct DecisionKey {
    pub game: GameId, pub hand: HandId, pub branch: BranchId,
    pub window: WindowId, pub seat: SeatId, pub decision: DecisionId,
}
pub enum Action {
    Exchange([SeatTileId; 3]), ChooseMissingSuit(Suit), Draw, Discard(SeatTileId),
    Chi(Option<[SeatTileId; 2]>), Pong(Option<[SeatTileId; 2]>), Kong(Kong), Win, Pass, Riichi(SeatTileId),
    Declare(Declaration), Arrange(LayoutEdit), EndTurn,
}
// tile.rs
pub enum Kong { Unspecified, Open([SeatTileId; 3]), Concealed([SeatTileId; 4]), Added(MeldId, SeatTileId) }

// claims.rs
pub enum ClaimSource { Discard, AddedKong, ConcealedKong, Declaration(DeclarationKind) }
pub struct OfferedTile { pub source: ClaimSource, pub from: SeatId, pub kind: Option<TileKind> }
pub enum Resolution { Unclaimed, Meld(SeatId, MeldKind), Wins(Vec<SeatId>) }

// adjudication.rs
pub enum Ruling { Impossible(BlockReason), Legal, Punishable(ViolationPlan) }
pub enum BlockReason { UnsupportedAction, WrongPhase, RestrictedBy(RuleId) }
pub struct ViolationPlan {
    pub rule: RuleId, pub code: ViolationCode,
    pub penalty: Penalty, pub recovery: Recovery,
}
pub struct Penalty {
    pub payer: Payer, pub recipients: Recipients, pub amount: AmountFormula,
    pub timing: PaymentTiming,
}
pub enum Recovery { RetrySameObligation, ForfeitClaim, EndHand }
impl Game {
    pub fn classify(&self, access: &SeatAccess, key: &DecisionKey, action: &Action)
        -> Result<Ruling, EngineError>;
}

// action.rs
pub struct Decision {
    pub key: DecisionKey, pub obligation: ObligationId,
    pub offered: Option<OfferedTile>, pub attempts: Vec<Action>,
    legal: Vec<Action>, view: SeatView, rule_features: RuleFeatures,
}
impl Decision {
    pub fn legal_actions(&self) -> &[Action];
}
pub enum Command {
    Attempt { key: DecisionKey, action: Action },
    Rearrange { hand: HandId, branch: BranchId, revision: u64, edit: LayoutEdit },
    Expire { key: DecisionKey, obligation: ObligationId },
}

// game.rs
pub struct Game {
    id: GameId, ruleset: ResolvedRuleset, branch: BranchId, hand: HandState,
    session: SessionBinding, // Runtime only, excluded from snapshots and replay
    seats: Vec<SeatState>, window: Option<DecisionWindow>,
    ledger: Ledger, cursor: ReplayPoint, shuffle: ShuffleState,
}
pub struct Transition { pub events: Vec<Event>, pub status: GameStatus }
pub enum EngineError {
    InvalidConfig, UnknownSeat, AccessDenied, StaleDecision, DuplicateReply,
    Impossible(BlockReason), InvalidArgument, InvalidCursor, NoProgress, InvalidRecord,
}
impl Game {
    pub fn start(config: GameConfig) -> Result<(Self, Transition), EngineError>;
    pub fn status(&self) -> GameStatus;
    pub fn ruleset(&self) -> &ResolvedRuleset;
    pub fn decision(&self, access: &SeatAccess, key: DecisionKey)
        -> Result<Decision, EngineError>;
    pub fn submit(&mut self, access: &SeatAccess, command: Command)
        -> Result<Transition, EngineError>;
}
```

Both `start` and `submit` include forced steps up to the next decision boundary. A single window may have several outstanding keys. Freeze the seat views while collecting simultaneous replies. Only the runner sees who is still pending. Bind each submission to its assigned seat before it reaches the core.

| East submits | Return from `submit` | What changes |
| --- | --- | --- |
| 西’s decision key under 东’s binding | `Err(AccessDenied)` | Nothing. No information about 西’s decision. |
| Legal discard | `Ok(Transition)` | Move the tile and open any response window. |
| `Action::Pong(None)` during East’s own discard decision | `Ok(Transition)` | Emit 错碰 and transfers. Reissue East’s decision under the same obligation. |
| The same reply again | `Err(DuplicateReply)` | Nothing. |
| A reply from a superseded branch | `Err(StaleDecision)` | Nothing. |

The runner retains the key for routing. The core constructs each `Decision` with the frozen view of the authorized seat. A trained bot sees the ordered attempt list, including permitted mistakes. Both algorithmic bots choose from the legal subset. Only the runner may submit `Expire`.

`Chi(None)`, `Pong(None)` and `Kong(Unspecified)` represent bare declarations when the rules allow a mistaken call with no valid combination. When several combinations are legal, enumerate each as a distinct action and require explicit tile arguments.

### Claims and tile ownership

**Resolve one complete window.** Freeze eligible seats, offers, balances and penalty recipients at opening. Collect replies privately. Independently classify all responses before resolving legal wins and lower-priority claims. For the practice edition apply legal results first, then fines and recovery against the frozen recipients, then retirement and terminal settlement. Publish one ordered result. Never cancel a valid 胡 because a false 碰 arrived earlier. Reject conflicting recovery rules without explicit precedence. Reverse arrival order and restore after one private reply in tests. Require the same transfers and public result.

**Tile choices.** If the hand contains one red and two ordinary fives and another ordinary five is offered, expose either two ordinary tiles or the red and an ordinary tile. Preserve both outcomes. Combine alternatives only when rules, retained hand and observable movements are identical. Keep a stable mapping to the chosen physical copies for execution and replay.

1. **Open one window.** A discard or robbable declaration creates a single pending offer tied to one physical tile. Its projected description carries the source and only the face allowed by the rules. Keep the internal offer and physical tile ID private. Avoid any visible event or flag that reveals whether another seat has a legal response. Generate each eligible seat’s alternatives independently from the same position. If a seat may both 胡 and 碰, keep both choices. Resolve priority after collecting replies. Keep the list of responders private.
2. **Commit one resolution.** Apply the ruleset’s priority, seat order and multiple-win policy. A claimed discard leaves the river but stays in history. For 一炮多响, store the winning tile once and reference it from each winner’s scoring input. Compute all awards against the same pre-resolution active seats. Retire winners together, check the end condition, then choose the next active seat by the continuation rule.
3. **Defer 补杠.** Reserve the fourth tile while the original 碰 remains intact. Other seats may see the offered tile during 抢杠胡. They cannot see the declarer’s unrelated last draw. If robbed, consume the offer as the winning tile and leave the 碰 unchanged. Otherwise complete the 杠, apply the configured payments and draw one replacement. Never expose a provisional payment or consume a replacement before resolution.

Store the pending tile, source, original meld reference and outstanding replies in a private snapshot. A normal restore preserves submitted replies. To train or branch before simultaneous choices, return to the opening boundary of the entire window before collecting any reply.

### Events, scoring and replay

```rust
// event.rs
pub struct Event {
    pub sequence: EventId, pub hand: HandId, pub branch: BranchId,
    pub cause: Option<DecisionKey>, pub kind: EventKind,
}
pub struct Violation {
    pub offender: SeatId, pub plan: ViolationPlan, pub obligation: ObligationId,
}
pub enum EventKind {
    HandStarted(Deal), BranchStarted(ReplayPoint), Attempted(Action), Expired(ObligationId), Violation(Violation),
    Arranged { seat: SeatId, edit: LayoutEdit, revision: u64, origin: EditOrigin },
    KongCompleted(KongRecord), FlowerExposed(FlowerRecord),
    Drawn(Draw), Discarded(Discard), ClaimOpened(PendingOffer),
    ClaimsResolved(Resolution), Melded(Meld),
    Won(WinScore), Paid(Transfer), HandSettled(Settlement), GameEnded(GameResult),
}

// settlement.rs
pub struct Transfer {
    pub from: Account, pub to: Account, pub reason: PaymentReason,
    pub native: NativeAmount, pub beans: ExactRatio,
}

// scoring.rs
pub enum DrawCause {
    Ordinary, KongReplacement(EventId), FlowerReplacement(EventId),
    OtherReplacement(EventId),
}
pub enum WinSource {
    SelfDraw { draw: EventId, cause: DrawCause },
    Discard { discard: EventId, from: SeatId },
    RobKong { offer: EventId, from: SeatId },
    Other(WinOrigin),
}
pub struct WinInput {
    pub hand: CompletedHand, pub source: WinSource, pub context: ScoringContext,
}
pub struct WinScore {
    pub patterns: Vec<PatternAward>, pub native_gain: NativeAmount,
    pub gold_beans: ExactRatio,
}
pub enum ScoreError { InvalidHand, IneligibleWin, InvalidContext }
impl ResolvedRuleset {
    pub fn score_win(&self, input: &WinInput) -> Result<WinScore, ScoreError>;
}

// replay.rs
impl Game {
    pub fn snapshot(&self) -> Snapshot;
    pub fn restore(snapshot: Snapshot) -> Result<Self, EngineError>;
    pub fn replay(record: &FullRecord, at: ReplayPoint) -> Result<Self, EngineError>;
    pub fn fork(&self, branch: BranchId) -> Result<(Self, Transition), EngineError>;
    pub fn resume_from(start: &SavedPosition, id: GameId) -> Result<Self, EngineError>;
}
```

`score_win` prices one completed hand. Supply the winning tile once, declared melds, win source and the facts required by the ruleset, including dealer and active payers. Validate the hand and eligibility, apply scoring combinations and caps, and return the winner’s total [金豆 value](../product/rulesets.md#from-a-winning-hand-to-金豆) across all payers. An invalid win returns an error. The reference win earns 100 金豆.

Settlement commits the corresponding payer transfers exactly once. Their sum must match the quoted win. Account separately for 杠, deposits, refunds and penalties. A ruleset can require a specific check such as 听牌 at wall exhaustion for 查叫. That check belongs to settlement.

### Win circumstances

The engine derives `WinSource` from the winning tile’s event. A player submits `Action::Win`. Only the engine determines whether that means 杠上花, 杠上炮, 抢杠胡 or another [circumstance](../product/rulesets.md#win-circumstances-and-杠-payments). Store the direct cause on every draw, including replacements, and link each discard or added-kong offer to the preceding turn action. Record wall exhaustion separately. A last-tile win can satisfy more than one condition.

`ScoringContext` carries the relevant event chain and end-of-wall facts. Validate actor, tile, branch and timing before applying awards. A completed 杠 authorizes one replacement. A robbed offer never becomes a completed 杠. For consecutive 杠, each replacement references its own completed 杠. A later 补花 has a distinct cause. Close the post-杠 opportunity after the corresponding claim window resolves. Retrying the same obligation leaves the causal links intact.

Keep the scoring award separate from settlement of the linked 杠. If a payment was already booked, issue a linked adjustment exactly once. Never overwrite the original transfer. Resolve multiple winners together before assigning any shared proceeds.

### JSONL history and saved positions

The Rust replay module owns both directions of the [牌谱 format](game-history.md#file-format). The host supplies streams, durable storage, compression and archive indexes. `Game::submit` performs no file I/O. A `FullRecord` preserves history across branches. A `Snapshot` captures one exact state and its replay cursor.

```rust
// replay/jsonl.rs
use std::io::{BufRead, Write};

pub struct SavedPosition {
    pub source: RecordRef, pub at: ReplayPoint, pub snapshot: Snapshot,
}
pub enum HistoryError {
    Io, InvalidLine(u64), UnsupportedVersion, MissingDefinition,
    WrongView, BrokenSequence, InvalidPosition,
}
impl ReplayJsonl {
    pub fn write_events(out: &mut impl Write, events: &[Event]) -> Result<(), HistoryError>;
    pub fn read_local(meta: &GameMeta, src: impl BufRead) -> Result<FullRecord, HistoryError>;
    pub fn write_game(out: &mut impl Write, record: &FullRecord,
                      catalog: &ArchiveCatalog) -> Result<(), HistoryError>;
    pub fn read_game(src: &mut impl BufRead, catalog: &ArchiveCatalog)
        -> Result<Option<FullRecord>, HistoryError>;
    pub fn write_seat(out: &mut impl Write, record: &FullRecord, seat: SeatId)
        -> Result<(), HistoryError>;
    pub fn read_seat(src: &mut impl BufRead) -> Result<Option<SeatRecord>, HistoryError>;
    pub fn write_position(out: &mut impl Write, start: &SavedPosition) -> Result<(), HistoryError>;
    pub fn read_position(src: &mut impl BufRead) -> Result<Option<SavedPosition>, HistoryError>;
}
```

- **Local play.** Append committed events from each transition, including the opening deal and forks. Combine `game.json` metadata with `events.jsonl` through `read_local`. Use `Game::replay` to reach a decision boundary. A fork preserves the parent branch and issues new decision keys.
- **Archives.** Write and read one full game per line using the archive’s versioned definitions. The trusted archive reader alone selects an authorized export seat. `write_seat` uses the same per-event visibility rules as live play. No archive API is exposed to a bot. `SeatRecord` cannot restore the full game.
- **Mid-hand starts.** Replay to just before a decision, snapshot once and serialize a [saved position](game-history.md#positions-for-future-training). `Game::restore` resumes the same game. `Game::resume_from` creates a new game ID with fresh decision keys and the same pending obligations, seat count, active seats, balances, wall and seat-visible history. Keep the source reference for replay. Exclude the original continuation.
- **Reading.** Each single-record reader consumes one line. `Ok(None)` means clean end of stream. Reject malformed or truncated records, inconsistent seat assignments, unsupported versions and missing references. Never treat a corrupt record as a new deal.

### Runner and bot interface

The runner supports two [algorithmic bots](../training/playing-model.md#three-stage-opponent-curriculum). `DrawDiscardBot` plays 摸啥打啥 in stage 1. `TreeSearchBot` powers 初学者, engine tests and stage 2. The runner selects the corresponding input type. Both return an `Action` through the same interface as neural seats.

```rust
// controller.rs
pub enum Controller { Human, Bot(BotId) }
pub trait Bot<Input> {
    fn choose(&self, input: &Input) -> Result<Action, BotError>;
}

// runner.rs and watchdog.rs
pub enum RunMode { Play, EngineTest, SelfPlay, Evaluation }
pub struct RunLimits {
    pub bot_timeout: Duration, pub response_limit: Duration,
    pub max_attempts_per_obligation: u32,
}
pub struct SeatRequest {
    pub view: SeatView, pub offered: Option<OfferedTile>, pub attempts: Vec<Action>,
}
pub enum Request {
    Human(SeatRequest), Policy(PolicyInput),
    DrawDiscard(DrawDiscardInput), TreeSearch(TreeSearchInput),
}
pub struct Dispatch {
    pub id: DispatchId, pub key: DecisionKey, pub controller: Controller, pub request: Request,
}
pub enum RunError {
    InvalidSeats, StaleDispatch, BotDecisionTimeout(TimeoutInfo), NoProgress,
    BotFailed(BotError), Engine(EngineError),
}
impl Runner {
    pub fn new(game: Game, mode: RunMode, seats: SeatMap<Controller>, limits: RunLimits)
        -> Result<Self, RunError>;
    pub fn game(&self) -> &Game;
    pub fn dispatch(&mut self, key: DecisionKey, now: Instant) -> Result<Dispatch, RunError>;
    pub fn reply(&mut self, id: DispatchId, action: Action, now: Instant)
        -> Result<Transition, RunError>;
    pub fn expire(&mut self, id: DispatchId) -> Result<Transition, RunError>;
    pub fn check_progress(&mut self, now: Instant) -> Result<(), RunError>;
    pub fn retry(&mut self, key: DecisionKey, now: Instant) -> Result<Dispatch, RunError>;
}
```

After restore, the trusted runner obtains fresh bindings and reads `runner.game().status()`. Dispatch only outstanding keys. Match each binding, controller and reply channel to the same seat. Keep `Dispatch` inside the runner. Deliver only the engine-built payload to its assigned controller. The runner associates the returned action with the original dispatch. A worker cannot supply a different seat or decision key. `DrawDiscardInput` contains only the drawn tile handle and legal choices. `TreeSearchInput` adds the bot’s own hand and relevant rules. Both exclude the rivers. The host runs `Bot::choose` on a worker or batches equivalent inputs for self-play. Keep dispatch IDs, deadlines and shuffle seeds out of model features.

A retry gets a new dispatch ID for the same uncommitted decision. A committed mistake gets a new decision ID. The original obligation persists until the seat fulfills it or the rules end it.

**Routine 理牌.** The runner sets `SortPlan::Automatic` for both algorithmic bots and `PolicyWithFallback` for neural seats. Both plans use a deterministic, seat-local sorter at the opening and after setup exchanges. Preserve the first-seen order of suit blocks and insert by rank within each block. Keep unaffected groups in place and equal copies stable. For example, a 筒、万、条 layout stays in that order when 五万 is inserted. Fix a policy for new suits and honors per sorter version. Never impose a universal 万、条、筒 order. Keep new draws at the right until played or inserted. After a discard, insert a retained, misplaced draw into the remaining hand before freezing the next claim views. Use the same fallback for a neural bot that skipped a useful insertion. Preserve a deliberate policy edit. Skip unchanged layouts. Use only that seat’s own tiles and layout. Never change the chosen discard, draw identity or order of game actions.

Record automatic edits through the same layout validator and `Arranged` event as voluntary edits. Apply them within the corresponding transition without a separate dispatch, deadline or training choice. Keep the origin private. Algorithmic bot inputs omit arrangement choices. The [neural arrangement policy](../training/playing-model.md#routine-arrangement-and-occasional-bluffing) determines which edits the runner offers each checkpoint. The core enforces the same tile ownership and layout rules at every level.

**Neural arrangement limit (proposed).** Schedule routine neural 理牌 immediately after an ordinary or replacement draw. Offer at most one voluntary `Arrange` per resulting discard obligation. A bare 碰 does not trigger a post-draw decision. The engine permits other independent edits throughout live play. After a committed edit, omit further edits from that policy’s candidates until the next obligation, even after a retry, penalty or restore. Reserve room for the required play in the watchdog budget. Manual arrangement can repeat within the original deadline. An arrangement by another player never dispatches a bot.

## State and decisions

1. Resolve the [six parts of the ruleset](../product/rulesets.md#anatomy-of-a-ruleset) and freeze their version and values for the game. Keep seat count, 吃, 定缺, qualifying hands, payments and continuation rules independent. Give the model the resolved features.
2. Create the full shuffled 牌山 once. Track the deal, live draws, indicators and replacements by physical tile ID. Keep hidden information inside the core and privileged replay storage.
3. Advance through forced steps until the next choice or settlement. Build one private request per acting seat with its observation and bounded list of attempts. Keep the game, hand, branch, window, seat and decision IDs in the runner’s routing key. A declaration like 碰 requires no invented target when there is no discard to claim.
4. Accept submissions through one transition function. Match the request identity before evaluating the move. Collect simultaneous responses privately against the same starting position. Resolve priority and multiple winners by rule, independent of arrival order. A valid claim that loses priority carries no mistake penalty.
5. Emit ordered events, ledger transfers and the next decision or final result. A claimed discard moves into one meld while the discard event remains in history. After a win, apply the ruleset’s continuation rules. At settlement, resolve all outstanding payments once.

## Attempts and legal moves

`Game::classify` is read-only and host-only. Use it for candidate generation and repeat the same checks inside `submit`. Apply the [seat access checks](#seat-access-and-bot-inputs) first. Then validate decision freshness and argument references. A stale key, duplicate reply or fabricated tile handle is a command error outside the three gameplay outcomes. Reject it without changing state.

| Ruling | In `attempts` | In `legal_actions()` | Result of `submit` |
| --- | --- | --- | --- |
| `Impossible(reason)` | No | No | `Err(EngineError::Impossible(reason))`. No game event, payment or consumed decision. |
| `Legal` | Yes | Yes | Accept the action. Resolve claims together. A 碰 that loses priority to 胡 incurs no penalty. |
| `Punishable(plan)` | Yes | No | `Ok(Transition)`. Record the attempt and violation, apply the specified penalty and recovery. Never execute the invalid tile movement. |

四川麻将 excludes 吃. A discard while a required draw is pending is also impossible. By contrast, the practice rules explicitly classify 碰 on one’s own discard turn as punishable. When an opponent discards 九万 and the responder may claim it with two 九万, 碰 is legal. The [rule language](rule-language.md#action-rulings) specifies these distinctions and how conflicting clauses are resolved.

For example, East submits 碰 after drawing. Under the **provisional four-seat practice penalty**, East pays 600 金豆 and each other seat receives 200. Record the attempt, violation, transfer recipients and recovery. Issue a fresh decision ID for East under the original discard obligation. The original gameplay deadline continues. Redelivering the old request changes nothing. A separate new mistake can be charged again. Each violation rule must specify the payer, recipients, amount formula, timing and recovery. Reject incomplete plans at ruleset resolution. Record the rule ID with the violation and link each resulting payment to its cause.

Human seats, direct Rust bots and self-play use the same rulings. Record the actual attempted action and resulting penalty in [training rewards](../training/playing-model.md#shared-playing-model). Never substitute a legal move for a mistake. Skip inference only when no meaningful choice remains, including any enabled mistake candidates.

## Time limits and stalled bots

**Response timing.** Under the [practice convention](../product/rulesets.md#when-a-discard-can-be-claimed), open a response window before the next ordinary draw. Do not consume, expose or privately deliver that draw while replies are pending. Keep the same window for an active human respondent even with no legal claim. Record each explicit reply. Record silence at expiry as 过. Resolve as soon as every response is in or expired. Then execute the winning claim, replacement, next ordinary draw or settlement as applicable. Reject late replies against the original key. Test a late-but-timely 明杠, a higher-priority 胡, no response, immediate passes and a final discard with no draw left. Editions with different claim deadlines need their own resolution tests.

Default to a 3-second maximum in human games and a configurable **100 ms** maximum for bot-only responses. Resolve immediately when all required replies arrive. Never sleep to fill unused time. In training, a missing scheduled inference is a watchdog failure. Exclude that trajectory rather than teaching a pass. Test immediate replies, silence, voluntary 过, interruption by 杠 and a late response at the next-play boundary.

A timed discard expires once per obligation. Record 漏打 and its [fine](../product/rulesets.md#required-steps-and-violations), consume the deadline and issue a fresh key with the discard still due. Persist that expired state through retries and restoration. Never select a discard on expiry. Optional claims expire as 过.

Only a rules deadline can produce a gameplay expiration. A bot watchdog failure preserves the pending obligation.

| Mechanism | Owner | Expiry |
| --- | --- | --- |
| Rules deadline | Runner using the resolved game contract | Submit an explicit expiration event for the pending obligation. An optional response expires as 过. A required deadline may trigger 漏打 and the ruleset’s recovery. |
| Bot watchdog | Runner or independent supervisor | Return a typed failure and preserve the last committed state. No synthetic pass, discard, win or 金豆 transfer. |

The runner submits `Command::Expire` with the pending decision key and obligation ID. The core validates both before recording `EventKind::Expired`. Replay consumes recorded actions and expirations without consulting elapsed time.

**Watch each decision, including off-turn calls.** Start a monotonic deadline when dispatching the request. Include queueing and inference. Check the deadline again when accepting the result. Use a configurable runner budget measured for the device and execution backend. Exclude time spent waiting on other seats. A watchdog must be able to run even if the bot blocks its worker.

- On expiry, invalidate the outstanding dispatch and return `Err(BotDecisionTimeout)` with the seat, phase, request identity, bot version, elapsed time and limit. Ignore late completions. A blocked worker must be replaceable without mutating the authoritative state.
- A bot may reply quickly but repeat 错碰 forever. Bound attempts per unresolved obligation across fresh decision IDs. Bound automatic transitions between decisions too. Return `Err(NoProgress)` on exhaustion. A penalty or new request ID alone is insufficient progress. A valid 杠 and replacement draw change the position.
- A retry starts from the last committed position with a fresh dispatch identity. Preserve already committed penalties. In tests and training, stop the failing run, save a reproducible trace and exclude incomplete trajectories from learning. A supervisor must also detect a stalled batch or core worker that never returns.

## Acceptance tests before training

- For both algorithmic bots, confirm an ordered opening, one insertion for a misplaced retained draw and no insertion on 摸切. Verify the same choices and transfers with different initial layouts. For neural seats, restore before and after an automatic insertion, preserve a deliberate alternative placement and verify no edit runs twice or exposes its origin.
- Move the just-drawn tile, split and merge, then discard that same copy. Check unchanged waits, draw identity, deadline and balances before the discard. Reject a third row, a stale edit and another seat’s handle. Replay and rewind through each edit. Restore after a neural edit and verify the pending discard still has no second edit. Check that an off-turn edit leaves frozen responses unchanged.
- Hold the completed tiles fixed and vary only the winning draw’s cause. Compare ordinary 自摸, direct 杠上花 and intervening 补花. Repeat after snapshot restore. Check 杠上炮 with cancellation versus 呼叫转移, a robbed second 杠, and no repeated award on the next turn.
- Run the [source-derived fixtures](engine-source-review.md#regression-cases) through native play, JSONL replay, resumed self-play and each supported training backend. Compare allowed inputs and exact ledger changes, including a robbed 补杠 and simultaneous winners.
- Verify a bot compiled against its input cannot ask for a seat view or access the game. In a trusted test, use 东’s binding with 西’s key for `decision`, `classify` and `submit`. Require `AccessDenied` with identical state whether the key exists or is fabricated. Reject a binding from a different game or the instance before restore.
- Run the [hidden information tests](../training/playing-model.md#test-for-hidden-information-leaks) with three and four seats. Swap 西’s concealed tiles with unseen wall tiles while preserving 东’s evidence. Compare 东’s complete serialized bot input byte for byte. Repeat after JSONL resume and a fork. Reveal a tile by discarding it and check that only subsequent views include the new public fact.
- Start three-seat and four-seat games. Reject missing, duplicate or extra seats. After a winner retires, verify the table size, active set and next decision survive a round trip.
- Round-trip both local and archive JSONL with a fork and a penalty. Compare events, balances, each seat’s observation and the next draw. Resume a serialized pre-discard position with a new ID, reject old keys and allow a different discard. Reject a seat export as a full game.
- Score a reference win twice and verify both calls return 100 金豆 without changing balances. Commit once and compare all transfers. Verify an ineligible hand receives no quote.
- Compile the same rules from Rust and text. Compare resolved features, decisions, events and transfers on a fixed deal. Renaming the ruleset must preserve all four.
- Swap 血战到底 for 血流成河. Check that the first winner stays active and 定缺 still restricts discards. Reject a ruleset containing both continuation rules.
- For one fixed decision, compare every enumerated attempt with `classify` and `submit` on independent copies. Force excluded 吃 and verify the original decision still works. Verify a legal 碰 losing to 胡 is free. Reject ambiguous penalties before dealing.
- Replay the own-turn 碰 example through human input, a scripted bot and the headless training interface. Compare the same events, penalty, balances, unchanged wall and pending discard. Verify a valid subsequent discard advances play and duplicate replies never charge twice.
- Use a fake clock for an unanswered discard and an unanswered 抢杠胡 response. Verify timeout, late-result rejection and recovery. Separately force a fast loop of wrong calls and an automatic transition loop. Neither may hang the test suite.
- Replay the same commands and explicit expirations with different delays between submissions. Require identical state and ledger at every step, including after snapshot restore.
- Run the [seeded games and independent fixtures](tree-search-bot.md#before-training). Check hidden information isolation, tile conservation, simultaneous calls, continued play after 胡 and settlement. Save failures with the [full 牌谱](game-history.md#events-and-replay), resolved rules and runner diagnostics. Require parity before paying for training.
