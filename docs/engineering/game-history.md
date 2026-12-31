# Mahjong game history (牌谱)

**Record every game played by a human and every game generated during training.** Local play, self-play and evaluation matches share one versioned game schema. A developer should be able to open a game from a training run in the same replay viewer used for a player's 复盘.

The record should answer three questions. What happened? What could each seat see at that moment? What did the player try differently after 悔棋?

## File format

[`ReplayJsonl`](game-engine.md#jsonl-history-and-saved-positions) owns encoding and decoding. Each line is a single UTF-8 JSON value terminated by a newline. Use the stream type to select the reader. Preserve integer IDs and exact 金豆 ratios without floating-point conversion.

**Local player history.** Give each game its own directory with two plain UTF-8 files.

| File | Contents |
| --- | --- |
| `game.json` | Game ID, format and engine versions, rules, seats, status, result, active branch and resume position |
| `events.jsonl` | One event per line in sequence order, including hand setup, moves, 悔棋 branch points and settlements |

Append events as the player plays. A retry starts a new branch and leaves earlier lines intact. Use readable field names so a player can inspect a decision directly. For analysis export, assemble one player-visible game per line in `games.jsonl`.

**Training archive.** Write one complete game per line in UTF-8 [JSON Lines](https://jsonlines.org/), including all hands and replay branches. Group complete lines into blocks, each compressed as an independent [Zstandard frame](https://github.com/facebook/zstd/blob/dev/contrib/seekable_format/zstd_seekable_compression_format.md) inside a `.jsonl.zst` file. A local index maps each game ID to its file, block offset, compressed length and record within that block. Read just that block to retrieve a game.

Store repeated ruleset and policy definitions once per archive and reference them by ID. Encode tiles and frequent events with short codes and a versioned field order. Retain the exact wall and ordered actions once per hand. Reconstruct successive table states during replay. Avoid saving a complete board at every turn or keeping a second expanded text copy of the run.

Use the same record structure with two explicitly labeled views.

| View | What it contains | Where it belongs |
| --- | --- | --- |
| `full` | Exact deal and tile order, private actions, public events and outcomes for all assigned seats | Private local history, training archives, deterministic replay and 神视角 |
| `seat` | Events and tile faces visible to one seat at each point in time, including its own hand and decisions | Player analysis export and seat-by-seat review |

The Rust engine applies the [same seat visibility rules](game-engine.md#seat-access-and-bot-inputs) during live play, replay and JSONL export. The trusted reader fixes the recipient for the requested history, independently of whose turn it is. Recreate seat bindings after restore. Never serialize live access handles or pass the history reader to a bot. Omit wall order, seeds, hidden faces, other seats’ private choices and internal tile IDs that could reveal them. A later reveal applies from that event onward. Live predictions and grades use only the relevant seat's evidence up to that decision. A seat record alone cannot reconstruct 神视角.

Link saved predictions to the exact turn and branch. After settlement, use the local full record for the [comparison between estimates and revealed facts](../product/teacher-agent.md#live-estimates-and-post-game-facts). If only a seat record is available, mark unavailable facts as unknown.

For four-seat [四家复盘](../product/teacher-agent.md#四家复盘), derive four independent `seat` views at the same event boundary from the settled `full` record. Only the lead teacher’s local replay tools can inspect all four hands and the remaining wall. A single-seat export supports ordinary review only. Keep spectator findings and other seats’ reports out of that export, including linked chat messages.

## What one game contains

| Field | Meaning |
| --- | --- |
| `format_version`, `game_id`, `source`, `view` | Format version, stable game ID, origin (`player`, `self_play` or `evaluation`) and visibility. Seat records identify the viewing seat. |
| `engine_version`, `ruleset` | Rust engine version, ruleset ID and version, and the exact resolved rule definitions and parameters, including scoring and penalties. Replay uses this frozen copy even if the catalog changes. |
| `seats` | Starting roster matching the frozen three- or four-seat rule, starting scores and human or bot identity. For bots include the algorithm or policy version, difficulty when applicable and settings. |
| `training` | For training games, run ID, training step, curriculum stage, [discard view](../training/playing-model.md#two-ways-to-observe-discards), learning seats and the controller version and settings for each seat. Record a version change at the affected decision if weights change during play. |
| `hands` | Hand IDs, dealer, starting scores, round state and ordered events. Full records include the exact wall order, seed and physical tile copies needed to reproduce each deal. |
| `branches` | Original line of play and each retry’s branch ID, parent branch and fork point immediately before the retried action or response window. Identify the active continuation. |
| `status`, `result` | In progress, completed or abandoned. Preserve payments, penalties, final scores and placement where applicable. Keep each branch’s settlement distinct. |

## Events and replay

Archive the resolved rules, engine and event schema versions, controller versions and model digests. Historical playback uses committed actions, expirations and transfers. Never ask a newer model to rechoose a recorded move. Before continuing a game, verify compatibility and the availability of the required versions. If unavailable, preserve read-only history and require an explicit new practice branch for any substitute. Save the wall and independent random states for exact continuation. Record new sampling seeds for experimental branches. Commit a rewind and its branch boundary together so a crash leaves a complete old or new history.

Give every event a sequence number unique within the game, hand ID, branch ID, type and relevant seat. Link actions and responses to their decision or response window. Use sequence order for replay, even when several actions share a timestamp.

- Record setup choices such as 换三张 and 定缺, draws, discards, calls, passes, timeouts, attempted illegal moves and the engine's resolution of competing responses.
- Keep [bot watchdog failures](game-engine.md#time-limits-and-stalled-bots) in runner diagnostics keyed to the decision. A stalled worker produces no gameplay timeout, penalty or action. When retrying, replay only the committed prefix and resume the unresolved decision. A committed 错碰 before a stall remains in that prefix.
- Preserve tile order and movements, including the source position of a discard or exposed set. Log positions as rows and slots so the same hand can replay on a phone and a desktop. Include enough information to distinguish physical copies where the rules require it.
- Record the opening layout, committed [理牌 edits](game-engine.md#tile-arrangement) and their revisions. Link a policy edit to its decision and outstanding discard obligation. Restore the layout, remaining edit allowance and permitted movement history at that boundary. A replay applies the committed edit once, even if both the attempt and outcome are logged. A fork excludes subsequent movements. Preserve the observation mode per seat for training and evaluation.
- In private records, distinguish automatic sorting, policy actions and human edits. Save the arrangement settings and sorter version. Exclude automatic edits from learned action counts. Other seats receive only the permitted visible result. Never tag a movement as a bluff in another player’s observation.
- Preserve the [win circumstances](game-engine.md#win-circumstances) in full records and snapshots. Link each replacement to its 杠 or flower event, each win to the draw, discard or robbed offer, and any 杠 adjustment to the original award. Replaying a branch must reproduce the same 番 breakdown and 金豆 transfers. Project only permitted evidence to each seat.
- Record wins, score transfers and who remains active. In 四川血战到底, continue recording after the first 胡 until the hand settles.
- Link each penalty to the triggering attempt, expired obligation or settlement event on its branch. Preserve the rule, payer, recipient, amount and any recovery step. Distinguish the third win from wall exhaustion even when they coincide. Replay each transfer once.
- For human play, record assistance settings, prompts shown, coaching use and live 神视角 access. Link messages and grades by ID. Keep chat text, model training tensors and credentials out of the game record.

### Reading a hand with an LLM

Let the shared reader select a run, game, hand, branch and optional decision. Expand short codes into named fields and include the relevant rules, seat, score and preceding events so the excerpt makes sense by itself. For decision analysis, default to the acting seat immediately before the choice. Include the action being reviewed separately and omit later outcomes. Keep raw developer access to the full record separate from the lead teacher’s [read-only queries](architecture.md#four-seat-review).

For example, a compact discard event could be `[42,"d17","D","E","9p",1,4]` within hand `h2` on branch `original`. The hand and branch supply their IDs. The reader expands that event into this readable form:

```json
{
  "seq": 42,
  "hand_id": "h2",
  "branch_id": "original",
  "decision_id": "d17",
  "type": "discard",
  "seat": "east",
  "tile": {"suit": "dots", "rank": 9},
  "from": {"row": 1, "slot": 4}
}
```

Replay recorded actions without invoking a bot, a trained checkpoint or the teacher. Use the recorded engine and ruleset versions for verification. Report unsupported versions or missing events explicitly. A retry creates a branch and preserves the original decision, its consequences and the evidence used for evaluation.

### Teacher replay tool

**Proposed call** — `inspect_turn(at, fields)` reads a position from the selected 牌谱. The [Rust host assigns access](architecture.md#teacher-replay-permissions) before the agent calls it. The agent can choose an earlier moment or request fewer fields within that scope. It has no file access.

For “东家打九筒以后，四家分别打过什么牌？”, the teacher can use the decision above.

```json
{
  "at": {"decision_id": "d17", "boundary": "after"},
  "fields": ["discards"]
}
```

Resolve the decision against `game.json` and the ordered events in `events.jsonl`. Follow the selected branch’s ancestry only up to each fork. Replay through the requested boundary with the recorded ruleset. Return the hand, branch, turn label, acting seat, decision and boundary so the player can jump to the same moment. A turn label such as 第六巡 can cover several decisions. Use the event order to distinguish them.

| Field | What the local tool returns at that instant |
| --- | --- |
| `discards` | One chronological list with seat, tile, turn and decision reference for every discard, plus each seat’s ordered list of references into it. Keep claimed discards in history. Mark a claim only once it has occurred. |
| `hands` | Each seat’s exposed sets and visible tiles under the ruleset. Include the caller’s own concealed tiles for a seat view and all four complete hands for the lead. Preserve the separate draw when present. |
| `wall` | Lead only. Remaining tiles in recorded order with the next ordinary draw and any separate replacement or reserved positions identified under the ruleset. |

**Boundary check** — Immediately before `d17`, East still holds 九筒. Immediately after the discard, 九筒 ends both the table history and East’s list. If South subsequently claims it with 碰, only a later query shows the claim and meld. The discard stays in the history even when it leaves the river. Verify that the next draw follows the changed turn order.

## Storage and retrieval

**Player games.** Save events incrementally on the device so an interrupted game can resume. Assemble the file from a consistent snapshot when exporting. Keep completed and abandoned games distinguishable. The [analysis ZIP](architecture.md#local-progress-and-analysis-export) includes only the player's seat records. Keep full player histories local and separate from training data.

**One wall per hand.** Save the [original 牌山](../product/requirements.md#fair-play-and-the-牌山) once in the private hand setup. Every branch references it. On resume or 悔棋, restore which positions have been consumed or revealed at the selected decision. Verify each recorded draw against the prescribed wall position, including replacement draws. Flag mismatches instead of silently dealing a new tile.

**Saving across 悔棋.** Serialize local writes per game. Update the active branch and resume position in `game.json` only after the corresponding lines in `events.jsonl` are durable. A save completion confirms only the changes included in that write. If the player has already rewound and discarded a different tile, keep the new changes pending until their own save succeeds. The earlier discard remains available for 复盘. Store the last durable event sequence across all branches separately from the active replay cursor. On restart, read only through that committed sequence. Report damage within it and isolate any unfinished tail before appending.

**Training games.** Stream compressed batches to the [cloud game archive](../training/cloud-infrastructure.md#cloud-game-archive) throughout training. Build the index by run, game ID, ruleset and policy version from the outgoing records. The archive survives independently of the rented machine. All replay, extraction and restore checks can wait until after training.

### Keeping a run after training

After every run, keep a verified copy of the full archive on a local hard drive or equivalent persistent storage. Store the compressed files, index, run configuration, format description, code tables, resolved rulesets and a manifest together. Include file sizes, checksums, game counts, policy versions and the compatible reader and engine versions. Keep enough information to rebuild the index offline.

Verify the local copy against the manifest and replay sample games from each ruleset offline. Keep the data usable without access to the training provider. Drive type and cloud retention period remain open.

### Positions for future training

For [scenario training](../training/playing-model.md#starting-from-saved-positions), replay dedicated [games between tree-search bots](tree-search-bot.md#training-opponent), verified exercise deals or earlier training games up to a decision. Exclude player histories, evaluation games and held-out deals. Keep all continuations from one deal in the same data split.

For [stage 1](../training/playing-model.md#stage-1-hand-building-exercises), keep a separate training index linking each position to the skill, exercise family, learner seat and split. Group related examples and near misses together. The sampler reads this index. The policy receives only the engine's seat input.

Read the indexed game with `ReplayJsonl::read_game`. Use `Game::replay` to stop immediately before the chosen decision, or before the whole window for simultaneous claims. Write one versioned `SavedPosition` per line in `positions.jsonl`. Use `read_position` and `Game::resume_from` for repeated starts without decoding the original game again.

Preserve format, ruleset and engine versions, all hands, the fixed wall and cursors, visible history, starting roster, active seats, scores, turn, pending obligations and restrictions. Verify observations and action lists against the original boundary. Keep private tiles and future draws inside the simulator. The saved position contains no later events, original response or final result.

Give each new continuation its own game ID and link it to the source run, game, hand, branch and decision. Include the starting state or a copy of the shared starting-state file in the new archive so the continuation remains replayable offline.

### Measuring storage

During the [cloud pilot](../training/cloud-infrastructure.md#what-the-budget-buys), compare ordinary JSON Lines and compact event records under the same compression on identical games. Measure total bytes per game including the index and metadata, write overhead, lookup time and replay fidelity for each ruleset. If storage is still excessive, test packed binary events behind the same readable export. Keep all replay information in every comparison.

Illustrative disk usage for 18 million games in one run, using decimal units. These are scenarios, not measured compression rates. Model weights and additional backup copies need separate space.

| Average archived size per game | One run | Four runs of that size |
| --- | ---: | ---: |
| 1 KB | 18 GB | 72 GB |
| 5 KB | 90 GB | 360 GB |
| 10 KB | 180 GB | 720 GB |

## Checks before relying on the format

**New game and resume.** Leave game A mid-turn. Open 开始对局, back out and verify that no record was created. Start game B with different settings and verify it has a distinct game ID. Restart offline, open 对局复盘 and browse an earlier turn of A. Choose 继续对局 and verify A resumes at its saved decision with its original opponents and wall. Confirm B remains independently resumable and the main button still reads 开始对局.

1. Replay the same full game on web and macOS Electron. Verify every legal choice, observation, payment and settlement against the shared engine. Repeat with a recorded game from the CPU tables using batched GPU inference once self-play exists.
2. Find a game by training run and game ID. Pause before a 碰, inspect the original tile arrangement in 神视角 and switch to the opponent's view. Verify that the opponent sees only permitted information.
3. Restart after a missed call, use 悔棋 twice and reopen all three continuations. Delay a save across the second rewind. After pending writes finish, restart and verify that play resumes on the latest branch, the original history survives and no extra calibration credit is awarded.
4. Export a player game. Check that its seat history joins to the correct decisions and coaching threads, and that no concealed tiles, wall order or reconstructible seed escaped.
5. Disconnect from the cloud and open the local archive. Find a game by ID, expand one decision for the teacher and reproduce the full settlement in the replay viewer. Verify that a damaged block is detected and that unrelated blocks are still readable.
