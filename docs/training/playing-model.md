# Mahjong playing model training

**Requirement** — Train one generalist policy that plays every supported ruleset using the same weights and the active rules as input. Each complete run covers [国标、日本立直、广东 and 四川](../product/rulesets.md). A curriculum may introduce rules in stages within a run. Only checkpoints validated across all supported rulesets qualify for play, including lower difficulty levels.

## Training stack

**Decision.** Build the playing-model pipeline in Rust using [Burn 0.22.1](https://docs.rs/crate/burn/0.22.1) and [CubeCL 0.11.1](https://docs.rs/crate/cubecl/0.11.1). Use proximal policy optimization (PPO) for self-play. These are the selected baseline versions for the first implementation. [Burn CUDA 0.22.1](https://docs.rs/crate/burn-cuda/0.22.1) declares the matching CubeCL dependency. Pin the resolved dependency graph in the workspace lockfile when implementation begins.

| Responsibility | Choice |
| --- | --- |
| Game simulation | Parallel CPU tables run the shared Rust engine. Batch neural inference and PPO updates on the GPU during cloud training. |
| Network | [One shared residual network](../engineering/architecture.md#playing-model-architecture) with four heads from initialization through export. Policy chooses the action, value estimates net 金豆, opponent prediction estimates each seat’s chance of claiming 胡, and risk estimates the chance and cost of paying out. |
| Learning | Implement the clipped PPO update in Rust with Burn autodiff and [Adam](https://docs.rs/crate/burn-optim/0.22.1). Own the Mahjong-specific rollout and scoring logic. |
| Checkpoints | Use [Burnpack](https://docs.rs/crate/burn-store/0.22.1) for model weights. Save optimizer state, training step, random state and run configuration for recovery. Ship only inference weights and the matching model description. |
| Inference | Reuse the Burn model with Flex on CPU, including browser WebAssembly. Benchmark WGPU for accelerated evaluation on the Mac mini. Check device latency before selecting accelerated client paths. |

Using Burn for both training and inference keeps the model definition in one place and avoids a required ONNX conversion. Keep CUDA, optimizer and training dependencies out of client builds. The [Burn backend matrix](https://docs.rs/crate/burn/0.22.1) describes the available execution targets. Actual speed, numerical agreement and app footprint still need testing.

### Self-play references

**Design context.** The number of outputs and the hardware running the game rules are independent decisions. A head is an output from the shared network trained to answer one question. Auxiliary predictions can help the shared network learn, but only the policy chooses moves.

| System | What it learns | Where the game runs |
| --- | --- | --- |
| [AlphaGo Zero, Methods](https://gwern.net/doc/reinforcement-learning/model/alphago/2017-silver.pdf) | A policy learns from search visit counts and a value learns from the winner. One network has two heads. | Search threads queue groups of positions for network evaluation. The paper reports TPUs for tournament play and GPUs for training. It does not establish that Go rules ran on accelerators. |
| [KataGo](https://arxiv.org/pdf/1902.10565) | Additional targets include the opponent’s reply, final territory and score. | The value of auxiliary tasks can be tested independently of simulation hardware. |
| [Mortal training](https://github.com/Equim-chan/Mortal/blob/main/mortal/train.py) | Shared features feed action values and an auxiliary rank prediction. | CPU Rust simulator with separate neural processing. |
| [MahJax simulator](https://arxiv.org/abs/2605.20577) and [baseline](https://huggingface.co/nissymorimori/mahjax-baselines) | One policy and one value head learn through PPO self-play without search. | JAX advances many riichi tables on GPU. Simulator steps and full training throughput are different measurements. |
| [OpenAI Five](https://arxiv.org/pdf/1912.06680) | PPO on self-play experience. | CPU game workers, GPU inference and separate GPU training workers. |

For this trainer, test the two extra predictions on held-out decisions with real claims. Measure whether they improve play or support accurate explanations. Never give an untrained estimate to the teacher. Measure simulation throughput separately from network quality.

| Project | What to use here |
| --- | --- |
| [MahJax](https://huggingface.co/nissymorimori/mahjax-baselines) | The closest match. Its four-player riichi baseline uses one policy for all seats, PPO from random initialization and no search. Use its [JAX example](https://github.com/nissymori/mahjax/tree/main/examples/ppo) as an algorithm reference. Our trainer runs without Python or JAX. |
| [OpenAI Five](https://arxiv.org/pdf/1912.06680) | A second precedent for PPO in multiplayer self-play with hidden information. Its compute scale and reward design are specific to Dota 2. |
| [KataGo](https://github.com/lightvector/KataGo/blob/master/SelfplayTraining.md) | Borrow the practice of testing new checkpoints against accepted ones. Its C++ game loop and Python/PyTorch learner would add a second training language here. |
| [Mortal](https://github.com/Equim-chan/Mortal) | A Rust-based riichi opponent with a [PyTorch training loop](https://github.com/Equim-chan/Mortal/blob/main/mortal/train.py). Use it for matched riichi comparisons. |

The published MahJax specialist has 5.6M parameters. Its authors report about 18 million games in 16 hours on eight A100s. That gives us a workload to compare against. Our generalist’s size and cost remain unknown. The Rust framework selection reflects our deployment requirements. The reference projects establish precedents for the training methods.

[Kuaishou](https://developer.cloud.tencent.com.cn/news/758453) reused one Mahjong framework but trained separate weights per variant. [KataGo](https://github.com/lightvector/KataGo/blob/master/cpp/configs/training/selfplay1.cfg) varies rules during Go self-play. Whether one Mahjong model can play all four families well remains an open question.

### CPU simulation and GPU learning

**Decision.** Use this split for the pilots and the first full training run.

1. CPU workers advance independent Rust tables, run the algorithmic opponents and resolve all rules, deadlines, tile movements, payments and replay events.
2. When a neural seat needs to act, the runner batches seat-filtered inputs across tables using the same frozen weights. Keep routing keys private. Dispatch partial batches before the response budget runs out. A stalled table must not stall the others.
3. Burn runs batched inference on the GPU. Route each result to its original decision. Reject stale results and keep simultaneous replies private until resolution. CPU workers apply the actions and produce training examples.
4. Burn updates the network on the GPU using completed learning trajectories. Publish the new weights between rollout batches. Local games keep their existing on-device inference options.

**When to revisit simulation.** Measure CPU time per table step, queue waits, batch sizes, GPU idle time, transfers and accepted fresh learner decisions per yuan for each training stage. Separate slow tree search and archive writes from time spent in the rules engine. Tune CPU worker count and batching first. Consider CubeCL simulation only if advancing tables still leaves the GPU waiting for inputs. Burn’s use of CubeCL for neural computation does not require a GPU rules implementation.

Before adopting an accelerator path, require better end-to-end throughput per yuan and exact agreement with Rust on the same walls and actions. Check private observations, claims, payments, retirement, mixed table sizes, reused batch slots and replay after each transition. Reject mismatched batches. Keep one authoritative rules definition.

## Training coverage

Follow the [game-first testing sequence](../engineering/methodology.md#play-and-test-the-game-before-training). Run batched self-play using the [same Rust engine](../engineering/architecture.md#shared-rust-engine) as the clients. Before the first model update, verify each training ruleset against the game's reference hands both alone and in mixed batches. Changing a game's position in a batch must preserve its results for the same wall and actions.

Pilot all four families. Verify that every complete run includes all four and log the actual mix at each phase. Measure [coverage by distinct rule](../product/rulesets.md#how-to-count-coverage) across the training and evaluation sets, including rules learned through configurations that have no separate menu entry.

- At the start of each self-play game, sample a family and a valid combination of rules. Feed the resolved rule values to the model. Use regional names for reporting only. Keep the rules fixed throughout the game and the same conditional mix of rules across runs that compare family distributions.
- Count both games that enable a rule and decisions or events where it actually matters. A game with 抢杠胡 enabled may contain no opportunity to exercise it. Check rare cases with targeted positions and report gaps separately.
- To test generalization, withhold valid combinations of individually familiar rules. Compare resolved rule values across training and test sets so a renamed regional ruleset cannot pass as unseen. Report performance with frozen weights separately for familiar combinations, held-out combinations and any genuinely new mechanics.
- Save a [full 牌谱](../engineering/game-history.md) for every self-play and evaluation game, including ordinary hands and losses. Keep the replay archive independent of which decisions are sampled for learning. Link training examples to the game, hand and decision that produced them.
- Learn from the trainer's working batches and resume from checkpoints. Write completed games to the [cloud archive](cloud-infrastructure.md#cloud-game-archive) in parallel. Neither learning nor recovery depends on reading archived games. After each run, keep a [verified local copy](../engineering/game-history.md#keeping-a-run-after-training) for offline replay and [readable extracts for an LLM](../engineering/game-history.md#reading-a-hand-with-an-llm).
- Record requested weights and actual games, decisions and training examples by ruleset for each checkpoint. Differing game lengths and replay sampling can change the mix that reaches the optimizer. Report both distributions.
- Define training, validation and held-out rulesets explicitly. Report strength separately for every supported ruleset, including the family’s 四川 configuration. Verify each supported configuration before claiming the model can play it.

## Three-stage opponent curriculum

**Decision.** Train one generalist network through three stages. Keep the weights and optimizer across stages. The training runner assigns controllers to seats. The rules, scoring and information available to each seat stay the same.

| Stage | Four-player table | Starting positions | What to learn |
| --- | --- | --- | --- |
| 1 · 摸啥打啥 | One learner and three `DrawDiscardBot` opponents | [Hand-building exercises](#stage-1-hand-building-exercises) starting one decision from 胡 | Recognize wins, reach 听牌, widen waits and weigh a bigger payout |
| 2 · 树搜索 | One learner and three [tree-search bots](../engineering/tree-search-bot.md#training-opponent) | Reuse the same kinds of positions, then add earlier starts and full deals | Race opponents who pursue 胡, react to calls and learn the cost of 点炮 |
| 3 · Neural self-play | Four independent seats using the same current policy snapshot | Emphasize full deals and retain targeted starts for weak situations | Improve offense and defense against opponents that improve with the learner |

For 三人局 use two 摸啥打啥 opponents, then two tree-search bots, then three neural seats. Rotate the learner across seats in stages 1 and 2. The selected seat must have a decision at the saved boundary. Respect retirements as the hand progresses.

**Stage 1 · `DrawDiscardBot` (摸啥打啥).** These seats discard the tile just drawn whenever legal. They pass optional claims and decline optional wins, including 自摸. If 定缺 forces another discard or there is no new draw, choose a legal discard in stable order. Use a deterministic legal choice for other mandatory decisions. Never bypass the engine or skip settlement. These opponents use no neural inference and have no player-facing difficulty level.

**Stage 2 · `TreeSearchBot` (树搜索).** Reuse the same deterministic bot that powers 初学者 and the engine tests. It searches for winning hands, considers calls and takes legal wins. Both algorithmic bots run without learned weights.

**Head training schedule.** Initialize all four heads once. Keep the same architecture across stages and difficulty checkpoints. Only fresh neural decisions enter PPO. Record all seats’ actions for replay.

| Stage | Policy and value | Opponent prediction and discard risk |
| --- | --- | --- |
| 1 · 摸啥打啥 | Train on the learner’s decisions | Disable both losses. Scripted passes give no evidence of safe discards. |
| 2 · Tree search | Continue training the learner | Evaluate the training data. Verify observed claims, payments and sample coverage against Rust. Keep both losses at zero and withhold untrained predictions. |
| 3 · Neural self-play | Train on each active neural seat’s own trajectory | Train both heads jointly with policy and value from observed outcomes. Validate each estimate separately on held-out games. |

Save the stage, active losses, weights and validation status with each checkpoint. Continue from 筑基 without resetting the shared network. Refresh the shared snapshot between rollout batches.

**Graduation tests.** Freeze held-out shapes and minimum progress criteria before each assessment. Set a [game count for each run](cloud-infrastructure.md#game-limits-and-cost-tracking). If a test fails, diagnose and retain the last verified checkpoint.

1. **Stage 1.** Beat the untrained starting point on unseen beneficial wins, reaching 听牌, 多面听 and payout choices, with positive net improvement on matched starts. Exclude exercises solved by a legal-action label alone. Do not infer defensive ability from opponents that never win.
2. **Stage 2.** Return to mostly full deals. Require a [high tournament win rate against tree search](#qualifying-for-筑基) on every supported edition. Check independent defensive situations and penalty frequency before advancing.
3. **Stage 3.** Beat the previous accepted level on fresh rotated deals per edition, meet [arrangement requirements](#routine-arrangement-and-occasional-bluffing) and reject regressions on obvious wins, repeated fines and inappropriate calls. Apply a separate external standard to 鬼神.

### Stage 1 hand-building exercises

Work backward from a win. Design each exercise around one decision the learner can make from its own hand, its melds, the current draw or offer and the rules. Begin with a short path to a result. As the learner improves, move the starting point earlier and keep sampling previous skills.

| Order | Skill | Where to resume | What to check on unseen positions |
| --- | --- | --- | --- |
| 1 | 胡牌 | Immediately after a draw or just before responding to a discard. Pair a legal win with a near miss. | Track missed 自摸, missed 接炮 and false 胡 separately. Include rules that restrict the win source or require clearing 定缺. |
| 2 | 打听 | One discard can reach 听牌 while others break the hand. | How often does the learner find any legal discard that leaves a wait? Accept equivalent choices. |
| 3 | 多面听 | Several discards leave 听牌. Hold payout and other conditions equal. Start with 单听 versus 两面听, then add overlapping sequences and 三面听. | Count distinct legal winning tile types and available copies separately. Test whether the learner finds the wider wait when both measures agree. |
| 4 | 进张 | Start at 一向听, then 两向听. Include hands where breaking an apparent set opens more ways to improve. | Measure draws to 听牌, the fraction reaching 听牌 and the fraction winning before the wall runs out. Include failed hands. |
| 5 | 大胡与小胡 | Offer a fast, lower-paying route and a narrower, higher-paying route. Vary the payout cap and draws remaining. | Compare net 金豆 over matched continuations. Check whether the choice changes when the trade-off changes. |

**First exercise.** With 缺条 cleared, give the learner 二三四五六万 · 一二三筒 · 五五筒 · 七八九筒. In a ruleset allowing ordinary 自摸 and 接炮, 一万、四万、七万 each complete the hand. 九万 does not. Offer each tile separately, both as a draw and as a discard. Include non-winning offers so always declaring 胡 fails. Then vary the suits and sequence positions where the rules permit.

**Keep opponent reading for stage 2.** Keep the normal seat observation and decision interface. For the first exercises, hold irrelevant public evidence constant within a comparison. Vary it across examples without changing the skill being tested. Exclude cases where depleted waits, opponent intent or deal-in danger determine the preferred discard. A current offer still matters for 接炮. In stage 2, revisit the same shapes with public discards that [change the best wait](../engineering/architecture.md#worked-test-cases) and opponents who can win.

**Build the exercise pool.** Author a target condition and a contrasting case for each skill. Find matching decision boundaries in seeded games or construct a legal deal and replay it to the boundary. Verify both cases with the ruleset and independent expected results. Use several compatible deals per shape, each with its own fixed wall. Never rearrange a wall after play begins. Keep related variants in one split and reserve unfamiliar shapes for evaluation.

Use skill tags to balance sampling and report progress. Keep tags, expected answers and future outcomes out of model inputs. The learner selects from the ordinary attempt list and receives the normal settlement reward. Use the checks above to diagnose what it learned. Review each skill separately before moving on so good results on easy 自摸 cases cannot hide weak 多面听 play.

## Fair play in self-play

Use the [engine’s seat assignments](../engineering/architecture.md#seat-assignment) to run four bots in 四人局 or three bots in 三人局. Self-play requires zero human seats. Follow the [opponent curriculum](#three-stage-opponent-curriculum). Neural seats share weights and keep separate observations, decisions and rewards.

**The model has to earn its reads.** Rust builds the [seat-specific input](../engineering/game-engine.md#seat-access-and-bot-inputs) before encoding. All four heads share that same permitted input. Apply the [same information rules](../product/requirements.md#fair-play-and-the-牌山) from the first training decision through the final 鬼神 checkpoint. The simulator needs the full deal to run a hand. Every head receives only what that seat could know at that moment.

- **Seat inputs.** Use the seat’s own tiles and observations so far, public scores, rules, discards, calls, revealed indicators and the publicly knowable wall count. Respect the ruleset for transparent tiles and the setting for visible movements. Derive the available actions, their order and masks from that same evidence. Resolve competing calls privately in the engine.
- **No hidden inputs.** Exclude the real wall order and unseen contents, deal seed, concealed opponent tiles, private responses, future events and replay identifiers. Share weights across players while keeping each seat’s observation history separate. Prevent other seats in a GPU batch from influencing a decision through shared activations or batch statistics. Restore only the selected branch’s history on rewind.
- **Learning signal.** Use actual outcomes to compute rewards and returns after play. Keep full 牌谱 and 神视角 data outside the learning batch. No full-state critic, hidden-tile targets or demonstrations chosen with knowledge of the deal. Search bots may simulate plausible hands and walls sampled independently from the seat’s evidence.

### Learning what rules mean

**Proposal.** Let Rust parse and validate the [rule language](../engineering/rule-language.md#rules-for-the-playing-model). The network learns how the resulting rules change the value of a move. The action list alone cannot convey this. Two games can offer the same discards and reward opposite choices.

Start with a versioned table of named fields for supported rule combinations. Encode switches, alternatives and numerical parameters separately. Encode who pays, who receives, when a payment triggers and how the amount is calculated. Preserve associations between conditions and consequences. Two penalties with their amounts swapped must produce distinct inputs.

| Rule | Public rule features | Evidence supplied at the decision |
| --- | --- | --- |
| 定缺 | Whether a suit must be cleared, discard priority, win restrictions | Own chosen suit and hand |
| 血战到底 | Whether winners retire, when play ends | Active seats and recorded wins |
| 查叫 | Wall exhaustion trigger, eligibility, payment formula and cap | Remaining draws, own hand and public evidence about opponents |
| 杠上花 | Qualifying replacement cause, award and combination rules | Own draw cause and applicable visible events |

Feed these fields into the shared backbone alongside the seat observation. All four heads use the result. Prepare the static fields once per resolved ruleset. Keep the evolving facts in the observation. The model can know how 查叫 works without learning whether 西 is actually 听牌 from the simulator.

**Test understanding with the same weights.** Use paired positions with identical observations and candidates apart from one rule. In the [last-discard example](#the-last-discard), changing only the 查叫 payment from 0 to 200 reverses the preferred discard. Test values on either side of the illustrative 80 金豆 break-even point. Score the policy’s choice and the value estimate separately. During stage 1 use similar pairs that vary the 碰碰胡 payout cap. Include a control where only the ruleset name changes and require identical model inputs.

**When to try a learned rule encoder.** If the fixed fields cannot capture the supported combinations cleanly, compare them with a small encoder over typed clauses. Each clause retains the trigger, nested conditions, effect, arguments and precedence. Combine the clause representations before the shared backbone. Compare both designs at equal training cost on withheld combinations of familiar rules, including inference latency on the target devices. A checkpoint needs explicit validation for genuinely new mechanics.

### Two ways to observe discards

**One checkpoint accepts exactly one discard view per decision.** The source determines which evidence is available. A disordered 牌河 can occur under any ruleset. The client or training runner selects the view before inference.

| Input | What the model receives |
| --- | --- |
| Ruleset | Public features compiled from the active DSL rules, including penalties and scoring |
| Current hand | The learner’s tiles, known draw, declared sets and restrictions such as 定缺 |
| [理牌](#tile-arrangement-input-and-output) | Own layout and the permitted view of each opponent’s layout and movements |
| Discards, exactly one view | Ordered lists by seat **or** a single unordered count per tile kind |
| Decision context | Phase, current offer if any, visible melds, other known table facts and the engine’s ordered attempts |

**Output.** Select one concrete action from the supplied attempts, including any tile arguments. Both views use the same action vocabulary. The other heads can estimate value, opponent claims and discard risk from the available evidence. A photo recommendation leaves the real table unchanged.

| View | Example | What the model can use |
| --- | --- | --- |
| Ordered by seat | 东 discarded 三万 then 五筒. 南 discarded 三万. 西 and 北 have empty piles. | Ownership and order within each pile. Full turn order is available only when observed. |
| Pooled counts | 三万 × 2, 五筒 × 1 | Visible copies of each kind. Owner and order are unknown. |

Use the ordered view only when attribution and within-seat order are reliable. For [拍照问牌](../product/future-ideas.md#1-拍照问牌), count the recognized tiles in the pile. Preserve duplicate copies and rule-relevant variants. Moving the tiles around or changing the camera scan order must give identical model inputs. A known empty pile has zero counts. A partly obscured pile has confirmed counts and a partial-coverage flag. With no discard evidence at all, offer hand-only analysis or request more evidence before calling the playing policy.

Keep the current offer separate from the pile. For a 碰 or 胡 decision, confirm the offered tile and any source information required by the rules. Count that physical copy once. If a claim succeeds, the tile moves from the pile to its meld. Confirm missing facts that affect the available choices before recommending an action.

**Train both views.** Sample the view before the rollout and use it consistently for that table. For pooled examples, strip per-seat rivers, discard-linked movements, event sequence numbers, call histories that identify prior discards and all features derived from the removed evidence. Keep public melds and the current offer. Retain the sampled view when computing the PPO update. The model never gets the original ordered history as a side input.

**Check both views on held-out games.** Compare play and risk calibration separately. For pooled inputs, permute the pile and reassign historical owners while holding all supplied facts and choices fixed. Require identical encoded inputs and deterministic output. In ordered mode those differences must remain representable. Test partial coverage separately and never infer an opponent’s exact discard sequence from tile counts.

### Encoding one decision

The encoder accepts only `PolicyInput`. Give every head the same seat-relative frame. Put the observer first, then the other assigned seats in turn order. Retain dealer, winds and actor relative to the observer. Keep a stable slot for a retired winner and mark it inactive. A padded fourth slot in a three-player batch has no observations, actions or targets. Keep separate masks for assigned seats and active seats. Rotating the observer never changes the engine’s seat IDs.

- **Tile availability.** For each tile kind, subtract distinct copies currently accounted for by the observer from the ruleset inventory. Use its hand, visible melds, unclaimed discards and other known locations. An offered discard moving to a 碰 counts once throughout. Never subtract opponents’ concealed tiles or inspect the wall. Treat the result as an upper bound on unseen copies, including those held by opponents. Keep this feature out of [the tree-search bot’s hand-only search](../engineering/tree-search-bot.md#searching-the-next-draws).
- **Action encoding.** Score the engine’s ordered attempts. A slot maps back to one concrete action in that decision, including arguments, tile variants and choice of meld. Expose only the possible attempt slots to the neural policy. Keep the legal subset out of all network inputs, including auxiliary heads. Rust retains it for adjudication and diagnostics. Group equivalent copies once when their retained hand, future effects and visible movements agree. Preserve distinct red tiles and observable choices. Select a stable representative for equivalent executions. Keep penalizable mistakes selectable. Reject a batch that would truncate a candidate. At settlement, retain reward targets and omit action sampling.
- **Private features.** Never feed actual opposing waits, original missing-suit counts or true 清缺 progress to a head. Estimate them from permitted history. Even a single count or flag can leak private state. See the [counterexample from the source review](../engineering/engine-source-review.md#when-a-count-reveals-a-hidden-tile).

### Test for hidden information leaks

Before training and when validating a checkpoint, run these checks on CPU and batched GPU paths. A failure blocks use of that training path or checkpoint until the cause is resolved.

1. Construct two valid deals with identical evidence for the acting seat through a particular discard decision. Give 东 the decision. Change only unseen tiles so that 三万 would deal into 西’s win in one deal and be safe in the other. Verify that neither the input nor the action mask warns 东. Separately swap two unrevealed future draws.
2. With the same weights and decision randomness, require identical encoded observations, candidate order and masks, matching outputs from every enabled head within numerical tolerance, and the same chosen action. Repeat with different batch neighbours, after a saved-position restore and with 神视角 toggled. Hold a simultaneous claim window open and vary another seat’s still-private response. The remaining seat’s input must stay identical.
3. Force the 三万 discard in both test hands. Verify that the engine resolves the two outcomes correctly. The bot may react once the difference becomes observable. On fresh held-out deals, measure playing strength by [tournament results](#tournament-scoring).

## Shared playing model

- **Rules engine** — Each versioned ruleset defines tiles, setup, legal actions, scoring and when play ends. Produce an observation for the acting seat containing only its hand and public information.
- **Hand analysis** — The player and teacher own [hand analysis](../engineering/architecture.md#scoring-and-hand-analysis). Compute waits, 向听数 and improving tiles from permitted observations when needed. The engine scores individual winning hands.
- **Model input** — Encode the rule settings alongside the observation. Include the win threshold, payment rules, available calls and whether winners keep playing. The same discard can deal into a win in 鸡平胡 and be safe from an immediate win in 推倒胡.
- **Decision** — Use the same [event-driven decisions](../engineering/architecture.md#when-the-playing-model-runs) in play and self-play. Each inference takes a fresh seat observation and returns one predefined action with its tile or suit arguments, including 过 when available. Skip automatic draws and pass-only windows. Keep explicit choices in manual procedure practice and keep each seat’s candidates private.
- **Procedure practice** — Use the engine’s `attempts` list for live play and self-play. Mask every impossible action, including a supported action blocked in this phase. Reject malformed commands separately. Keep [rule-defined mistakes](../engineering/game-engine.md#attempts-and-legal-moves) selectable, including 碰 on the bot’s own discard turn. Record the sampled attempt, its log probability and the actual 金豆 loss. The engine applies the penalty and recovery without moving tiles illegally. A [watchdog failure](../engineering/game-engine.md#time-limits-and-stalled-bots) supplies no gameplay reward or training example.
- **Training** — Collect fresh decisions with a frozen copy of the current policy. Record the chosen action, log probability, value and rewards for each learning seat. Compute returns per seat, including settlement payments owed after a seat stops acting. Use the batch for a bounded number of PPO updates, then collect fresh play. Keep the rollout sampling policy fixed across comparisons. Normalize learning targets per ruleset so large score units cannot dominate training. Evaluate in original units. See [multi-task reward scaling](https://arxiv.org/abs/1809.04474).
- **Reuse specialists** — Use existing specialist models as external benchmarks on seat-only inputs. For a separate [policy distillation](https://arxiv.org/abs/1511.06295) experiment, use demonstrations only if permissions and rules match and the specialist’s training and decisions meet the same information restrictions.

### The last discard

For 金豆 play, train the real-time policy to maximize the seat’s expected net change through settlement. Include public draws remaining, active seats, the seat’s own waits and the ruleset’s [settlement rules](../product/rulesets.md#sichuan-settlement-checks). Estimate opponents’ readiness and likely payments from visible evidence. Never supply their actual waits or the remaining tile identities.

**Controlled example.** Two seats remain in 血战到底. On the final discard, assume the opponent is ready in every sampled continuation, with different possible waits. Both players have cleared their missing suits. The figures below are illustrative and all other transfers are zero.

| Choice | Outcomes in the sample | Expected net 金豆 |
| --- | --- | --- |
| Keep 听牌 | 20% chance of paying 400 for 点炮. Otherwise both are ready and pay nothing. | −80 |
| Break 听牌 | No 点炮 in the sample. Pay 200 for 查叫 in every continuation. | −200 |

Keeping 听牌 is worth 120 金豆 more on average, even with no draw left to win on. Repeat with 查叫 disabled and the safer discard wins by 80. Use this pair to verify the evaluator and test whether the same checkpoint adapts to the rule change.

Earlier in the hand, follow each possible continuation through settlement. A 点炮 can leave the discarder still playing and liable for 查叫 later. Count each transfer once in the return. A separate reward for 听牌 or a fixed extra loss for 点炮 would distort the trade-off. The local policy learns from these returns and can act without running a full simulation on every turn.

### Shared evaluator

Expose a read-only evaluation call that the [online teacher](../product/teacher-agent.md#choosing-how-to-answer) can use without advancing the game. Use Rust for exact calculations. Run the shared local network once per position for the learned outputs. Each head can have its own learned layers while sharing the representation of the hand, public history and active rules.

| Output | What it supports |
| --- | --- |
| Policy | Rank the seat’s candidates for the current decision window. |
| Value | Estimate the seat’s expected return from the current position. Use [paired simulations](../product/teacher-agent.md#proposed-decision-review) to estimate the difference between two actions. |
| Opponent prediction | Estimate the probability of each opponent publicly claiming 胡 given each candidate discard. Several tiles can be dangerous to the same opponent. Their probabilities need not sum to one. |
| Discard risk | Estimate the probability of paying at least one winner and the mean total 金豆 paid for that discard, including zero when nobody wins on it. Resolve multiple winners under the active ruleset. |

**Can 团子 win on 三万?** A player may decline a winning tile or lose priority to another player. To estimate legal waits, sample plausible hands from the acting seat’s evidence and check each with Rust. Label this estimate separately from the chance of an observed claim. Keep exact concealed hands out of training. Use the actual hand only for authorized replay checks.

Keep exact facts, action preferences and outcome estimates distinct. A policy preference of 70% for a discard says nothing by itself about the probability of winning. Jev can serve as an experimental decision maker on selected recorded positions using the same legal choices. Keep ordinary bots, self-play, grading and checkpoint tournaments independent of paid services.

### Testing the auxiliary heads

- Check one batch per stage. Confirm that the two auxiliary heads receive no parameter updates in stages 1 and 2, then verify both learn from eligible stage 3 examples. Verify the same four outputs survive save, restore and export.
- Train auxiliary predictions on the actual discard and public resolution. Mask unplayed alternatives and unobserved responses. A pass gives no proof that a tile was safe. Check rarely played discards separately in controlled self-play before quoting probabilities for them.
- On held-out games, compare tournament results, probability calibration by ruleset, error in expected 金豆 loss, device latency and peak memory. Compare the risk head with payments estimated from joint simulations. Keep all four heads. Expose an auxiliary estimate to coaching only for a checkpoint, ruleset and observation mode where its calibration has passed review. Report unavailable outputs as unknown. Never convert them to zero risk.

## Tournament scoring

**Initial objective.** For each seat learn the undiscounted net change in 金豆 from its decision through final hand settlement. Count every transfer exactly once, including refunds and payments after retirement. Reconcile each seat’s total with final minus initial balance and all seats plus the pot to zero. A resumed exercise starts at its saved balance. Count only subsequent changes. Keep tournament placement separate from training rewards and practice grades. A future placement objective needs the match state and a defined terminal prize.

**Rank models by their final standings after a fixed number of rounds.** Use the standard tournament format for the selected [ruleset](../product/rulesets.md#ruleset-selection) where available. Record the format, round count, scoring and tiebreakers before play.

For a table that settles directly in points or chips, add each seat’s net gains and losses across all rounds. The highest total wins. If the tournament awards points by placement, use those points for the standings and keep the underlying scores for analysis. Report standings separately for each ruleset.

For example, in 四川血战到底 a model can 胡 more often yet finish behind an opponent that earns more on its wins and loses less on its discards. Count every payment through final settlement. Use win rate and [decision tests](#decision-tests-during-training) to explain the result.

**The standings are final.** Skill scores, luck estimates and teacher judgments carry no weight in the result. If a model consistently wins with moves the evaluator marks as mistakes, use those hands to test the evaluator. They may reveal a strategy worth teaching.

## Difficulty from self-play checkpoints

A **checkpoint** is a saved version of the network at a specific point in training. Keep the training state for resuming work. A device only needs the weights and input description for each level it runs. Measure actual download size, cold-start time and peak memory with several different opponents before deciding what to bundle or download. Share loaded weights across equal levels and recheck strength after compression.

**Train one generalist through the [three stages](#three-stage-opponent-curriculum).** Freeze a copy of the weights at the end of stage 2 for 筑基. Continue stage 3 from that exact checkpoint with the same optimizer state. The four neural opponents are saved versions of this one model. Each remains selectable after training moves on.

| Difficulty | Source | Completed stage 3 self-play games |
| --- | --- | --- |
| [初学者](../engineering/tree-search-bot.md) | Fixed hand-only tree search | No neural training |
| 筑基 | Stage 2 checkpoint that [qualifies against tree search](#qualifying-for-筑基) | 0 |
| 心转手 | First validated step above 筑基 | N₁ |
| 上层 | Later checkpoint that beats 心转手 | N₂ > N₁ |
| 鬼神 | Strongest validated checkpoint above 上层, with demonstrated expert strength | N₃ > N₂ |

**Count games once per table.** Start the counter at zero when neural self-play begins. Count each completed game from a fresh deal once, regardless of seat count or the number of winners in 血战到底. Track mid-game scenario completions separately. Exclude evaluation games and duplicate replays. Preserve both counters on resume and record the run ID, parent checkpoint, update step and ruleset mix with every snapshot.

- **Collect candidates.** Save the stage 2 boundary even if it falls between periodic saves. Early in stage 3, try saving at 1,000, 2,000, 4,000, 8,000 completed games and so on, plus the final checkpoint. Choose N₁, N₂ and N₃ after measuring the learning curve. More games can produce a plateau or regression.
- **Rank by play.** Compare [tournament scores](#tournament-scoring) against the same frozen opponents on each ruleset. Separately check that opponents are suitable for practice. Reject snapshots that routinely miss obvious wins or repeat nonsensical moves. Watch weaker bots play to see whether they make plausible beginner mistakes.
- **Verify the gaps.** Apply the [筑基 benchmark](#qualifying-for-筑基) on every supported ruleset. If it falls short, continue stage 2 before advancing. Test adjacent levels on fresh deals with seats rotated and lineups reversed. Require a meaningful score advantage with a 95% confidence interval above zero for each ruleset. Skip flat or regressed checkpoints. If the run cannot establish a distinct higher level, leave that level unassigned.
- **Export only selected weights.** Use one shared checkpoint per trained level (筑基, 心转手, 上层 and 鬼神) across all supported rulesets. Switching rulesets leaves the checkpoint unchanged. Keep optimizer state and unused snapshots out of the game. Measure total download size and peak memory with coaching enabled.
- **Check offline strength on each target.** Benchmark decision latency and memory with two or three local opponents, including the largest mixed lineup. Snapshots of the same network can differ in strength while costing the same to run. If local inference is too expensive, test a smaller search budget where applicable or a quantized export and recheck its strength. The [offline difficulty ceiling](../product/requirements.md#opponent-difficulty-required-from-the-first-playable-version) can vary without a separate training run per platform.

### Qualifying for 筑基

**A high tournament win rate against the frozen 初学者 bot is required before stage 3.** Finishing a pilot or winning more individual hands is insufficient. Use the same generalist checkpoint on every supported ruleset edition. Score each edition independently.

- Play one candidate against three copies of [`TreeSearchBot`](../engineering/tree-search-bot.md#training-opponent), or two for 三人局. Pin the bot version, search budget and tie-breaking. Use fresh full games with normal settlement. Rotate the candidate and the bots through all starting positions on the same deals. Track each bot’s score across rotations.
- Count a tournament as won if the candidate finishes strictly first on total [tournament points](#tournament-scoring) across the rotations. Keep ties in the denominator. Freeze the number of games per tournament, scoring and sample size before testing. Use independent deals across tournaments.
- **Proposed starting target.** Win at least 70% of tournaments on each edition. Also require a meaningful positive average score margin over the bots with a 95% confidence interval above zero, grouping rotations together by tournament. Report results with reversed lineups separately.
- Use validation deals to decide whether to continue a pilot. Confirm the chosen checkpoint on unseen tournaments, check for missed wins and repeated penalties, then freeze 筑基. If the model needs more work, continue stage 2 and use fresh confirmation deals after tuning.

## Mac mini benchmarks

**鬼神 requires a high tournament win rate against existing open-source Mahjong models.** Pin the opponent version, rules, scoring, match length, sample size and required high win rate before testing. The exact target is still open. Start with matching four-seat riichi editions of [MahJax](https://huggingface.co/nissymorimori/mahjax-baselines) and [Mortal](https://github.com/Equim-chan/Mortal) where weights and rules allow. Never relabel a red-five benchmark as WRC. Report unsupported families as untested.

- One paired block uses the same sequence of walls and dealers. Rotate one candidate against three references through four seats and reverse the lineup for another four matches. Use six matches at three seats. Compare per-seat tournament points across rotations. Define a tournament as a fixed group of blocks. Report the fraction of independent tournaments won, ties separately, point margin and uncertainty. Require the predeclared high win rate and a positive score advantage. A single winning match cannot qualify.
- Run two tracks. The **matched track** hides movements for both sides. The **table track** gives our model permitted observations of the reference’s simulated automatic arrangement. Insert locally into existing suit blocks, vary initial block order and hold out sorting patterns. Keep the reference model’s actions unchanged. Report the two results separately. Distinguish the value of reading layouts from underlying strength. Estimate reading accuracy on held-out hands after settlement. Never assume the arrangement uniquely reveals tiles.
- Test grading quality separately from playing strength. Changing an opponent cannot change historical grades. Use fresh test deals after any tuning.

Use the Mac mini by default for checkpoint tournaments, decision tests and repeatable regression checks. Run the shared Rust engine without the UI, timers, teacher or LLM. Load exported weights and disable learning. Queue each checkpoint as it arrives so cloud training can continue or shut down independently.

- **Check the simulator.** Four copies of one checkpoint can reveal crashes, illegal actions, reward timing and game length. Identical opponents alone cannot measure improvement.
- **Measure strength.** Play candidates against the same frozen reference pool, including previous checkpoints. Within each ruleset reuse deal seeds, rotate seats and reverse lineups. Group uncertainty estimates by deal seed. Keep final tests separate from validation.
- **Size the workload.** Measure sustained games per second per ruleset, memory use and coaching latency with a short local run. Forecast completion time from the total games including rotations. Pause or throttle evaluation if it interferes with the teacher. Benchmark mobile latency separately on actual devices.

## Decision tests during training

- Run each candidate through the [same decision scoring](../product/teacher-agent.md#shared-decision-scoring) used for human assessments. Give each checkpoint the same synthetic positions, seat observations and action budget for its ruleset. Record its first choice under the deployed action selection policy. Never let the candidate grade itself.
- Track costly mistakes per 100 scored decisions, raw counts and scoring coverage by skill alongside full-game results. If a winning checkpoint passes on calls the evaluator favors, replay those positions to see what the model gains by keeping the hand closed.
- Calibrate the [player tiers](../product/teacher-agent.md#rating-through-ordinary-play) by running validated checkpoints through the same sampling and grading process used in ordinary play. Vary opposition and test the stability of the proposed calibration window across fresh games. If adjacent reference levels overlap, report scores and defer that boundary.
- Use a fixed validation set to diagnose regressions during training. Keep a separate, unseen test set for final comparisons. Exclude both sets and their answers from imitation examples, gradient updates and reward calculations. Generate fresh practice examples for weak skills.
- For a direct comparison with Dylan, run the checkpoint locally on the exact assessment set he completed. Keep human answers on the device. Compare only when the same information was available to both, including any visible tile movements.
- Keep the [full-game strength tests](#difficulty-from-self-play-checkpoints) for ranking opponents. A new model may discover a better strategy than the frozen evaluator recognizes. Investigate disagreements on fresh deals before revising the scoring table.

## Training run comparison

Use [as many pilots as needed](cloud-infrastructure.md#pilots-and-baseline) to reach 筑基. Set each pilot’s game count below the planned full run. Review the Mac mini results before scaling up. Keep the qualifying stage 2 checkpoint and its stage 3 descendants together for the [difficulty ladder](#difficulty-from-self-play-checkpoints). No level needs a dedicated training run.

Select checkpoints by playing strength across supported rulesets. Do not train, condition or select models for different playing styles. Decisions to push or defend depend on the current position, rules and scoring objective. Exclude cross-hand opponent profiles and character identity from model inputs.

**Hypothesis** — 四川血战到底 may be easier to learn and faster to simulate. A hand can produce three distinct winners before the wall runs out, which may give more seats experience completing a hand. Does increasing its share of self-play help the generalist learn faster across all four families?

The schedules below are optional full-run comparisons. Choose follow-ups based on the benchmarks. Test one change against the baseline, hold the remaining conditions fixed and count fresh learning-seat decisions.

### Experiment 1 — Does the order matter?

Compare three generalist runs starting from the same initialization. The proposed orders are hypotheses about transfer. Difficulty depends on what the agent actually learns.

| Run | Order of introduction |
| --- | --- |
| Mixed baseline | All four from the start, equally represented |
| 四川 first | 四川血战到底 → 广东 → 国标 → 日本立直 |
| Reverse | 日本立直 → 国标 → 广东 → 四川血战到底 |

Keep previously introduced rules in rotation. Use one network and optimizer throughout. Match total games per family so the earlier rules do not automatically receive more games. Finish every run with the same balanced mix. The following example allocates 100 equal shares of the game count across the whole run. Columns follow the order of introduction in either staged run.

| Phase | First | Second | Third | Fourth | Total |
| --- | ---: | ---: | ---: | ---: | ---: |
| Introduce first | 8 | 0 | 0 | 0 | 8 |
| Add second | 4 | 12 | 0 | 0 | 16 |
| Add third | 4 | 4 | 16 | 0 | 24 |
| Add fourth | 4 | 4 | 4 | 20 | 32 |
| Balanced finish | 5 | 5 | 5 | 5 | 20 |
| Total | 25 | 25 | 25 | 25 | 100 |

Evaluate all four at every boundary, including immediately before introducing a new ruleset. Compare how quickly it learns after introduction, how much earlier skills decline, and whether differences persist after the balanced finish. Compare each family at matched exposure as well as matched total games. This tests whole schedules. A fourth run can check sensitivity to a new seed, but a single repeat cannot establish a winner.

### Experiment 2 — Does the overall mix matter?

Use constant sampling probabilities throughout each run. These shares of self-play games are illustrative. Choose the exact weights before training.

| Mix | 四川血战到底 | 日本立直 | 国标 | 广东 |
| --- | ---: | ---: | ---: | ---: |
| A · Balanced | 25% | 25% | 25% | 25% |
| B · More 血战到底 | 40% | 20% | 20% | 20% |

| Run | Ruleset mix | Seed | Purpose |
| --- | --- | --- | --- |
| A1 | Balanced | 1 | Establish the generalist baseline |
| B1 | More 血战到底 | 1 | Test the effect of changing the mix |
| A2 | Repeat A1 | 2 | Measure variation in the baseline |
| B2 | Repeat B1 if the fourth run fits | 2 | Check whether the effect repeats |

Hold the total game count and starting-position mix fixed. Report differences in learner decisions and updates. With three runs, treat B1 as exploratory. Even two paired seeds give only preliminary evidence.

### What to measure

For either experiment, compare checkpoints at equal numbers of completed games. Report updates, elapsed time and cost alongside strength. Use the same unseen deals, opponents and seat rotations within each ruleset.

- **Pace** — Record decisions per hand, time to first 和牌, time to final settlement, hands per second and decisions per second. Play continues after a win in 血战到底. An early first win can coexist with a long hand.
- **Winning opportunities** — Count hands with zero, one, two or three distinct winners. Measure the share reaching three winners and winning seats per 1,000 decisions at early and late checkpoints. Track the first and subsequent winners separately because fewer opponents remain.
- **Learning signal** — Measure when each seat receives a nonzero reward under the actual reward schedule, including losses, and how many decisions precede it. If training uses only final scores, three winners need not produce earlier feedback. Keep the scoring objective fixed while testing the mix.
- **Generalist strength** — Compare time and cost to reach ruleset-specific benchmarks. Report each family, the weakest family and an equally weighted average of normalized results. Keep evaluation weights fixed across runs. Check whether the model learns other rules faster, holds steady or loses ground as 四川 exposure rises.

For each checkpoint, save first choices on the same validation positions. Score them once with a frozen independent evaluator on the Mac mini, then compare [candidate skill metrics](../product/teacher-agent.md#skill-metrics) on those records. Reuse simulation results when the required inputs match. Compare each metric with results on fresh matched deals and check whether it catches regressions within a skill. Keep final test deals untouched until the comparison plan is fixed.

## Starting from saved positions

**Experiment.** Can the model practice more decisions around 听牌 per GPU-hour by starting some games partway through a hand? Measure how many turns it takes to reach 听牌 under each ruleset, including those with 东南西北中发白. Include hands that end before the seat reaches 听牌.

Before the first neural run, use seeded tree-search games and verified [stage 1 exercises](#stage-1-hand-building-exercises) to build a training-only pool. [Extract positions](../engineering/game-history.md#positions-for-future-training) before the learner chooses a win, discard or response. For simultaneous replies, resume before the entire window. Later runs can also draw on previous training games. Save the full state once and deserialize it for repeated starts. Select positions from the acting seat’s evidence before the choice, independently of the recorded answer, future draws, opponent hands and eventual winner.

### Two discard decisions to practice

Assume 四川麻将 with 缺条 cleared, ordinary sets and a pair, and no other visible copies of the winning tiles. Use the player’s hand analysis to enumerate waits and the engine to price each legal win under the chosen ruleset. Count distinct winning tile types and unseen copies separately. Unseen copies can be in other hands.

| Training case | Position before discarding | First choice | Second choice |
| --- | --- | --- | --- |
| 多面听 | 二三四四五六万 · 一二三筒 · 四五六筒 · 八八筒 | 打四万 leaves 一、四、七万, three types and ten unseen copies | 打二万 leaves 二、五万, two types and six unseen copies |
| 大胡 or 小胡 | Exposed 碰 of 一万、五万、九万 with 三三四六六筒 concealed | 打四筒 leaves 三、六筒 for 碰碰胡, four unseen copies | 打三筒 leaves 二、五筒 for an ordinary win, eight unseen copies |

In the first case, count the discarded 四万 as visible. In the second, choose a ruleset where 碰碰胡 pays more than an ordinary win. Stage 1 varies remaining draws and payout caps. From stage 2, vary visible discards and deal-in danger as well. The objective is expected net 金豆 through settlement. Neither example supplies a fixed action label.

### Training and evaluation

- Restore the complete table with fresh decision keys. Assign controllers for the [current stage](#three-stage-opponent-curriculum) to the active seats and preserve their normal information limits. Keep earlier moves as context. Collect fresh PPO actions, log probabilities and rewards only from the resumed decision onward. Preserve earlier balances and outstanding liabilities without paying prior rewards again.
- From stage 2 onward, mix these starts with fresh deals and other situations such as defending while already 听牌. Keep every continuation of a deal in the same split. Limit reuse per source deal and measure coverage by ruleset, starting player count and active seats.
- Compare fresh-only training with mixed starts at equal total cost, including extraction and loading. Track decisions of each kind per GPU-hour and time to reach the same 金豆 results on unseen full games. Check opening play separately. Earlier choices have a longer delay before settlement, so keep measuring how well the model reaches strong positions from the deal.

## Tile arrangement input and output

**理牌 is a policy action.** The existing policy head can return [`Action::Arrange`](../engineering/game-engine.md#tile-arrangement) with a specific tile insertion, split or merge. For example, after drawing 八筒, 团子 can move it between two concealed tiles. Rust commits that move and asks 团子 again for the outstanding play. Discarding 三万 directly is also an option. Other bots see permitted evidence at their next decision and stay idle meanwhile.

**Proposed limit.** Offer one optional neural edit just after an ordinary or replacement draw, before discarding. A 碰 without a draw does not trigger this step. The engine separately permits all active seats to arrange off turn. Never offer it in a simultaneous response, a forced transition, a photo recommendation or a fixed discard exercise. Use one probability for choosing to arrange versus playing directly, then score the concrete edits conditional on arranging. This prevents hundreds of possible insertions from crowding out 胡 and 打牌. Return one action per inference. Record the combined probability of the chosen edit for training. Keep both decisions linked to the same obligation. No immediate reward for movement, extra turn, extra time or duplicate settlement credit.

### Routine arrangement and occasional bluffing

**Routine 理牌 is a skill we train and require for release.** A model that wins while leaving every retained draw at the far right fails this requirement. The [runner’s automatic sorter](../engineering/game-engine.md#runner-and-bot-interface) groups the opening hand for every bot and preserves local suit order thereafter. Avoid a fixed 万、条、筒 convention. Both algorithmic bots continue with automatic sorting. Neural seats learn to organize their own hands during play.

| Controller | Normal behavior | Deliberately misleading placement |
| --- | --- | --- |
| 摸啥打啥 and 初学者 | Automatic throughout play | Never |
| 筑基 and 心转手 | Policy chooses useful grouping or direct play | Disabled |
| 上层 and 鬼神 (proposed cutoff) | Same routine behavior on most turns | Occasionally eligible after separate validation |

**Teach the action directly.** Alongside normal play, train the existing policy head on examples of routine edits from the acting seat’s evidence. Include several sensible arrangements, such as inserting 五万 between 四万 and 六万, grouping a pair or separating suits into two rows. Include direct play when the tile is discarded immediately, already fits at the edge or wins the hand. Give the set of reasonable actions strong weight in this exercise. Never award 金豆 for moving a tile. Keep scripted examples and automatic fallback edits out of the learner’s self-play action records.

**Limit trickery.** For ordinary play, restrict edits to the routine choices generated for the seat. Only validated advanced checkpoints may occasionally choose a wider set of placements. Keep this opportunity sparse and optional, with no required bluff count. Use the same policy and visible movement format. Never signal an exception to observers. Train these alternatives in advanced self-play against opponents that can actually observe positions.

**Check behavior before promotion.** On unseen hands, count how often the policy itself makes a useful edit when a retained draw needs insertion. Report automatic fallback separately. Require a clear majority of these opportunities to be handled by the policy itself. Check unnecessary moves on already organized hands, direct 摸切, missed wins and repeated shuffling separately. A policy that always skips or always rearranges fails. Measure bluff effectiveness separately from the frequency of movement.

### Observing arrangements

The bot always knows its own layout. Its ability to arrange and its access to opponent movement are independent.

- Use one flag, `observe_tile_arrangements` (default `false`), for the game setting and evaluation runs. Train the same model with and without these observations.
- This flag controls the evidence supplied to the bot. Players control sorting animations separately. For direct benchmarks, use matched movement histories or static positions with no movement evidence for either subject.
- Select hidden, current layout only, or layout with observed movement. A single photo may show two rows without revealing any moves. With pooled discards, retain visible positions and only independent edits that cannot recover discard ownership or order. Fall back to layout only when necessary. Exclude concealed faces, tracking IDs, private sorting choices and movement metadata from other input channels.
- For imported bots, simulate one-row and two-row sorting independently of their move selection. Vary sorting habits and reserve some for testing.
- Run specialist comparisons with the flag off. Measure the feature separately by toggling it for the same checkpoint on matched deals, opponents and sorting habits. Report simulated results separately from human play.
- Test action selection separately from observation. Force an edit followed by a discard and verify one payment history and one discard decision for grading. With opponent observation disabled, changing only another seat’s layout must leave the actor’s inputs and scores identical. Keep the actor’s own layout fixed in this test.

### Can a model learn to bluff by arranging tiles?

Use [神视角](../product/requirements.md#developer-view-神视角) to inspect a suspected bluff. Switch to the opponent’s seat to see exactly which movements were visible. A useful example comes from a [player’s account of 理牌読ませ](https://note.com/lot_of/n/ne1aa4dca5ad6). At the right edge of the hand, rearranging 8筒 8筒 9筒 into 9筒 8筒 8筒 before calling 碰 on 8筒 makes the remaining 9筒 less conspicuous.

First test whether opponents change their discards when only the visible arrangement changes. Then compare the advanced policy’s occasional alternative placements with routine sorting and random edits on matched deals. Does it induce more favorable discards and earn more points against unfamiliar opponents who read positions? Repeat with position reading disabled. A scripted trick can test the setup, but only a model that chooses its own movements can demonstrate learned behavior.

## Transparent tiles experiment

- Treat transparency as a game rule independent of `observe_tile_arrangements`. Use [MahJax transparent_4p](https://nissymori.github.io/mahjax/transparent_mahjong/) as a reference for public tile counts and copy-specific actions. Its hand observations omit tile positions.
- Give every policy the public tile counts and its own hand. Only add visible positions and movement history when enabled. Never supply opponents’ opaque faces or the simulator’s privileged observations.
- Test the same hand with natural, shuffled and deliberately misleading layouts. With arrangement reading off, changing only the layout must leave action scores unchanged. With it on, measure whether bluffs affect discard choices and deal-in rates.

## First experiments

1. **Validate the Rust trainer.** After replay parity, check a fixed PPO batch against reference losses, gradients and updated weights. Verify that masked inputs have zero probability, a defined procedural violation incurs its penalty exactly once, and resuming a checkpoint preserves the next update within numerical tolerance.
2. **Verify the three stages.** Run one disposable test batch with each opponent lineup. Keep test updates out of the training checkpoints. Check that neither algorithmic bot contributes actions to PPO and stage 1 supplies no risk or opponent targets. Freeze the initial rulesets for all four families and test their distinctive rules. For 四川血战到底, check 定缺, any enabled 换三张, continuation after a win and final settlement. Train a small mixed checkpoint and play it locally across all four families.
3. **Pilot through 筑基.** Train through the first two stages in [game-limited pilots](cloud-infrastructure.md#pilots-and-baseline). Continue the qualifying checkpoint into full neural self-play. Track each ruleset, then decide on further work using the measured results.
4. **Measure strength per ruleset.** Play one candidate against the remaining two or three frozen opponents, then reverse the lineup. Rotate seats on the same deals. Report final standings and 95% confidence intervals for tournament score differences grouped by deal seed. Compare with a specialist and a rule-based bot under matching rules.
5. **Test unseen settings.** Within the baseline, vary red fives and one other supported rule while withholding one combination. Evaluate that combination without updating weights. New mechanics still require engine support and separate validation.
6. **Check local play.** Compare exported decisions against the reference. Measure latency, memory and model size in both the standalone browser and macOS Electron before scaling up training. Repeat on other platforms as each becomes playable.

## Reuse candidates by ruleset

- **日本** — [RiichiEnv](https://github.com/smly/RiichiEnv) has an Apache-2.0 Rust simulator. [Mortal-S42](https://huggingface.co/banxiaweiliang/Mortal-S42) offers an independent opponent with Apache-2.0 weights and an AGPL runtime. Keep its own observation encoder.
- **国标** — [PyMahjongGB](https://github.com/ailab-pku/PyMahjongGB) and [GB-Mahjong](https://github.com/zheng-fan/GB-Mahjong) list MIT licenses. Cross-check scoring before implementing it again. [M5](https://github.com/LegendXct/Chinese-Standard-Mahjong-AI) publishes training code but excludes weights and match data.
- **四川** — [mjai](https://github.com/xubzhlin/mjai) pairs Rust simulation with Python training. [Mojiang](https://github.com/huacnlee/mahjong) separates MIT-licensed rules and bots from UI. Compare [discard-only learning](https://github.com/gufengjin770/sichuan-mahjong-ai) with [learned discards and responses](https://github.com/JiaQing-Joaquin/sichuan-mahjong-ai). Checkpoint reuse terms remain unverified.
- **广东** — The [推倒胡 project](https://github.com/Bertramoon/Guangdong-Mahjong-Training-Assistant/blob/master/LICENSE) uses CC BY-NC 4.0. Keep it as a reference. [Lucky Cat](https://huggingface.co/codenameyau/lucky-cat-mahjong) plays Hong Kong rules.

## Budget and release

- Check code, weights, training data and redistribution rights separately before adopting a dependency. Track required notices under licenses such as [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0.html).
- Set [training limits in games](cloud-infrastructure.md#game-limits-and-cost-tracking) and report the total cost across providers and attempts. Track hosting and [paid coaching](../product/teacher-agent.md) separately.
- Treat 鬼神 as a target. Report performance per ruleset against frozen opponents before claiming expert strength. Validate the playing model’s decision estimates separately before using them for coaching.
