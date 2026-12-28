# Mahjong playing model training

**Requirement** — Train one generalist policy that plays every supported ruleset using the same weights and the active rules as input. Each complete run covers [国标、日本立直、广东 and 四川](../product/rulesets.md). A curriculum may introduce rules in stages within a run. Only checkpoints validated across all supported rulesets qualify for play, including lower difficulty levels.

## Training stack

**Decision.** Build the playing-model pipeline in Rust using [Burn 0.22.1](https://docs.rs/crate/burn/0.22.1) and [CubeCL 0.11.1](https://docs.rs/crate/cubecl/0.11.1). Use proximal policy optimization (PPO) for self-play. These are the selected baseline versions for the first implementation. [Burn CUDA 0.22.1](https://docs.rs/crate/burn-cuda/0.22.1) declares the matching CubeCL dependency. Pin the resolved dependency graph in the workspace lockfile when implementation begins.

| Responsibility | Choice |
| --- | --- |
| Game simulation | One Rust rules engine. Use CubeCL for batched GPU execution on NVIDIA CUDA. |
| Network | A small residual network with a policy head for legal actions and a value head for expected return. Share weights across seats and supply the active rules as input. |
| Learning | Implement the clipped PPO update in Rust with Burn autodiff and [Adam](https://docs.rs/crate/burn-optim/0.22.1). Own the Mahjong-specific rollout and scoring logic. |
| Checkpoints | Use [Burnpack](https://docs.rs/crate/burn-store/0.22.1) for model weights. Save optimizer state, training step, random state and run configuration for recovery. Ship only inference weights and the matching model description. |
| Inference | Reuse the Burn model with Flex on CPU, including browser WebAssembly. Benchmark WGPU for accelerated evaluation on the Mac mini. Check device latency before selecting accelerated client paths. |

Using Burn for both training and inference keeps the model definition in one place and avoids a required ONNX conversion. Keep CUDA, optimizer and training dependencies out of client builds. The [Burn backend matrix](https://docs.rs/crate/burn/0.22.1) describes the available execution targets. Actual speed, numerical agreement and app footprint still need testing.

### Self-play references

| Project | What to use here |
| --- | --- |
| [MahJax](https://huggingface.co/nissymorimori/mahjax-baselines) | The closest match. Its four-player riichi baseline uses one policy for all seats, PPO from random initialization and no search. Use its [JAX example](https://github.com/nissymori/mahjax/tree/main/examples/ppo) as an algorithm reference. Our trainer runs without Python or JAX. |
| [OpenAI Five](https://arxiv.org/pdf/1912.06680) | A second precedent for PPO in multiplayer self-play with hidden information. Its compute scale and reward design are specific to Dota 2. |
| [KataGo](https://github.com/lightvector/KataGo/blob/master/SelfplayTraining.md) | Borrow the practice of testing new checkpoints against accepted ones. Its C++ game loop and Python/PyTorch learner would add a second training language here. |
| [Mortal](https://github.com/Equim-chan/Mortal) | A Rust-based riichi opponent with a [PyTorch training loop](https://github.com/Equim-chan/Mortal/blob/main/mortal/train.py). Use it for matched riichi comparisons. |

The published MahJax specialist has 5.6M parameters. Its authors report about 18 million games in 16 hours on eight A100s. That gives us a workload to compare against. Our generalist’s size and cost remain unknown. The Rust framework selection reflects our deployment requirements. The reference projects establish precedents for the training methods.

[Kuaishou](https://developer.cloud.tencent.com.cn/news/758453) reused one Mahjong framework but trained separate weights per variant. [KataGo](https://github.com/lightvector/KataGo/blob/master/cpp/configs/training/selfplay1.cfg) varies rules during Go self-play. Whether one Mahjong model can play all four families well remains an open question.

### Shared rules on the GPU

CubeCL compiles specially marked kernel functions. The playable engine will also handle inputs, replay files and other work that stays on the host. Keep the rule transitions independent of those services. Aim to share the transition logic and rule tables directly between the playable engine and GPU batches. Avoid a separately maintained GPU ruleset.

After the game passes its tests, validate one end-to-end batch with competing calls, scoring and continued play after a 四川 win. Compare each step with the CPU replay, then repeat for all training presets. Benchmark the same deals with CPU simulation and batched GPU inference as a control. If a transition cannot yet run from the shared source on GPU, retain the verified Rust path for that transition and report its cost. Full GPU simulation remains a performance goal to verify.

## Training coverage

Follow the [game-first testing sequence](../engineering/methodology.md#play-and-test-the-game-before-training). Run batched self-play on the GPU using the [same Rust engine](../engineering/architecture.md#shared-rust-engine) as the clients. Before the first model update, verify each training preset against the game's reference hands both alone and in mixed batches. Changing a game's position in a batch must preserve its results for the same wall and actions.

Pilot all four families. Verify that every complete run includes all four and log the actual mix at each phase.

- At the start of each self-play game, sample a main ruleset from the run configuration, then a supported sub-rule preset for that ruleset. Keep the resulting rules fixed throughout the game. Use the same conditional mix of sub-rules across runs that compare main ruleset distributions.
- Save a [full 牌谱](../engineering/game-history.md) for every self-play and evaluation game, including ordinary hands and losses. Keep the replay archive independent of which decisions are sampled for learning. Link training examples to the game, hand and decision that produced them.
- Learn from the trainer's working batches and resume from checkpoints. Write completed games to the [cloud archive](cloud-infrastructure.md#cloud-game-archive) in parallel. Neither learning nor recovery depends on reading archived games. After each run, keep a [verified local copy](../engineering/game-history.md#keeping-a-run-after-training) for offline replay and [readable extracts for an LLM](../engineering/game-history.md#reading-a-hand-with-an-llm).
- Record requested weights and actual games, decisions and training examples by preset for each checkpoint. Differing game lengths and replay sampling can change the mix that reaches the optimizer. Report both distributions.
- Define training, validation and held-out presets explicitly. Report strength separately for every supported preset, including the family’s 四川 configuration. Hold out combinations of sub-rules to test generalization. Verify each supported configuration before claiming the model can play it.

## Fair play in self-play

**The model has to earn its reads.** Apply the [same information rules](../product/requirements.md#fair-play-and-the-牌山) from the first training decision through the final 鬼神 checkpoint. The simulator needs the full deal to run a hand. Both the policy that chooses a move and the value head that estimates its return receive only what that seat could know at that moment.

- **Seat inputs.** Use the seat’s own tiles and observations so far, public scores, rules, discards, calls, revealed indicators and the publicly knowable wall count. Respect the preset for transparent tiles and the setting for visible movements. Derive the available actions, their order and masks from that same evidence. Resolve competing calls privately in the engine.
- **No hidden inputs.** Exclude the real wall order and unseen contents, deal seed, concealed opponent tiles, private responses, future events and replay identifiers. Share weights across players while keeping each seat’s memory separate. Prevent other seats in a GPU batch from influencing a decision through shared activations or batch statistics. Restore only the selected branch’s history on rewind.
- **Learning signal.** Use actual outcomes to compute rewards and returns after play. Keep full 牌谱 and 神视角 data outside the learning batch. No full-state critic, hidden-tile targets or demonstrations chosen with knowledge of the deal. Search bots may simulate plausible hands and walls sampled independently from the seat’s evidence.

### Test for hidden information leaks

Before training and when validating a checkpoint, run these checks on CPU and batched GPU paths. A failure blocks use of that training path or checkpoint until the cause is resolved.

1. Construct two valid deals with identical evidence for the acting seat through a particular discard decision. Change only unseen tiles so that 三万 would deal into 对家’s win in one deal and be safe in the other. Separately swap two unrevealed future draws.
2. With the same weights and decision randomness, require identical encoded observations, candidate order and masks, matching action scores and value estimates within numerical tolerance, and the same chosen action. Repeat with different batch neighbours, after a saved-position restore and with 神视角 toggled.
3. Force the 三万 discard in both test hands. Verify that the engine resolves the two outcomes correctly. The bot may react once the difference becomes observable. On fresh held-out deals, measure playing strength by [tournament results](#tournament-scoring).

## Proposed shared model

- **Rules engine** — Each versioned preset defines tiles, setup, legal actions, scoring and when play ends. Produce an observation for the acting seat containing only its hand and public information.
- **Model input** — Encode the rule settings alongside the observation. Include the win threshold, payment rules, available calls and whether winners keep playing. The same discard can deal into a win in 鸡平胡 and be safe from an immediate win in 推倒胡.
- **Decision** — One network scores the legal candidates and estimates the seat’s expected return. A candidate specifies the move and tiles involved, including choices for 吃, 换三张, 定缺 and 立直. Keep the legal list private to the bot.
- **Training** — Collect fresh decisions with a frozen copy of the current policy. Mask illegal choices and record each seat's chosen action, log probability, value and rewards. Compute returns per seat, including settlement payments owed after a seat stops acting. Use the batch for a bounded number of PPO updates, then collect fresh play. Keep the rollout sampling policy fixed across comparisons. Normalize learning targets per preset so large score units cannot dominate training. Evaluate in original units. See [multi-task reward scaling](https://arxiv.org/abs/1809.04474).
- **Reuse specialists** — Use existing specialist models as external benchmarks on seat-only inputs. For a separate [policy distillation](https://arxiv.org/abs/1511.06295) experiment, use demonstrations only if permissions and rules match and the specialist’s training and decisions meet the same information restrictions.

## Tournament scoring

**Rank models by their final standings after a fixed number of rounds.** Use the standard tournament format for the selected [ruleset and preset](../product/rulesets.md#ruleset-selection) where available. Record the format, round count, scoring and tiebreakers before play.

For a table that settles directly in points or chips, add each seat’s net gains and losses across all rounds. The highest total wins. If the tournament awards points by placement, use those points for the standings and keep the underlying scores for analysis. Report standings separately for each preset.

For example, in 四川血战到底 a model can 胡 more often yet finish behind an opponent that earns more on its wins and loses less on its discards. Count every payment through final settlement. Use win rate and [decision tests](#decision-tests-during-training) to explain the result.

**The standings are final.** Skill scores, luck estimates and teacher judgments carry no weight in the result. If a model consistently wins with moves the evaluator marks as mistakes, use those hands to test the evaluator. They may reveal a strategy worth teaching.

## Difficulty from self-play checkpoints

Use **初学者 (Monkey)** as the tree-search baseline. Keep its search settings and version fixed within a tournament. Compare 筑根 against 初学者 (Monkey) on every preset, then compare adjacent trained levels.

- **Collect candidates.** Save a snapshot after a configurable number of completed self-play games. For the pilot, try 1,000, 2,000, 4,000, 8,000 and so on, plus the final checkpoint. Record the training run, update step, games per preset and rules version.
- **Rank by play.** Compare [tournament scores](#tournament-scoring) against the same frozen opponents on each preset. Separately check that opponents are suitable for practice. Reject snapshots that routinely miss obvious wins or repeat nonsensical moves. Watch weaker bots play to see whether they make plausible beginner mistakes.
- **Verify the gaps.** Pick a provisional ladder, then test adjacent levels on fresh deals with seats rotated and lineups reversed. Require a meaningful score advantage with a 95% confidence interval above zero for each preset. If levels overlap or reverse, try another snapshot before assigning labels.
- **Export only selected weights.** Use one shared checkpoint per trained level (筑根, 心转手, 上层 and 鬼神) across all supported rulesets. Switching rulesets leaves the checkpoint unchanged. Keep optimizer state and unused snapshots out of the game. Measure total download size and peak memory with coaching enabled.

## Mac mini benchmarks

Use the Mac mini by default for checkpoint tournaments, decision tests and repeatable regression checks. Run the shared Rust engine without the UI, timers, teacher or LLM. Load exported weights and disable learning. Queue each checkpoint as it arrives so cloud training can continue or shut down independently.

- **Check the simulator.** Four copies of one checkpoint can reveal crashes, illegal actions, reward timing and game length. Identical opponents alone cannot measure improvement.
- **Measure strength.** Play candidates against the same frozen reference pool, including previous checkpoints. Within each preset reuse deal seeds, rotate seats and reverse lineups. Group uncertainty estimates by deal seed. Keep final tests separate from validation.
- **Size the workload.** Measure sustained games per second per preset, memory use and coaching latency with a short local run. Forecast completion time from the total games including rotations. Pause or throttle evaluation if it interferes with the teacher. Benchmark mobile latency separately on actual devices.

## Decision tests during training

- Run each candidate through the [same decision scoring](../product/teacher-agent.md#shared-decision-scoring) used for human assessments. Give each checkpoint the same synthetic positions, seat observations and action budget for its preset. Record its first choice under the deployed action selection policy. Never let the candidate grade itself.
- Track costly mistakes per 100 scored decisions, raw counts and scoring coverage by skill alongside full-game results. If a winning checkpoint passes on calls the evaluator favors, replay those positions to see what the model gains by keeping the hand closed.
- Calibrate the [player tiers](../product/teacher-agent.md#rating-through-ordinary-play) by running validated checkpoints through the same sampling and grading process used in ordinary play. Vary opposition and test the stability of the proposed calibration window across fresh games. If adjacent reference levels overlap, report scores and defer that boundary.
- Use a fixed validation set to diagnose regressions during training. Keep a separate, unseen test set for final comparisons. Exclude both sets and their answers from imitation examples, gradient updates and reward calculations. Generate fresh practice examples for weak skills.
- For a direct comparison with Dylan, run the checkpoint locally on the exact assessment set he completed. Keep human answers on the device. Compare only when the same information was available to both, including any visible tile movements.
- Keep the [full-game strength tests](#difficulty-from-self-play-checkpoints) for ranking opponents. A new model may discover a better strategy than the frozen evaluator recognizes. Investigate disagreements on fresh deals before revising the scoring table.

## Training run comparison

**Limit training to five runs in total.** The goal is four generalist playing models, one each for 筑根, 心转手, 上层 and 鬼神. Select them from validated checkpoints across runs. A single run can supply several levels. 初学者 (Monkey) uses tree search and needs no training.

Playing style is an open experiment within those limits. For example, compare how often the same four models favor a fast win, a bigger hand or defensive play. Keep scripted personality independent of these decisions. No separate model per style or ruleset.

**Hypothesis** — 四川血战到底 may be easier to learn and faster to simulate. A hand can produce three distinct winners before the wall runs out, which may give more seats experience completing a hand. Does increasing its share of self-play help the generalist learn faster across all four families?

Two experiments address different questions. Choose one for the [initial training budget](cloud-infrastructure.md#three-or-four-runs). Keep the sub-rule mix within each family, architecture, optimizer, batch size, rewards and evaluation protocol fixed.

### Experiment 1 — Does the order matter?

Compare three generalist runs starting from the same initialization. The proposed orders are hypotheses about transfer. Difficulty depends on what the agent actually learns.

| Run | Order of introduction |
| --- | --- |
| Mixed baseline | All four from the start, equally represented |
| 四川 first | 四川血战到底 → 广东 → 国标 → 日本立直 |
| Reverse | 日本立直 → 国标 → 广东 → 四川血战到底 |

Keep previously introduced rules in rotation. Use one network and optimizer throughout. Match total training examples per family so the earlier rules do not automatically receive more training. Finish every run with the same balanced mix. The following example allocates 100 equal units of decision samples across the whole run. Columns follow the order of introduction in either staged run.

| Phase | First | Second | Third | Fourth | Total |
| --- | ---: | ---: | ---: | ---: | ---: |
| Introduce first | 8 | 0 | 0 | 0 | 8 |
| Add second | 4 | 12 | 0 | 0 | 16 |
| Add third | 4 | 4 | 16 | 0 | 24 |
| Add fourth | 4 | 4 | 4 | 20 | 32 |
| Balanced finish | 5 | 5 | 5 | 5 | 20 |
| Total | 25 | 25 | 25 | 25 | 100 |

Evaluate all four at every boundary, including immediately before introducing a new ruleset. Compare how quickly it learns after introduction, how much earlier skills decline, and whether differences persist after the balanced finish. Compare each family at matched exposure as well as matched total compute. This tests whole schedules. A fourth run can check sensitivity to a new seed, but a single repeat cannot establish a winner.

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

Hold target update count and compute cap fixed. Examples per preset are expected to change. With three runs, treat B1 as exploratory. Even two paired seeds give only preliminary evidence.

### What to measure

For either experiment, compare checkpoints at matched updates and at matched spend. Use the same unseen deals, opponents and seat rotations within each preset.

- **Pace** — Record decisions per hand, time to first 和牌, time to final settlement, hands per second and decisions per second. Play continues after a win in 血战到底. An early first win can coexist with a long hand.
- **Winning opportunities** — Count hands with zero, one, two or three distinct winners. Measure the share reaching three winners and winning seats per 1,000 decisions at early and late checkpoints. Track the first and subsequent winners separately because fewer opponents remain.
- **Learning signal** — Measure when each seat receives a nonzero reward under the actual reward schedule, including losses, and how many decisions precede it. If training uses only final scores, three winners need not produce earlier feedback. Keep the scoring objective fixed while testing the mix.
- **Generalist strength** — Compare time and cost to reach preset-specific benchmarks. Report each family, the weakest family and an equally weighted average of normalized results. Keep evaluation weights fixed across runs. Check whether the model learns other rules faster, holds steady or loses ground as 四川 exposure rises.

For each checkpoint, save first choices on the same validation positions. Score them once with a frozen independent evaluator on the Mac mini, then compare [candidate skill metrics](../product/teacher-agent.md#skill-metrics) on those records. Reuse simulation results when the required inputs match. Compare each metric with results on fresh matched deals and check whether it catches regressions within a skill. Keep final test deals untouched until the comparison plan is fixed.

## Starting from saved positions

**Experiment.** Can the model practice more decisions around 听牌 per GPU-hour by starting some games partway through a hand? Measure how many turns it takes to reach 听牌 under each preset, including those with 东南西北中发白. Include hands that end before the seat reaches 听牌.

Before a later run, [extract positions from earlier self-play](../engineering/game-history.md#positions-for-future-training). For example, start just before a discard at 一向听 so the current model can choose which waits to pursue. Also try positions where a player is already 听牌 and must decide whether to push or defend. Select positions using the state at that moment, regardless of who eventually won.

Restore the whole table. Let the current policies play all active seats from that point with their usual limited information. Use the earlier moves as context and learn from the new decisions and their consequences. Keep fresh deals in the mix so the model practices reaching these positions on its own.

Within the existing run and cost limits, compare fresh deals alone with a mix of fresh and resumed games. Count decisions around 听牌 per GPU-hour and include preparation and loading costs. The test is whether the model reaches the same tournament strength sooner on unseen games played from the deal. Check opening play separately.

## Optional tile arrangement input

- Use one flag, `observe_tile_arrangements` (default `false`), for the game setting and evaluation runs. Train the same model with and without these observations.
- This flag controls the evidence supplied to the bot. Players control sorting animations separately. For direct benchmarks, use matched movement histories or static positions with no movement evidence for either subject.
- Always include public discard and call history. When enabled, also include visible row and position changes in order, linking a discarded tile to its visible source position. Never expose concealed faces, internal tile IDs or the bot’s sorting strategy.
- For imported bots, simulate one-row and two-row sorting independently of their move selection. Vary sorting habits and reserve some for testing.
- Run specialist comparisons with the flag off. Measure the feature separately by toggling it for the same checkpoint on matched deals, opponents and sorting habits. Report simulated results separately from human play.

### Can a model learn to bluff by arranging tiles?

Use [神视角](../product/requirements.md#developer-view-神视角) to inspect a suspected bluff. Switch to the opponent’s seat to see exactly which movements were visible. A useful example comes from a [player’s account of 理牌読ませ](https://note.com/lot_of/n/ne1aa4dca5ad6). At the right edge of the hand, rearranging 8筒 8筒 9筒 into 9筒 8筒 8筒 before calling 碰 on 8筒 makes the remaining 9筒 less conspicuous.

First test whether opponents change their discards when only the visible arrangement changes. Then let the model choose how to arrange its hand during self-play. Compare its results against normal sorting and random rearrangement on matched deals. Does it induce more favorable discards and earn more points against unfamiliar opponents who read positions? Repeat with position reading disabled. A scripted trick can test the setup, but only a model that chooses its own movements can demonstrate learned behavior.

## Transparent tiles experiment

- Treat transparency as a game rule independent of `observe_tile_arrangements`. Use [MahJax transparent_4p](https://nissymori.github.io/mahjax/transparent_mahjong/) as a reference for public tile counts and copy-specific actions. Its hand observations omit tile positions.
- Give every policy the public tile counts and its own hand. Only add visible positions and movement history when enabled. Never supply opponents’ opaque faces or the simulator’s privileged observations.
- Test the same hand with natural, shuffled and deliberately misleading layouts. With arrangement reading off, changing only the layout must leave action scores unchanged. With it on, measure whether bluffs affect discard choices and deal-in rates.

## First experiments

1. **Validate the Rust trainer.** After replay parity, check a fixed PPO batch against reference losses, gradients and updated weights. Verify that illegal moves have zero probability and that resuming a checkpoint preserves the next update within numerical tolerance.
2. **Verify mixed self-play.** Freeze the initial presets for all four families and test their distinctive rules. For 四川血战到底, check 定缺, any enabled 换三张, continuation after a win and final settlement. Train a small mixed checkpoint and play it locally across all four families.
3. **Test one variable.** Choose training order or overall mix. Track each preset as the shared model develops.
4. **Measure strength per preset.** Play one candidate against three frozen opponents, then reverse the lineup. Rotate seats on the same deals. Report final standings and 95% confidence intervals for tournament score differences grouped by deal seed. Compare with a specialist and a rule-based bot under matching rules.
5. **Test unseen settings.** Train with and without red fives and with two placement schedules, withholding one of the four combinations. Evaluate that combination without updating weights. New mechanics still require engine support and separate validation.
6. **Check local play.** Compare exported decisions against the reference. Measure latency, memory and model size in both the standalone browser and macOS Electron before scaling up training. Repeat on other platforms as each becomes playable.

## Reuse candidates by ruleset

- **日本** — [RiichiEnv](https://github.com/smly/RiichiEnv) has an Apache-2.0 Rust simulator. [Mortal-S42](https://huggingface.co/banxiaweiliang/Mortal-S42) offers an independent opponent with Apache-2.0 weights and an AGPL runtime. Keep its own observation encoder.
- **国标** — [PyMahjongGB](https://github.com/ailab-pku/PyMahjongGB) and [GB-Mahjong](https://github.com/zheng-fan/GB-Mahjong) list MIT licenses. Cross-check scoring before implementing it again. [M5](https://github.com/LegendXct/Chinese-Standard-Mahjong-AI) publishes training code but excludes weights and match data.
- **四川** — [mjai](https://github.com/xubzhlin/mjai) pairs Rust simulation with Python training. [Mojiang](https://github.com/huacnlee/mahjong) separates MIT-licensed rules and bots from UI. Compare [discard-only learning](https://github.com/gufengjin770/sichuan-mahjong-ai) with [learned discards and responses](https://github.com/JiaQing-Joaquin/sichuan-mahjong-ai). Checkpoint reuse terms remain unverified.
- **广东** — The [推倒胡 project](https://github.com/Bertramoon/Guangdong-Mahjong-Training-Assistant/blob/master/LICENSE) uses CC BY-NC 4.0. Keep it as a reference. [Lucky Cat](https://huggingface.co/codenameyau/lucky-cat-mahjong) plays Hong Kong rules.

## Budget and release

- Check code, weights, training data and redistribution rights separately before adopting a dependency. Track required notices under licenses such as [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0.html).
- Cap total [cloud training and evaluation](cloud-infrastructure.md) at ¥10,000 across providers and attempts. Track hosting and [paid coaching](../product/teacher-agent.md) separately.
- Treat 鬼神 as a target. Report performance per ruleset against frozen opponents before claiming expert strength. Validate the playing model’s decision estimates separately before using them for coaching.
