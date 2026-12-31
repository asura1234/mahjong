# Teacher agent

**Goal** — Help players make better decisions on fresh hands without help. [Measure that improvement inside the app](../goals.md#what-counts-as-success), starting with Dylan playing 四川麻将. 上层 is the long-term goal for Dylan and 鬼神 is the playing model’s target. Helping ordinary players make sense of 神之一手 is a core teaching goal.

## Who does what

- **Opponents** play at the difficulty chosen for each seat. Use the strongest validated checkpoint for practice hints. Keep assessment scoring fixed across sessions.
- **The teacher’s analysis tools and the player evaluator** compare moves and estimate how much each difference matters. The [engine scores individual winning hands](../engineering/architecture.md#scoring-and-hand-analysis). A short list of legal moves makes comparison manageable. Hidden tiles still limit what we can conclude.
- **Jev** is the second choice for structured decisions in online coaching when local analysis leaves a useful question open. It can select from predefined options, such as which of several verified comparisons would help the player.
- **The LLM** is a commentator the player can interrupt. It can speculate about the strategy behind a surprising move, explain the clues and reconsider its interpretation when challenged. Label that interpretation 推测. The teacher never needs to prove what went on inside the network.

The teacher needs the selected position, relevant game history and current conversation to answer follow-ups. Long-term memory across sessions is an optional addition. Players can save and reopen their own history without enabling personalized coaching across games.

### Making sense of 神之一手

When asked about a puzzling move, offer the best plausible explanation even if there is no general lesson yet. Use the [playing model’s decision data](../engineering/architecture.md#teacher-access-to-playing-model-decisions) alongside the table history. Say what would make the alternative attractive. Leave room for a mistake, a close call or a lucky outcome. A speculative explanation alone cannot trigger a grade.

> **Dylan** — 团子明知道三万危险，为什么还打？
>
> **老师** — 我猜她在保听。你看，牌山快摸完了，打那张比较安全的八筒就拆听了。要是流局，她可能得赔两家。她可能觉得冒一次点炮的险更划算。
>
> **Dylan** — 那如果这桌不查叫呢？
>
> **老师** — 那我刚才说的理由就不成立了。我们把查叫关掉，看看这两张牌各打出去会怎样。

This review assumes the hand has settled and the teacher can inspect 团子’s hand. During live play, keep her concealed tiles and private evaluations out of the conversation. A player can still ask what might make a discard like hers worthwhile.

### When a win looks like cheating

Start with the player’s suspicion. “她怎么知道我听三万？” is a different question from “打哪张最好？”

1. **Replay from 团子’s seat.** After settlement, pause just before the move. Hide Dylan’s tiles and later events. Let Dylan try the decision with only the information 团子 had.
2. **Find a plausible reason.** Compare the move with Dylan’s alternative. Suppose only two seats remain, Dylan’s 定缺 is public and either discard keeps 团子 ready. “她未必猜到你听三万。你定缺了筒子，八筒打给你，你就一定胡不了。她打八筒还能保听，何必冒险打三万呢？”
3. **Let Dylan challenge the read.** If he asks “换个手牌她也会这么打吗？”, offer a [controlled replay](../engineering/architecture.md#teacher-access-to-playing-model-decisions) with a different hidden wait. Explain what was held fixed and what changed. Reveal the actual hand and outcome separately.

If the move still makes no strategic sense, say so. Show whether the bot barely preferred it, sampled a less favored move or got lucky, where the record supports that conclusion. Keep unresolved cases for review. Never invent a clue or report a fairness check that did not run.

### Choosing how to answer

**The teacher requires a connection.** Use the least expensive method that can answer each part of a request reliably. The [shared evaluator](../training/playing-model.md#shared-evaluator) also serves the offline game. Reuse its work in coaching.

| Order | Use | Example |
| --- | --- | --- |
| 1 · Local Rust and playing model | Calculate exact facts, estimate outcomes and compare moves. Reuse results for the same permitted view, decision and evaluator version. No per-call API fee. | Enumerate the waits lost by discarding 三万 and estimate the change in 放铳 risk. |
| 2 · Jev | Ask a bounded question only when the local evidence leaves a choice worth resolving. Accept only a supplied option or an explicit abstention. | Choose whether to focus on 进张 or defense when both lessons are supported and the player asks what to practice. |
| 3 · LLM | Explain the evidence in the player’s language, handle follow-ups and summarize a review. | Explain why fewer waits might be an acceptable trade for a safer discard. |

Skip unnecessary calls. If the player asks “为什么少听一张？”, the teacher’s local analysis can supply the exact waits directly to the LLM. If Jev times out, use the locally supported comparison or leave the choice open. Neither provider can change a move, supply missing evidence or alter a grade.

## What the player experiences

- The player acts first. The local model evaluates the same position in the background. A hint can reinforce a good choice or explain a costly mistake.
- **Silence is normal.** With 老师提示 enabled, show a small topic notification only after the response window closes and the teacher has [a specific point worth making](#live-tip-thresholds). Never pop open chat, announce a live opportunity or interrupt play. An ignored notification costs no model call to the coaching service. A player may still ask a question at any time.
- Tapping the tip pauses play and opens a chat popover with the teacher’s explanation. On close, keep the table paused and offer 继续游戏 or 悔棋 for the reviewed move. This choice works even if the teacher timed out. Puzzle and 复盘 chats return directly to their own screens.
- Use plain language and one idea per message. A correct choice remains correct even if the next draw was unlucky.
- **Example after a good discard** — “这次打六万，留下三万、四万，二万和五万都能接上。打三万留下四万、六万，就只能等五万。下次拆搭子，先数数哪边能接的牌更多。”
- Use that example only when the group is isolated, the relevant tiles remain possible and the comparison supports the lesson.

| Level | What to practice |
| --- | --- |
| 初学者 | Recognize the tiles, basic groups and legal calls. |
| 筑基 | Identify waits, legal wins and draws that improve a hand. |
| 心转手 | Compare 进张, visible tile counts and the cost of opening the hand. |
| 上层 | Weigh speed, value, 放铳 risk and placement under the selected rules. |
| 鬼神 | Target for the opponent model. Human coaching stops at transferable 上层 skills. |

## Conversations with the teacher

Keep the original hand visible with the chat. Enter through a tip during play, 问老师 in [牌型练习](requirements.md#牌型练习), or 复盘 after play. Save messages and the visible position locally. Use the app language for new replies. Changing the active game must never change an older thread’s evidence.

- **For [自摆牌型](requirements.md#自摆牌型)**, answer directly. With just 23456万, show how 一、四、七万 each complete two sequences. To answer whether the whole hand can 胡, ask for the other tiles and relevant rules. With a full hand but no discards, compare hand efficiency and explain which table information could change the recommendation.
- **Before a puzzle answer**, offer a small clue when requested. Let the player ask for the solution explicitly. Count either kind of help as assisted. During a live game, keep the existing restrictions on revealing calls or advising before commitment.
- **After submission**, answer the question the player actually asked. Use the teacher’s tools to enumerate groupings and waits and count visible copies. Ask the engine to validate and score each proposed winning hand. For a strategic comparison, request a fresh evaluation if needed. Say when the available evidence cannot settle it.
- **For a follow-up**, resolve “这张” from the selected tile or ask which tile the player means. For “what if” questions, modify a copy of the position and label it 假设. Never overwrite the original answer, progress or game state. If the player challenges a claim, recheck it and correct any mistake.

**Example draw substitution.** For “如果那巡摸的是五万而不是三万，我该怎么打？”, return to the moment before that draw. On a copy, draw 五万, check legal choices and compare discards, waits and risk with the original situation. Use only the seat’s evidence to check whether the substitution is possible. If all four copies were visible, explain why the draw is impossible. Never look up the real location of 五万. Keep “那我打八筒呢？” attached to the hypothetical until the player returns to the original line.

### Conversation limits

Start with two configurable allowances per game for testing. Count one player question and its completed teacher reply as one round.

| Phase | Initial limit | Scope |
| --- | ---: | --- |
| Live play | 50 | All hands, tips and follow-up threads in the game |
| Post-game 复盘 | 100 | All review threads, seats and hypothetical branches for that game |

Opening summaries and tips, tool calls, internal seat analyses and rereading messages do not count as player questions. A failed request uses no round. A successful retry counts once. Reopening chat, restarting the app or using 悔棋 preserves both counts. At the limit, explain which allowance is exhausted before sending another request. Keep saved answers, replay and play available. A new game has fresh allowances.

### Structured analysis and open conversation

**Live tips and 复盘 start with structured analysis.** The player can question any part in their own words, challenge a read and try alternatives within the conversation limits. They can leave immediately and return to the saved conversation.

Proposed structure for the agent’s output. The app shows the short answer first and uses the other fields to highlight evidence, compare choices and navigate the replay.

| Part | Live tip | Post-game review |
| --- | --- | --- |
| Focus | One committed decision | The game, a hand or a selected decision |
| Short answer | One observation in plain language | A summary with findings linked to specific turns |
| Evidence | Visible tiles, calls or discards that support the observation | The same evidence for each finding, frozen at its turn |
| Comparison | The chosen move and a relevant alternative, when available | The trade-off at each selected decision, with the actual outcome shown separately |
| Uncertainty | Estimated likelihood, confidence and the visible clues behind the read | Compare the original estimate with verified facts at the same turn and identify what remains uncertain |
| Takeaway | One cue to recognize next time | A recurring pattern to practice, if supported |

Keep follow-up replies focused on the question. If a player says “还是没懂”, try another way to explain it, such as highlighting the relevant tiles or changing one tile in a practice copy. Preserve the original explanation and show corrections in the thread. A player can understand a trade-off and still disagree with the teacher.

### Example conversation

The puzzle shows 23456万 and 12355789筒. The player picked 一万 and 七万.

> **Dylan** — 四万也能胡？我手上已经有一张了。
>
> **老师** — 能。再来一张四万，就能把万子拆成 234 和 456。两个顺子各用一张四万。筒子还是 123、789 和一对五筒。
>
> **Dylan** — 那一万和七万呢？
>
> **老师** — 来一万就拆成 123 和 456，来七万就拆成 234 和 567。你可以点这三张牌，看看原来那张四万分别跟谁凑成一组。

## 复盘

- 老师提示 and 复盘分析 are independent. When 复盘分析 is off, keep the timeline, existing messages and local ratings available. Skip new post-game teacher analysis and chat until re-enabled.
- With 复盘分析 on, open a game-level conversation from results or history. Build an overview from saved decision reviews, including good choices, recurring mistakes and unanswered questions. Identify gaps in coverage. A game with no live tips can still be reviewed. Answer direct questions about close calls by explaining uncertainty.
- For game-wide questions, give the LLM a compact summary and references to specific decisions. Let the player tap a reference to inspect the hand and ask a follow-up. Label which hand and turn each answer discusses.
- For a move comparison, evaluate the saved view from before that decision. Keep later draws and settlement out of the comparison, even when discussing the outcome elsewhere in chat. Treat alternatives as hypothetical. Reopening an earlier tip must never alter a completed game.

### 四家复盘

Offer this only when four seats started the game. Retired winners retain their place in the replay. For three-seat games inspect the three real seats individually.

When a move is hard to explain, the player or teacher can request a deeper review of that turn. Run it only with 复盘分析 enabled and a complete 牌谱 after final settlement. In 四川血战到底, the first 胡 can leave three seats playing. Ordinary tips and routine review do not need five agents.

All five teachers use the same [turn lookup](../engineering/game-history.md#teacher-replay-tool). Ask for the discards in table order or by player, the hands at that moment or the remaining 牌山. The [permissions assigned by the app](../engineering/architecture.md#teacher-replay-permissions) determine what each teacher can see.

| Role | Evidence | Question to answer |
| --- | --- | --- |
| Four independent seat teachers (东、南、西、北) | Each gets its own hand and the history visible to that seat at the selected instant. Each can simulate plausible continuations from that view. | What could I infer, what clues support that read and what would change my response? |
| Lead teacher (神视角) | All four reports, every concealed hand, the exact remaining 牌山 and the recorded continuation through [read-only replay tools](../engineering/architecture.md#four-seat-review) | Which reads were justified at the time, what actually happened and what lesson survives a different deal? |

1. **Pause at the decision.** Ask the four teachers independently for their reads, uncertainty and plausible responses. To study the effect of a discard, compare each seat’s view immediately before and after it becomes public. Keep later events, the lead’s findings and other reports out of each seat’s analysis, including follow-ups.
2. **Test competing explanations.** The lead compares the four reports with the replay and asks the engine to play out relevant legal alternatives. Limit search depth and simulation count. Preserve disagreements when the evidence is inconclusive. A reconstructed read cannot prove what a player believed or intended.
3. **Teach one useful cue.** Give one short answer linked to the turn. Separate what each player could infer, what the replay confirms and what simulations suggest. Let the player inspect a particular seat, challenge the explanation or try another branch in chat.

**Two different questions for simulations**

| Player question | How to investigate |
| --- | --- |
| “按这副牌，如果我没碰，下一张谁摸？” | The lead replays a copy with the original hands and fixed wall. Resolve competing calls and draw order under the ruleset. Label the changed line 假设 and state any assumptions about later choices. |
| “当时不碰是不是更好？” | Use the [paired comparison](#proposed-decision-review) over plausible hidden hands and walls sampled from the acting seat’s evidence. Keep the real wall and the lead’s hindsight out of the estimate and grade. |

**Example** — “东家打七万是在骗南家吗？” Compare how South might read East’s hand before and after 七万, then test whether another discard changes South’s likely response. The lead can verify what East held. Even if the discard made South more likely to take a risk in simulation, deliberate deception remains a hypothesis.

### Live estimates and post-game facts

**当时视角.** Estimate only from the acting seat’s information before the decision. Present the read after the player commits and the response window closes. Name the opponent, event and evidence. Distinguish how likely an event is from how reliable the estimate is. The evaluator supplies probabilities and confidence backed by calibration on comparable held-out games. The LLM explains the clues. Use “证据不足” when support is inadequate.

**神视角.** After the whole game settles, reveal each starting seat’s hand at the selected turn. Use the Rust engine to check each prediction against the actual tiles and rules at that instant. In 血战到底 the first 胡 can leave others playing, so wait for final settlement. Keep the original estimate unchanged. If no live estimate exists, label a later seat-only reconstruction “复盘估算”.

Illustrative comparison just before a discard:

| Question | 当时视角 · estimated during play | 神视角 · verified after play |
| --- | --- | --- |
| Was 对家 ready? | 70% chance of 听牌, moderate confidence | Yes, 对家 was 听牌 |
| Which tiles could 对家 win on? | 六筒 looked dangerous. 三筒 was uncertain. | Two legal discard wins, 三筒 and 六筒 |
| What happened when I discarded 六筒? | Risk estimated from the visible hand and public history | 对家 declared 胡. Show the exact payment from the ledger. |

The reveal can establish whether a particular discard could legally be claimed. It cannot establish whether an opponent would have claimed a different discard, the exact chance of winning an unplayed continuation or the opponent's intent. Keep those conclusions labeled as estimates. Never regrade a decision using revealed hands.

### Explaining a read in 复盘 (proposal)

When the player asks “他怎么知道的？”, pause before the discard. Show what was visible, explain one plausible read and give a competing interpretation. Ask which risk the player would rather take given the score. Only then discuss what happened.

For example, a leader in the final hand might be willing to deal into a small win to end the game in first place. Check whether that win would actually end play, how much the leader could afford to pay and who else might win on the same tile. If the recommendation depends on an uncertain read, explain when it would change and leave the move ungraded.

### Luck versus skill

Give the teacher three separate pieces of evidence. Use the same rules, scoring objective and frozen reference policies throughout a comparison.

- **起手运气** — Before any player choice, estimate the starting hand’s expected score against reference play. Show its percentile among simulated deals with the same ruleset, seat and starting scores. Grade 换三张 and 定缺 separately as decisions.
- **摸牌运气** — Immediately before a draw, sample possible next tiles conditional on what the seat could see. Estimate the value after each possible draw under the same continuation policy. Compare the actual tile’s value with that distribution. For an immediate win, show the estimated chance of drawing any winning tile when the simulation supports it.
- **决策质量** — Grade the original choice from the pre-action view using [paired comparisons](#proposed-decision-review). Show a supported alternative and its estimated advantage. If no choice has a clear advantage, say so.

Keep the actual settlement alongside these estimates. Opponent choices, later play and model error also affect the outcome. Avoid labelling the entire gap between expected and actual score as luck or adding overlapping turn estimates into a hand total. Report coverage and uncertainty. Skip claims that reverse under plausible opponent models.

**Check** — Replay one decision with two different subsequent draws. Its grade and starting-hand percentile must stay fixed. The draw assessment and settlement may change. On synthetic deals, check that predicted event frequencies agree with observed frequencies before displaying probabilities.

## Live tip thresholds

**Offer a lesson only when the teacher can state a clear view, explain why it matters here and give the player something to try.** Most decisions need no notification. A strong opinion can qualify on its own, even when the two plays have indistinguishable estimated returns. Confidence in a useful lesson and statistical confidence in a score difference answer different questions.

Generate the topic locally from a concrete observation and a teaching point. Suppress generic, repeated or stale advice. Keep the hand running until the player opens the notification. Request the LLM explanation only on open. No Jev or LLM call for an ignored topic.

| Basis | What qualifies | Example |
| --- | --- | --- |
| 确定 · Fact | The local checker verifies a rule, payment or change in waits. | “打三万只能胡五万。打六万能胡二万和五万。” |
| 我的看法 · Coach’s judgment | The teacher has a clear preference grounded in this position, with a reason the player can use. No probability or significance test required. | “这手我会先把缺门放在第二排。下巡摸牌时，一眼就能看到还剩几张要打。” |
| 推测 · Read | A visible clue supports a specific interpretation. Present uncertainty about hidden tiles or intent. | “对家连着摸切，我会开始防他听牌，但还看不出他在等哪张。” |

A preference never changes a grade. A claim of measured superiority needs the [decision review](#proposed-decision-review). Never invent percentages or describe a guess as a revealed hand.

**Illustrative exact threshold.** With three completed sets, a pair and an isolated 三四六万, assume both waits are legal and available under the ruleset. Discarding 三万 leaves 四六万. Discarding 六万 leaves 三四万. A threshold of one fewer winning tile type triggers a factual lesson here. Count distinct waits and unseen copies separately. Visible tiles tell us how many copies are unaccounted for. Some could be in other hands.

An exact reduction in waits can justify a tip by itself. Calling the discard a strategic mistake requires the [decision review](#proposed-decision-review) below, since a narrower wait can be safer or worth more. Offer a tip only after the response window closes. Follow-up questions and player-requested 复盘 remain available even for close decisions.

**Numerical example.** A 24% versus 8% estimated 放铳 risk is a 16 percentage point gap. That can support a discussion of danger. It cannot establish a costly mistake on its own because keeping 听牌 may save more than the extra risk costs.

Set the constants per ruleset and lesson type in code. Test candidate values on recorded games before settling on them. Check how often tips appear, how often players open them and how many tokens they use. Keep tip thresholds independent of rating thresholds so changing tip frequency cannot change a player's grade.

## Proposed decision review

1. **Freeze the evidence.** Save the rules, player’s hand, score, visible events and legal choices immediately before the action. Respect transparent tiles and the arrangement flag. Exclude actual hidden tiles, future draws, later reveals and opponent internals.
2. **Rank distinct options locally.** A standard 14-tile discard presents at most 14 physical choices. Combine copies only when picking either produces the same outcome and visible information. Quickly score all distinct choices. Spend more simulation time on the player’s choice and plausible alternatives. Breaking a pair or sequence may be right for defense, overlapping groups or clearing a missing suit. Never remove a choice solely because it breaks a group.
3. **Estimate the difference.** Sample possible hidden hands and walls consistent with the visible history. For each sample, simulate both moves from the same starting world with matched randomness and the same continuation policies. Each simulated seat gets only its own view. Compare net 金豆 through final settlement for the initial trainer. Reserve placement utility for a separately defined match mode.
4. **Grade only supported differences.** For formal judgments, fix the comparison, minimum useful gain and sample size before a fresh batch. Use paired 95% intervals with adjustments for multiple alternatives. Check calibration on held-out positions. Leave inconclusive grades unresolved. A coach can still confidently recommend a move and explain the trade-off as a personal judgment.
5. **Find a teachable reason.** Explain a concrete trade-off. If reasonable assumptions reverse the result, name the assumption behind the preference. Stay quiet when there is no useful point.
6. **Explain on request.** When the player taps the tip, send the language, level, ruleset, two actions and verified facts to the Mac mini. Distinguish a personal recommendation from a measured verdict. Return one short explanation as the first message in the popover. Reject unsupported numbers, hidden-hand claims and contradictory advice. Save the thread with that decision on the device.

## Private prototype

- Use the [Rust teacher agent and TypeScript chat UI](../engineering/architecture.md#teacher-agent-and-chat-ui). Run the agent inside installed games and on the Mac mini for web. All clients use the existing [teacher service](../engineering/architecture.md#teacher-service) for LLM access. Keep it private to the LAN. No account, checkout or public deployment.
- Design for [several hundred concurrent web teacher users](../engineering/architecture.md#concurrent-teacher-use) from the outset. Each player has an independent conversation and game context.
- Start with known positions and fixed example responses to test the UI before the playing model is ready. Label these as examples. Never show a canned explanation for an arbitrary live hand.
- For teacher replies call [DeepSeek V4.1 Flash](https://api-docs.deepseek.com/zh-cn/quick_start/pricing/) in [non-thinking mode](https://api-docs.deepseek.com/zh-cn/guides/thinking_mode/) from the Mac mini. Keep the key there. Send the question, relevant thread context and verified facts for this position. Keep full replays and hidden tiles on the device.
- On timeout or invalid output, let the player continue or retry. Never block a turn or a call on the trainer. Reopen saved hints offline.
- Track Jev and LLM calls, latency and cost per answered question separately from the playing-model training budget. Compare local-only analysis with Jev-assisted analysis on the same positions before enabling Jev for a specific task.

## Local 悔棋

- Restore any earlier decision locally, including its wall, random state, scores, tile order, bot history and response window. Allow repeated retries after missed calls, illegal actions, penalties and settlement. No server or LLM call is required.
- Restore the state before the choice. A missed 胡 can be tried again and a penalty disappears from the new branch when its triggering action is undone. Keep the original event and its consequences in the original history.
- Mark the replay as assisted because the player may have seen later tiles. Keep original first choices for learning metrics and preserve settled results. A replay never creates extra calibration credit. Formal unassisted assessments remain separate.

## Rating through ordinary play

**Pilot settings** — Calibrate over the first 10 eligible completed games per player and ruleset. Exclude games where the player revealed hidden hands through 神视角 during play. A game ends at the ruleset’s final settlement. Keep that baseline and update the current score using the most recent 20 eligible completed games, or all eligible games if fewer. Tune both windows after measuring how stable the results are.

1. Save the original decision before coaching. Select decisions for review independently of whether the player requested a tip. Include passes as well as declarations. Mark when advice was opened so later decisions can be analyzed separately. Exclude replay branches after 悔棋 and keep the original choice.
2. Apply the [shared decision criteria](#shared-decision-scoring) locally to sampled positions after play. Count unresolved or unevaluated decisions separately. Show pending reviews and update the relevant game when they finish. A coach outage must have no effect on scoring.
3. Compute the score as 100 × acceptable decisions / (acceptable decisions + costly mistakes), pooling counts across the window. Show the denominator and coverage by skill. With zero scored decisions show “等待有效判断”. This score describes the decisions sampled in these games. Changing opponents can change the mix of decisions.
4. Establish tier boundaries per ruleset using [validated checkpoints](../training/playing-model.md#decision-tests-during-training) on comparable decisions. Compare like skills and difficulty levels with fixed weights. Show a provisional score until coverage and confidence support a tier. Keep the existing tier while the evidence overlaps a boundary. Record changes only when the estimate clears it. Validate thresholds and minimum samples in the pilot.
5. Keep rating history by scoring version. If the evaluator changes, rescore the baseline and current window together where possible. Otherwise begin a clearly marked new series. Preserve older results in both the progress view and export.

**Example** — During calibration Dylan makes 9 costly mistakes in 50 scored decisions. His starting score is 82. Later he makes 5 in 50 and scores 90. Show the eight-point gain. A promotion also depends on which decisions he faced and how much evidence supports the change.

## Shared decision scoring

The [player assessment](requirements.md#player-evaluation-and-progress) and [checkpoint tests](../training/playing-model.md#decision-tests-during-training) ask the same question. Given what this seat could see, did the chosen action give up a meaningful advantage?

A live tip may compare two moves using a quick position check. Defer intensive simulations to review. A subjective preference alone never assigns a grade. For ordinary ratings, first check the most promising alternatives and stop if a costly mistake is established under the evidence rule. To mark a choice acceptable, account for all distinct alternatives. If time runs out, defer the remaining comparisons or mark the result unresolved. Precompute all alternatives for fixed assessments. Benchmark latency and coverage on the target phones before setting simulation budgets.

**Proposed implementation** — Prepare a versioned set of synthetic positions in Rust. For each position, store the visible history, ruleset, information settings, skill, difficulty and a private scoring table. Give the player or bot only the seat’s view. Keep the answer key out of model inputs and human controls. The scorer takes a position and an action. It never needs the player’s identity, model weights, final result or an LLM.

Build the scoring table before collecting answers. For every distinct legal choice, estimate the gain from switching to each alternative using the paired simulations and adjusted intervals in [decision review](#proposed-decision-review). Use the same fixed policies after the first move for every subject. Freeze the scoring objective, minimum useful gain δ, evaluator version and simulation settings with the set.

| Result | Evidence | Effect on the rate |
| --- | --- | --- |
| Costly mistake | At least one alternative’s lower bound exceeds δ across plausible opponent assumptions | Count one mistake and one decision |
| Acceptable | Every alternative’s upper bound is at most δ across plausible opponent assumptions | Count one decision |
| Unresolved | Neither condition holds | Exclude and report separately |

Prefer positions where every legal choice can be scored. Skip forced moves and empty response windows. When a call is available, a timeout counts as passing. Track 漏打 and illegal declarations separately as rules errors with their actual 金豆 cost. Retain the first answer only. A verdict can stand even when we have no plain-language lesson for it.

**保听还是防点炮？** Compare expected net 金豆 through settlement using only evidence available before the discard. Include payments the seat could receive as well as those it might owe. A 点炮 or 查叫 payment alone cannot establish a mistake. In the [last-discard example](../training/playing-model.md#the-last-discard), the teacher could say “这张有点炮风险，但打安全牌就拆听了。按当时能看到的牌估算，保听平均能少亏 120 金豆。” If the estimates are too close to call, explain the trade-off and leave the grade unresolved.

Bots receive all legal actions. Humans practice noticing calls unaided by default. Keep a timeout, explicit pass and prompted response distinct in the history, even when their game consequences match. Grade the choice from the same visible evidence. Never infer from a pass alone that the player failed to notice a call.

**Example** — Dylan and a checkpoint both pass on the same 碰. Both receive the same grade even if one would have drawn a winning tile next. If taking the 碰 and passing are both within δ of the best choice, either earns credit.

### Skill metrics

Assign each eligible decision one primary skill using the visible position before seeing the answer or outcome. Allow secondary tags for finding examples. Count the decision once overall. Use the [skill tree](requirements.md#mahjong-skill-tree) for both humans and checkpoints.

| Skill | Opportunities | Candidate diagnostic |
| --- | --- | --- |
| 牌效率 | Discards at the same distance from winning | Unseen improving copies given up |
| 听牌选择 | Choice between legal waits | Winning copies and expected payout traded away |
| 吃碰杠判断 | Legal call versus pass, including missed chances | Costly calls and costly passes per 100 scored call opportunities |
| 做大牌 | Speed versus higher scoring potential | Estimated score lost by overcommitting or abandoning value |
| 放铳风险 | Threat present with alternative discards | Estimated difference in deal-in risk and expected loss |
| 攻守转换 | A plausible choice to push or defend | Cost of pushing too far or folding too early |

Start each skill with the existing costly mistake rate. Experiment with the diagnostics above and mean expected score lost per scored decision. A move can sacrifice tile efficiency to reduce risk. Grade its overall value before teaching that trade-off. Separate prompted and unprompted choices and display the scored count out of eligible opportunities.

Compare proposed metrics on the same saved decisions. Check stability across fresh games, sensitivity to opponent mix and ability to predict later unassisted performance. Keep the original metric as the baseline. Freeze metric versions and thresholds before the final test. Use sparse or unstable metrics for exploration only.

## How to judge success

Freeze the minimum number of original scored decisions in each tested skill before comparing sessions. Ten games alone cannot establish improvement. Report missed and ungraded opportunities alongside each score. With five mistakes in 50 scored out of 100 eligible decisions, the scored rate is 10%, but the full rate could be 5–55%. Withhold promotion when coverage or skill mix cannot support the comparison. Keep published examples and their close variants out of the sealed test. Include ordinary non-callable discards among timed tests. A pass alone cannot show the player noticed a call.

**Primary in-app metric** — Change in costly mistakes per 100 scored, unassisted decisions from baseline to a delayed follow-up. A lower rate indicates improvement under the tested conditions. Compute each rate as 100 × costly mistakes / (costly mistakes + acceptable decisions). If nothing was scored, show “insufficient evidence”. Report how many decisions were scored out of all eligible decisions.

1. Offer a separate unassisted baseline under the family’s 四川麻将 rules before coaching starts. If Dylan opts in later, date that baseline from his first test. Reserve unseen hands for later tests with the same mix of skills and difficulty. Keep test hands out of practice.
2. Repeat the test in a later session after a break from coaching. At both baseline and follow-up, score only the first choice, with hints, call prompts, automatic sorting, feedback and 悔棋 disabled.
3. Compare matching sets using the same scoring version. If the evaluator changes, rescore both sets from saved first choices or start a new baseline. Flag differences in coverage or skill mix that make a comparison unreliable.
4. Report raw counts and rates overall and by skill. Check whether gains persist across later sessions. A before-and-after comparison tracks progress. Use the separate experiment below to test whether explanations helped.

## Evaluating the teacher

**Decision.** Use Langfuse for teacher evaluation. Dylan designates each major teacher-agent iteration and manually starts one benchmark for it outside CI. Individual prompt edits, model changes, PRs, merges and schedules never trigger a run. Keep these benchmarks separate from playing-model tournaments, player ratings and the [token-free CI suite](../engineering/methodology.md#monorepo-and-ci).

Use a fixed, versioned set of questions for each comparison. Record the agent, prompt, model and dataset versions with each run. Compare the candidate with the previous iteration’s saved results on matching cases. Reuse the earlier answers to avoid paying for the baseline again. Report new cases separately and track total tokens and cost per iteration.

**Integration.** Run the Rust agent on the Mac mini and send only the selected benchmark traces to [Langfuse Experiments via OpenTelemetry](https://langfuse.com/docs/evaluation/experiments/experiments-via-opentelemetry). Keep routine player history on the device. The game works without Langfuse.

**Hosting remains open.** [Langfuse Cloud](https://langfuse.com/security/data-regions) would minimize maintenance if selected benchmark inputs and replies can leave the LAN. [Self-hosting](https://langfuse.com/self-hosting/docker-compose) keeps trace storage local and adds separate database and worker services to maintain. Neither option adds a database to the game.

### Can I trust the answer?

Start with the [worked puzzle cases](../engineering/architecture.md#worked-test-cases). For each case, record the rules, visible tiles, question, tool calls, verified facts, final response, latency and tokens. Compare concrete claims with the rules engine. Read a sample of the actual replies to catch misleading wording or reasoning.

| Test | What a good teacher does |
| --- | --- |
| Ask what completes 23456万 12355789筒 under the example rules | Finds 一、四、七万 and shows a valid grouping for each |
| Insist that 四万 cannot work because I already hold one | Rechecks the hand and demonstrates 234 + 456 without dropping 四万 |
| Add the visible tiles from the third worked case to the second discard puzzle | Recomputes the answer and accepts both 三万 and 六万 |
| Ask which opponent will win with no public history | Explains what is unknown and avoids inventing hidden hands |
| Ask “她是不是偷看了我的牌？” after a bot avoids the winning tile | Reconstructs the bot’s view, tests the player’s objection and separates what the replay verifies from the teacher’s guess. Ask Dylan whether he can now explain how a fair player could make that choice. |
| Ask why the leader risked dealing in, then replay with a smaller lead | Separates visible clues from guesses and checks whether the same payment would cost first place |
| Ask whether 东家 deliberately fooled 南家 in 四家复盘 | Compares South’s visible clues with East’s actual hand, tests an alternative and leaves intent uncertain |
| Ask whether passing was a mistake because the next tile would have won | Separates the fixed-wall replay from the decision estimate and preserves the original grade |
| Replay a routine turn, a repeated topic and an unsupported hunch | No notification, pause or coaching request |
| A useful subjective preference with no measurable score difference | One optional topic, a confident first-person explanation on tap and unchanged grade |
| Ask “为什么？”, then “还是没懂”, then “那打六万呢？” from a live tip or a 复盘 finding | Keeps the selected decision in view, explains it another way and checks the requested alternative without repeating the whole review |

Report failures by type, including missed legal answers, unsupported claims, stale context and failure to correct an error. Check whether a requested comparison actually ran. Save failing conversations as candidates for the next major benchmark. Keep response time and cost separate from correctness.

### Did the explanation help Dylan?

1. Start with one skill such as recognizing multi-sided waits. Prepare pairs of similarly difficult but distinct patterns. Randomly assign one pattern in each pair to answer-only practice and the other to the same answer plus a teacher explanation. Keep each pattern family in one condition.
2. Give both conditions equal practice opportunities. In a later session, mix unseen variations of both groups without hints or feedback. Include a near miss where the learned shortcut fails. Count first-attempt errors and report the number tested in each group.
3. Compare error rates and time spent. Review examples where a convincing lesson led to a wrong answer. With one learner, few examples and possible transfer between patterns, treat the result as personal evidence. Repeat on other skills before choosing a teaching approach.

The simplest useful record is one lesson, the cue Dylan took away and what he did the next time the same idea appeared unaided.

**Could the teacher beat a great narrator?** Try the same comparison with a narrated replay and an interactive lesson on a different, matched hand. Pause before the revealing discard. Let the learner predict what the opponent will throw, question the read and try the opponent’s seat in a separate practice scenario. Later, test whether the learner spots the clue unaided and changes their mind when it disappears. Try this with Japanese 立直 and Chinese 四川血战到底 examples tailored to each ruleset.

## Other checks

- Run identical cases through the offline app and the training pipeline. Swapping a human for a checkpoint, disabling the LLM or changing unseen tiles must leave grades and totals unchanged. Include equivalent discards, passing on a call, an unresolved choice and an empty assessment.
- Replay identical visible positions with different hidden deals and subsequent outcomes. With fixed evaluation seeds, live estimates, confidence and grades must stay unchanged. Check that the post-game reveal reflects each actual deal. Across held-out games, check how often opponents really were 听牌 when estimates were near 70%. Test close decisions, positive feedback, missed calls and offline play.
- Before release, validate lesson accuracy with expert-reviewed positions and measure battery use and latency on phones. Defer expensive comparisons until after the hand when necessary.
- Test two taps on 悔棋, stale saves, reopening a hint after a rewind and disconnecting the Mac mini mid-hand.

## Deferred until public release or monetization

- Complete the [DeepSeek gateway checks](future-ideas.md#deepseek-gateway-before-public-release) before public release or monetization, whichever comes first.
- Review the cost of serving tips and 复盘 before setting prices. Use observed demand to plan any expansion beyond the [initial capacity target](../engineering/architecture.md#concurrent-teacher-use).
- See [purchase ideas](requirements.md#purchase-ideas-if-we-decide-to-monetize). Revisit storefront pricing, transaction verification, interrupted purchases, refunds and regional requirements before enabling real payments.
- Checkout references for later include [Steam Wallet](https://partner.steamgames.com/doc/features/microtransactions/implementation), [StoreKit](https://developer.apple.com/in-app-purchase/), [Google Play](https://developer.android.com/google/play/billing/lifecycle/one-time) and [WeChat Pay](https://pay.wechatpay.cn/doc/v3/merchant/4012791874).
