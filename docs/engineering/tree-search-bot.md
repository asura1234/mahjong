# TreeSearchBot — hand-only tree search for 初学者

**Decision.** Build `TreeSearchBot` as the playable 初学者 opponent and the stage 2 training opponent. The separate [摸啥打啥 bot](../training/playing-model.md#three-stage-opponent-curriculum) handles stage 1. Build the tree-search bot before training any playing model. It needs no learned weights, external service or GPU. It tries to complete a legal hand as quickly as it can, using only its own tiles and the rules. It serves as the first playable opponent, a repeatable driver for engine tests and the fixed baseline for [difficulty comparisons](../training/playing-model.md#difficulty-from-self-play-checkpoints).

**The bot supplies moves. Independent test cases supply the expected results.** Four bots could finish a million hands while the engine consistently charges the wrong seat. Both complete games and verified examples are required before spending money on training.

## Information boundary

**Automatic 理牌 is always on** for both `TreeSearchBot` and `DrawDiscardBot`. The [runner](game-engine.md#runner-and-bot-interface) sorts their opening hands and inserts retained tiles within the existing suit blocks, preserving their order. The first suit can differ across hands. Neither bot chooses strategic edits. Keep the same drawn copy, search results and deterministic tie order regardless of layout. 摸啥打啥 can discard directly from the draw slot.

The [shared Rust engine](architecture.md#shared-rust-engine) owns the actual deal, legal actions, response priority, turn order, scoring and settlement. Give the bot a smaller input than the trained player receives. Construct it at each decision and discard it afterward.

| Input | What the bot uses |
| --- | --- |
| Own hand | Concealed tile counts, the new draw, own declared sets and relevant choices such as 定缺 or 立直. Preserve tile distinctions that affect the rules. Include only the public and own-seat scoring facts required to check a proposed win, such as dealer and active seats. |
| Rules | Resolved tile inventory, hand structure, qualifying patterns, minimum score and applicable restrictions from the [effective ruleset](../product/rulesets.md#anatomy-of-a-ruleset). |
| Current decision | Phase and engine-supplied legal actions with their arguments. During a response, the offered tile is part of the action. The tree-search bot normally selects from the legal subset of the [engine’s attempts](game-engine.md#attempts-and-legal-moves). |

**Ignore every opponent’s discard history.** Do not read the rivers, count exposed copies, infer waits, estimate danger, model opponents or predict their moves. Do not pass in other hands, wall contents, shuffle seed, scores for strategic decisions, previous games or the full replay. No sampling of opponents or walls. Keep the full state in the engine even in local automated tests.

If someone discards 三万 now, the bot can compare 碰三万 with 过. Once the opportunity closes, it forgets that discard. A claimed tile becomes part of its own meld. Rust still enforces consequences of past play, such as 漏胡 or 振听, through the available actions. The bot never needs to reconstruct why an action is unavailable.

## Choosing a 牌型

Start with the current hand on every decision. The following search limits are **proposed defaults**. Record them with the algorithm version so a run can be reproduced.

1. Generate target families permitted by the ruleset. Examples include an ordinary sets-and-pair hand, 七对 and 碰碰胡. Honor fixed melds, wildcards, required suits, qualifying patterns and the required number of sets. A 碰 rules out 七对. A sequence in the hand remains useful even when the table forbids 吃.
2. For each target, find the fewest replacements needed to get to a legal wait (向听数, with 0 for 听牌). The tree-search bot compares alternate decompositions in its own search. Check each completed candidate with `ResolvedRuleset::score_win` using only the permitted scoring context. A tile cannot fill two groups in a single decomposition. A structurally complete hand that misses the ruleset’s minimum does not count as a win.
3. Rank targets by fewer steps to 听牌, then by more copies of tiles that improve the hand (进张). Retain up to **three** distinct targets. Reconsider them after each real draw or call. An unavailable target can never suppress a legal 胡.

A target guides search. It does not commit the bot to a particular scoring pattern. If one draw improves two targets, count that draw once when evaluating the action.

## Searching the next draws

Use a shallow tree alternating **choices** and **hypothetical draws**. The live game advances only after the bot returns its chosen action. All hypothetical branches operate on independent copies of the bot’s hand and rule state.

- **Choice.** Compare every distinct legal discard. Collapse interchangeable copies only when their rule effects match. On a hypothetical future turn, choose the best continuation for that draw before averaging across draws.
- **Draw.** Enumerate tile types from the ruleset inventory. At the root, subtract copies in the bot’s own hand and melds. An offered tile is already on the table, so exclude it once on both the claim and pass branches. Within a branch, remove each hypothetical draw once and never put discarded tiles back. Weight each draw by its remaining copies divided by the total remaining in this imagined pool.
- **Depth.** Start with one future personal draw. Try a second draw only within a fixed node budget. Count replacement draws against the budget. Finish a whole depth across all root choices before using it. If the budget runs out, use the last complete depth or the immediate hand ranking. Never let machine speed or iteration order decide which action wins.
- **Result.** Take a legal win now. Otherwise prefer greater weighted chance of completing a legal hand within the horizon, then lower expected 向听数, then more improving copies. Break exact ties in a stable action and tile order, preferring 过 over an equally good optional call. Keep arithmetic and ordering reproducible across native Rust and WebAssembly.

These weights measure ease of completion under a deliberately simplified assumption. They are unsuitable for reporting actual remaining tiles or live win probabilities to a player. The tree-search bot will chase a wait even if all its copies are visible in the river. That is expected behavior at this level.

### Worked discard

In the 108-tile 四川 example, the bot has cleared 条子 and holds no open sets.

| 万 | 筒 |
| --- | --- |
| 一 二 三 四 五 六 七 八 | 二 三 四 五 五 九 |

Discard 九筒. Keep 二三四筒 and the pair of 五筒. The eight 万 tiles have **three** waits. A search that locks in 一二三万 and 四五六万 too early will miss 三万.

| Draw | Winning groups in 万 | Copies outside the original hand |
| --- | --- | ---: |
| 三万 | 123 · 345 · 678 | 3 |
| 六万 | 123 · 456 · 678 | 3 |
| 九万 | 123 · 456 · 789 | 4 |

The bot assigns **10/94** to a win on the next personal draw. The denominator excludes all 14 original tiles, including the discarded 九筒. No other discard leaves a legal one-draw win in this example.

Replay with three 九万 already in opponents’ rivers. Keep the bot’s hand, restrictions and legal choices identical. It must return the same waits, weight and discard. A different result would reveal an unintended dependency on table history.

## Playing a complete game

| Decision | Behavior |
| --- | --- |
| 换三张 / 定缺 | Compare legal exchanges by the groups and pairs retained. Prefer clearing the suit that leaves the shortest route to a legal hand. Never inspect incoming tiles before the exchange. |
| 摸牌 / 补花 | Let Rust perform automatic steps. Take a required manual draw when offered. Use the same hypothetical draw calculation for a replacement. |
| 吃 / 碰 | Compare passing with the best legal discard after each possible meld. Consume the claimed tile once. There is no ordinary draw before this discard. |
| 明杠 / 暗杠 / 补杠 | Compare the resulting hand after a hypothetical replacement with the alternatives. Rust resolves any 抢杠胡 before a real replacement draw. |
| 立直 and other declarations | Compare legal declaration and discard combinations with ordinary play. Respect the resulting restrictions in later branches. |
| 胡 / 自摸 / 过 | Accept legal wins. Skip search when only 过 is available. Rust resolves simultaneous declarations and decides who continues under 血战到底 or 血流成河. |

If a decision requires input and the engine returns no legal action, stop the test with a reproducible failure. Never invent a discard, silently restart the hand or advance a stuck turn. For a negative test, have a scripted bot submit 碰 on its own discard turn through the same Rust interface. Verify the penalty and outstanding discard. Separately withhold a response to exercise the runner watchdog. Keep tree-search decisions deterministic.

## Training opponent

Reuse the playable 初学者 bot in [stage 2](../training/playing-model.md#three-stage-opponent-curriculum). The training runner calls the same Rust search through `TreeSearchInput` for every non-learning seat. Freeze the search version, node budget and tie-breaking order across pilots and the [筑基 benchmark](../training/playing-model.md#qualifying-for-筑基). Each tree-search bot sees only its own permitted hand input and accepts legal wins. The trainer records its actions for replay and gives PPO only the neural seat’s decisions.

Before stage 1, use tables of tree-search bots to generate saved starts on dedicated training seeds. Keep regression fixtures and tournament deals separate. Check that identical inputs produce the same choices in the playable and training runners. Measure end-to-end throughput with the Rust search before deciding whether to accelerate it.

## Before training

Run the [game-first checks](methodology.md#play-and-test-the-game-before-training) for every ruleset intended for training. Use the same bot in local headless games, web and macOS Electron. Run all seats with the tree-search bot for bulk tests and play against it manually. A legal game that never encounters a rare rule provides no evidence about that rule.

| Check | Evidence required |
| --- | --- |
| Independent fixtures | Write the expected legal choices, events, active seats and exact payer-to-recipient transfers before running Rust. Include alternate rules on the same position and [the distinguishing cases](../product/rulesets.md#tests-that-distinguish-the-rules). |
| Full seeded games | Run at least 1,000 seeded games per resolved training edition. After each transition, account for every physical tile exactly once. A claimed discard remains in history but belongs to its meld. Check fixed wall order, progress, active seats and balanced transfers including outstanding deposits. Flag unfinished games and repeated states without progress. |
| Forced branches | Replace a bot decision with a scripted call, pass, violation or timeout. Force competing 胡 and 碰, 抢杠胡, third-winner 查花猪, wall-end 查叫 and overlapping settlement triggers. Verify each charge occurs once and the correct seats continue. |
| Information isolation | Vary opponents’ rivers while preserving the tree-search bot’s allowed inputs. Separately vary hidden hands and future wall order. Compare ranked targets, branch weights and final actions. The engine’s eventual outcome may change. |
| Replay and parity | Save, resume and use 悔棋 before a claim. Compare the original and branched continuations. Replay recorded actions without rerunning search on each host and later on the training backend. Compare observations, legal actions, events and balances at every step. |

**Concrete settlement fixture.** In a 四川 ruleset that gives 胡 priority over 碰, East discards 三万, South holds two copies and requests 碰, and West legally wins on 一二万 waiting for 三万. Specify a single ordinary 点炮 win worth one native unit, with no extras. Expect East −100 金豆, West +100, everyone else unchanged. West leaves active play. South keeps both tiles. Reverse reply arrival order and require the same result. Fork before the responses and have West pass. South should now 碰 and owe a discard without drawing.

**Stop on the first unexplained divergence.** Save the [full 牌谱](game-history.md#file-format), engine and bot versions, resolved rules, exact wall, branch, decision, expected result and actual result. Keep a compact failing example as a regression test. Fix the cause and rerun the affected fixtures and seeded games. Check the [training backend](../training/playing-model.md#cpu-simulation-and-gpu-learning) against those verified records before starting paid training. Repeat after changes to the rules or execution path. A passing bot tournament alone cannot clear a mismatch.
