# Mahjong rulesets

**Product scope.** The [four required families](#required-families) are 国标, 日本立直, 广东 and 四川. One playing model covers the rulesets we choose to support. 四川血战到底 is a priority for family practice and a candidate for early emphasis in training. Prototype 1 targets all 48 [practice presets](#prototype-1-presets), including the two MCR walls and the red-five riichi variant. Exact house agreements and launch choices remain open.

**Track three levels of coverage.** The survey inventories distinct mechanics for long-term design. An implemented ruleset needs passing Rust fixtures for its exact combination. A trained ruleset additionally needs measured checkpoint results on that combination. Track grading readiness separately. At design time no survey entry alone qualifies for play. A supported family does not certify every local variation. Target the four families first and reuse shared mechanics.

## Ruleset selection

- **Rule** — One reusable mechanic. 定缺 governs the suit a player must clear. 血战到底 governs what happens after a win. A rule may have parameters, such as a scoring cap.
- **Ruleset** — A named, versioned collection of rules, such as 四川麻将. Each ruleset specifies its defaults, fixed requirements and permitted changes. A city can have several house versions.

Before dealing, [resolve the ruleset](../engineering/game-engine.md#rules-and-rulesets) and save the exact rules for play, self-play, puzzles and replay. Language, voices, bot difficulty and prompts remain separate preferences. A family groups related rulesets for research and training reports.

### 四川麻将 example

**Family agreement still to confirm.** Use this four-seat practice example for independent checks until the family has settled the terms. Record the exact exchange direction, 定缺 exceptions, qualifying hands, 番 table and cap, 自摸加底 or 加番, 点杠花 payer, 呼叫转移, 退杠 and the 查叫 and 花猪 payees and amounts. The family practice requirement includes 未打缺 when three opponents have won. Confirm whether the last-tile penalties can stack. Save one worked deal with each seat’s opening and closing balance per disputed rule. No family-labelled benchmark until those answers are confirmed.

**Provisional test cases.** Use the [Sichuan practice settlement](#sichuan-practice-settlement) below. With A, B, C and D starting at 1,000 each, an ordinary A win solely paid by B ends at 1,100 / 900 / 1,000 / 1,000. With A retired, B and C ready at 100 each and D unready at exhaustion, add 0 / +100 / +100 / −200 under the per-ready-seat example. Keep these example amounts distinct from a confirmed house agreement.

This example shows one possible Chengdu agreement. 四川麻将 is the ruleset. Each row describes a rule or its parameters. The family’s exact house settings remain open.

| Rule | Example choice | What it controls |
| --- | --- | --- |
| 牌具 | 108 suited tiles | Which tiles can appear in the wall |
| 换三张 | On | Exchange three tiles of one suit before 定缺 |
| 定缺 | On | Choose a suit to clear, restrict discards and check 胡 eligibility |
| 吃 | Off | Remove the sequence claim while allowing sequences in a hand |
| 血战到底 | On | Winners leave active play. Continue until three seats have won or the wall runs out |
| 血流成河 | Off | When enabled, winners keep playing and can win again until the wall runs out |
| 计分与结算 | Selected house table | Pattern values, caps, who pays for 自摸 and how to settle 流局 |

血战到底 and 血流成河 are mutually exclusive rules. Replacing one with the other leaves 定缺 unchanged. In the survey, 四川血战到底 is shorthand for 四川麻将 with 血战到底 enabled.

### How to count coverage

For each surveyed variant, map its differences to the [six parts below](#anatomy-of-a-ruleset). Pin any unverified behavior as a provisional baseline and record what remains to confirm. Track each distinct rule through engine checks, training exposure and [model evaluation](../training/playing-model.md#training-coverage). Include a legal example that exercises the rule and a contrasting case where the expected outcome changes.

For example, 日本三麻 and 湖北卡五星 both exercise three-seat play. Testing seat count leaves 卡五星’s 亮倒 untested. Cover that declaration and its visibility rules in a valid configuration even if the product omits a named 卡五星 ruleset. Likewise, adding another city name to an identical configuration adds no new coverage.

## Anatomy of a ruleset

Describe each ruleset in six parts. The same answers drive the table, bots, puzzles, teacher and replay. The regional survey below gives examples of where those answers differ.

| Part | Question | What the ruleset defines |
| --- | --- | --- |
| 1. 开局与牌具 | What is on the table? | Seats, tile counts and roles, starting hand size, dealer, fixed 牌山, indicators and replacement draws. Specify the order and visibility of opening choices such as 换三张 and 定缺. |
| 2. 行牌与操作 | What can I do now? | Available actions by phase and seat, their legal targets, response priority, simultaneous claims and the consequences of passing. |
| 3. 牌型与胡牌条件 | Can I 胡 on this tile? | Accepted hand structures, qualifying patterns, minimum score and restrictions by win source, declarations and previous actions. |
| 4. 番型与计分 | How much is this win worth? | Values for scoring patterns and bonuses, which can combine, which exclude each other, and how to apply multipliers, rounding and caps. |
| 5. 金豆结算 | Who pays whom, how much and when? | Settle in the ruleset’s own points. Convert every change to a [common 金豆 scale](#from-a-winning-hand-to-金豆) where the smallest ordinary win earns 100 金豆. Preserve the reason for each change. |
| 6. 续局与终局 | Who plays next? | Which seats continue after a win, whether a seat can win again, when the hand ends, what happens at 流局 and how to choose the next dealer. |

These parts interact. For example, deciding whether 胡 is legal can require counting qualifying 番 first. In 血战到底, the seats still playing determine who pays for the next 自摸.

### Table setup

Specify seat count, starting hand size and tile inventory separately. Three-seat 卡五星 changes the turn order, 台湾十六张 changes the hand size and 广东100张 removes a suit. Keep each tile’s physical identity in the fixed 牌山. Its role comes from the ruleset. For example, 红中 can be absent, a wildcard, a bonus or a special 杠.

#### 花牌 and replacement draws

The standard eight 花牌 comprise one copy each of **春、夏、秋、冬** (seasons) and **梅、兰、竹、菊** (flowers). Adding them to 108 suited tiles and 28 honors gives 144 tiles. Keep the identity and owner of each exposed flower. A seat can score differently for two flowers of the same group. Derive which tiles trigger replacement from the ruleset. The 福州 example below has 36 such tiles in the same 144-tile set.

| Example edition | Tiles | How flowers affect play |
| --- | ---: | --- |
| [广东鸡平胡](https://www.gametea.com/news/201106/1903.html) and [广东推倒胡](https://www.jj.cn/news/320/20111025103000019369.shtml) | 136 | Both omit the eight flowers. A confirmed 杠 still requires a replacement draw. |
| [广东惠州麻将](https://www.jxmj.com/a/a413.html) | 144 | This four-seat version scores eligible flowers for the winner. Each adds one point from each opponent before the 马 multiplier. A room option can exclude 鸡胡 from flower scoring. |
| [香港麻雀總例 · flower rules][hk-flowers] | 144 | 正花 depends on seat wind. A full set of seasons or flowers can also score. A player may qualify for 花糊 on the flowers themselves. |
| [国标 · MCR, patterns 46 and 81](https://mahjong-europe.org/portal/images/docs/mcr_EN.pdf#page=18) | 144 | Each exposed flower adds one point after the hand qualifies. A flower replacement can produce 自摸. The rules also permit discarding an unreplaced flower. |
| 四川血战到底 / 日本四人立直 (WRC) | 108 / 136 | Neither includes flowers. WRC reserves specific positions for 杠 replacements and indicators. |

**Opening dice.** Specify whether the ruleset uses dice, the number of rolls and how the results locate the wall break. Record the results with the fixed wall so display preferences and replay cannot change the deal.

**Sichuan practice wall.** The [Sichuan reference](https://www.sanbaiman.com/old_blogs/tools/rules/MIL-SBR.pdf#page=12) informs the example. The prototype places 14 stacks at East and West and 13 at South and North. With the fixed 4 + 3 roll, start at West after skipping three stacks from its right. Walk clockwise, upper tile then lower, taking 杠 replacements from the same end in this ruleset. With 22 tiles left, the next draw is the upper tile of North’s sixth stack from the right. With 21 left it is the lower tile of that stack. Other rulesets must supply their own wall and replacement procedure.

**Opening deal.** Follow the ruleset’s seat order and timing before the first discard. Under the [Hong Kong opening procedure][hk-deal], East replaces first, then South, West and North. If East’s replacement is another flower, East waits for the next pass. For example, East and South each start with one flower. The next three tiles from the tail are 梅、五筒、九条. East exposes 梅, South receives 五筒, then East receives 九条. Replacing twice immediately would give both players the wrong tiles.

**During a turn.** An ordinary draw comes from the head of the wall. Check the drawn tile against the ruleset before advancing the turn.

1. Check whether the player has a decision. Under the [Hong Kong 花糊 rules][hk-flowers], drawing a seventh or eighth flower can allow an immediate win. Taking the replacement passes that opportunity. Seven flowers in the opening deal have a separate declaration window. In MCR, preserve the option to discard the newly drawn flower.
2. When replacing, expose the flower beside the owner’s hand. It contributes no tile to a set or pair and opens no discard claim. Take one replacement from the designated position, usually the tail. If it is another flower, evaluate it again. Automate only forced steps.
3. With a playable replacement, resume the same seat’s turn. Check for 胡 and any other legal actions before requiring a discard. For example, drawing 春, replacing it with 菊 and then drawing 六筒 consumes three tiles. Two flowers are public. Only the owner sees 六筒 until play reveals it.

**补花 and 杠后补牌.** Both use the [fixed 牌山](requirements.md#fair-play-and-the-牌山). Record why each draw occurred and where it came from. Resolve any 抢杠胡 first. A robbed 杠 consumes no replacement. In [WRC §8.13](https://www.worldriichi.org/wrc-rules), a completed 杠 uses the next 岭上牌, reveals the corresponding 杠宝牌 indicator and moves the live wall boundary to keep 14 tiles in the dead wall.

The immediate cause of the winning draw matters. In [MCR pattern 46](https://mahjong-europe.org/portal/images/docs/mcr_EN.pdf#page=16), winning directly on the 杠 replacement earns 杠上开花. If that replacement is 春 and the subsequent 补花 produces the winning 六筒, apply 自摸 instead. Recheck the eight-point minimum before adding flower points.

**Wall exhaustion and replay.** Check replacement availability before allowing a 杠. If the last drawable tile is a flower, resolve any legal declaration or discard, then apply the ruleset’s exhaustion rule. Never reuse a tile, consume a protected indicator or extend the wall. A ruleset must define this boundary case before it is playable. [悔棋 and replay](../engineering/game-history.md) restore the pending seat, opening pass, exposed flowers, draw causes and consumed positions. Keep the wall order and private replacement faces out of other seats’ observations.

[hk-deal]: https://static1.squarespace.com/static/69fb2e71e03eda79b41ed536/t/6a735a3d189a197d3a88a1ff/1785944637696/HKMA_Rules_Bilingual_2026_MegaMahj.pdf#page=13
[hk-flowers]: https://static1.squarespace.com/static/69fb2e71e03eda79b41ed536/t/6a735a3d189a197d3a88a1ff/1785944637696/HKMA_Rules_Bilingual_2026_MegaMahj.pdf#page=31

### Player actions

Use a shared vocabulary of actions and tile arguments. The ruleset and current phase determine who may act, which step is required, what is optional and which mistakes can be attempted. On a normal turn the seat draws, then chooses among discards and available declarations. Between turns a seat can respond to a discard or a robbable 杠. Resolve competing responses before advancing. Simultaneous collection is our digital practice convention. Check the edition’s actual timing rules before claiming full tournament equivalence.

For each decision distinguish [impossible, legal and punishable actions](../engineering/game-engine.md#attempts-and-legal-moves). Only legal and punishable attempts reach the player or trained bot. A failed claim due to priority is legal. Keep prompts and input methods independent. Turning off 提示弹窗 hides all call reminders while leaving the legal moves unchanged.

| Action | Example of the decision the engine makes |
| --- | --- |
| 换三张、定缺 | Which tiles can move, when are choices revealed and which suit must be discarded first? |
| 摸牌、补花、出牌 | Is this an ordinary draw or a replacement draw? Can the player claim 花糊, replace the flower or discard it? Which specific tiles may the player discard? |
| 吃、碰、杠 | 四川血战到底 excludes 吃. 广东鸡平胡 allows the next player to 吃 with a valid sequence. Check 明杠, 暗杠 and 补杠 separately, including any opportunity to 抢杠胡. |
| 立直、报听、亮倒 | 日本立直 offers 立直 under the conditions below. The Chinese rulesets in the required families omit it. Other declarations such as 上海敲麻的敲 and 卡五星的亮倒 have their own visibility and restrictions. |
| 胡、过 | Check the specific winning tile and its source. Resolve competing claims before applying payments. Record how a pass affects later claims and when that restriction expires. |

#### When a discard can be claimed

**Digital practice.** Hold the next draw while responders consider the last discard. Default to 3 seconds for humans, adjustable in settings. Resolve earlier if all replies are in. Silence passes automatically. The duration is a trainer choice. It does not define the timing in every edition.

| Published edition | Cutoff for a discard |
| --- | --- |
| [四川 SBR §8](https://www.sanbaiman.com/old_blogs/tools/rules/MIL-SBR.pdf#page=16) | Ordinary calls have a three-second limit. At 焦点桌 the cutoff is when the next player properly draws and removes the tile from the playing area. No 吃. |
| [WRC 2025 §§8.1–8.2](https://www.worldriichi.org/s/WRC-Rules-2025-42fx.pdf#page=26) | A group or win can be called until the next draw. The drawing player loses that right upon touching the wall. Timing also affects priority. |
| [EMA Riichi 2025](https://mahjong-europe.org/portal/images/docs/Riichi-rules-2025-EN.pdf#page=11) | 碰 or 明杠 closes at the draw. Another eligible player may still claim a win until the next discard, concealed or extended quad, or self-draw win, subject to the fast-play exception. |

Configure claim deadlines by kind and edition. Distinguish 明杠 on a discard from own-turn 暗杠 or 加杠 and the separate 抢杠胡 window. Require dedicated tests for extended claims before enabling such an edition. Label the simplified practice convention wherever it differs.

#### Required steps and violations

**Practice ruling table.** Use the following provisional terms until a named edition overrides them. Charge 600 金豆 total per committed false declaration or 漏打, once per violation. Split among the other starting seats including retired winners, 200 each at four seats or 300 each at three. Retired seats can receive transfers without acting. Keep the amount, recipients and recovery together in the versioned rule. Use identical terms for human and bot attempts. A stalled program is a technical error outside this table.

For each [manual practice](requirements.md#practicing-table-procedure) violation define the attempted action or missed obligation, when it becomes a violation, who pays whom, the amount or formula, when payment is due and how play resumes. The engine can recognize an attempt without executing its invalid tile movement.

| Situation | Resolution |
| --- | --- |
| [摸牌动画](requirements.md#摸牌动画) | Dropping the tile into the hand, clicking outside the window or pressing Escape commits the same required draw exactly once. A cancelled drag leaves the draw pending. |
| Discard submitted while a draw is due | Reject the discard. Preserve the required draw, the wall, the balance and eligibility to win. |
| End turn submitted while a discard is due, or the required discard deadline expires | Fine 漏打 once. Keep the discard outstanding. Expiry consumes the deadline and leaves the player to choose, with no repeated fine or automatic discard. |
| Discard after 碰 or dealer’s opening discard with a complete starting hand | No draw was due. Validate the discard normally. |
| Human or bot declares 碰 on its own discard turn | Record [错碰](../engineering/game-engine.md#attempts-and-legal-moves), charge the ruleset penalty once and keep the discard due. |
| Supported but false 吃、碰、杠、胡 (诈胡) in a response | Collect the fine at resolution and forfeit this claim. Preserve other seats’ valid wins. |
| Unsupported declaration, malformed or stale reply | Reject without payment. A legal claim losing priority is also free. |
| Other false supported declarations while owing a discard | Fine once and preserve the original obligation and time remaining. |
| Optional 碰 window expires | Resolve as 过, preserving the timeout in history. No procedural penalty applies. |

#### Same hand, different choices

**听牌 describes a hand. 立直 is a declaration.** Consider the closed hand **一二三筒 · 四五六筒 · 七八九筒 · 四五条 · 八八条 · 三万**. Discarding 三万 leaves a wait on 三条 or 六条. In the Sichuan example, the player chose 缺万.

| Moment | 日本立直 · [WRC 2025 §8.9](https://www.worldriichi.org/s/WRC-Rules-2025-42fx.pdf#page=29) | [四川血战到底](https://mahjchina.com/zh-cn/games/sichuan/) |
| --- | --- | --- |
| Before discarding | The player can discard 三万 normally or declare 立直 with that discard. | 三万 is the only tile of the missing suit. The player must discard it and has no 立直 choice. |
| Other seats respond | The declaration is public. If another seat wins on the declaration discard, void the declaration and return the 1,000-point deposit. | Opponents see the discard. Whether it left the player 听牌 is still an inference. |
| Next draw if play continues | After an accepted 立直, discard the drawn tile, win or make a permitted 暗杠. An ordinary discard into 听牌 leaves the hand flexible. | Recompute legal discards including any forced 缺门 discard. Reaching 听牌 alone never locks the hand. |

The same tiles can lead to different legal moves and different information for the teacher. Preserve the declaration, its resolution and any payment in [game history](../engineering/game-history.md). A replay cannot reconstruct the player's choice from the final tiles alone.

### Winning hands and scoring patterns

For each supported ruleset, list the allowed 牌型 and 番型. For each entry, describe how to recognize it, whether it qualifies the hand to win, how much it scores and which other entries can count with it. Include one example and one near miss for [牌型练习](requirements.md#牌型练习).

| Check | Example |
| --- | --- |
| Does the hand have a valid structure? | Four sets and a pair is one structure. 七对 needs its own recognition rule where allowed. 台湾十六张 normally needs five sets and a pair. |
| May this seat win this way? | A hand that still contains the 定缺 suit fails in 血战到底. In 日本立直, 振听 can block a discard win while leaving 自摸 available. In 国标, seven qualifying points plus a flower falls short of the eight-point minimum. |
| Which features score together? | 清一色 describes suit composition. 碰碰胡 describes the sets. A hand can match both. Apply the ruleset’s combination rules before assigning a value. If the tiles admit multiple groupings, evaluate the valid interpretations under those same rules. |

### Win circumstances and 杠 payments

A completed hand tells us which 牌型 it matches. The events leading to 胡 tell us which additional 番 apply. For example, the same 清一色 can win on an ordinary draw or on the replacement tile for a 杠. Both are 自摸. Only the second qualifies for 杠上花 under the [2025 Sichuan competition rules (SBR)](https://www.sanbaiman.com/old_blogs/tools/rules/MIL-SBR.pdf).

| Rule | Trigger | Example under SBR |
| --- | --- | --- |
| 杠上花（杠上开花） | The player completes a 杠 and wins directly on its replacement draw | 自摸, +1 番 |
| 杠上炮 | Another player wins on the discard immediately following the 杠, or on a subsequent 加杠 in that sequence | +1 番. The preceding 杠 stands but earns no separate 杠 payment |
| 抢杠胡 | Another player wins on the tile being added to a 碰 | +1 番. The attempted 加杠 fails. The 碰 remains and no replacement is drawn |
| 海底 | Win on the final wall draw or the qualifying discard after exhaustion | +1 番. Track the last-tile condition separately from the draw cause |

**呼叫转移 is a payment rule.** The [practice profile](#sichuan-practice-settlement) transfers proceeds, while [SBR p. 20](https://www.sanbaiman.com/old_blogs/tools/rules/MIL-SBR.pdf#page=20) reverses them. Keep the policies mutually exclusive. The [Chengdu competition document](https://www.ssva.org.cn/upload/file/2025-08-22/6389146967009551555075859.pdf#page=22) needs separate verification before assigning a tournament label.

Each ruleset specifies eligible 杠 types, how intervening 补花 affects the chain, which awards combine with 自摸 or 海底, and how caps apply. For [MCR pattern 46](https://www.mahjongdenhaag.nl/mcrfan46-out-with-replacement-tile), winning on a subsequent flower replacement does not qualify. For SBR 查叫, exclude 杠上花、杠上炮、抢杠 and 海底 when pricing a theoretical win. See the [event rules](../engineering/rule-language.md#win-circumstances).

### From a winning hand to 金豆

**The smallest ordinary win earns the winner 100 金豆 across rulesets.** This is the proposed common unit for the trainer. Measure the winner’s total receipts across all payers. If three opponents pay equally for the baseline win, their combined payment is 100 金豆. 金豆 is a score with no purchase or cash value.

1. **Choose a reference win for each versioned ruleset.** Use the lowest positive ordinary payout with all seats active, a single non-dealer winner where applicable, and no optional bonuses, prior deposits, repeat-dealer extras or unrelated payments. Compare legal win sources. If ordinary wins require 自摸, use the smallest legal 自摸. Include mandatory base payments from every payer.
2. **Settle in native points first.** Apply the ruleset’s own minimum, pattern combinations, caps, rounding and payer rules. For each seat, use `金豆 change = native point change × 100 / reference winner’s native gain`.
3. **Keep the rate fixed.** Apply it to wins, 杠, deposits, refunds and penalties for the whole ruleset. Keep separate transfers for multiple winners. A change in active seats or a larger hand changes the payout and leaves the rate alone. Save the reference case and rate with the ruleset version.

| Reference example | Winner’s native gain | 金豆 per point | Winner receives |
| --- | ---: | ---: | ---: |
| [四川血战到底](https://mahjchina.com/zh-cn/games/sichuan/) · 平胡, ordinary 点炮 | 1 | 100 | 100 金豆 |
| [国标 MCR](https://mahjong-europe.org/portal/images/docs/mcr_EN.pdf#page=18) · 8 qualifying points, 点炮, no flowers | 16 + 8 + 8 = 32 | 100/32 | 100 金豆 |
| [日本四人立直](https://riichi.wiki/Score_table_memorization) · non-dealer 荣和, 1 han 30 fu, no extras | 1,000 | 0.1 | 100 金豆 |
| 广东推倒胡 · ordinary 自摸 only, each opponent pays the same amount P | 3 × P | 100/(3 × P) | 100 金豆 |

The Guangdong row shows how to normalize a self-draw-only game. Practice fixes P at 1, so the winner gains 3 and the rate is 100/3. For every supported ruleset, verify a real reference hand and its full payment breakdown before using that rate.

**Worked examples.** In the cited 四川 version, assume no 根 or special events. A is the winner.

| Win | Who pays | Native change for A / B / C / D | 金豆 change for A / B / C / D |
| --- | --- | --- | --- |
| 平胡, B 点炮 | B pays 1 | +1 / −1 / 0 / 0 | +100 / −100 / 0 / 0 |
| 平胡, 自摸 | Three opponents each pay 2 | +6 / −2 / −2 / −2 | +600 / −200 / −200 / −200 |
| 碰碰胡, 自摸 | Three opponents each pay 3 | +9 / −3 / −3 / −3 | +900 / −300 / −300 / −300 |
| 平胡, 自摸 after D already won | Only B and C each pay 2 | +4 / −2 / −2 / 0 | +400 / −200 / −200 / 0 |

These are changes for a single win. A full hand can also include earlier 杠 payments and later adjustments. The teacher should be able to explain both why 碰碰胡 earned more here and why the same 平胡 earned less after D left play.

**Precision and comparison.** Keep exact fractions until display. Three equal shares of 100 are each 100/3. Rounding each to 33 would lose one 金豆. Derive displayed balances from cumulative native scores, and keep transfers balanced across seats and any deposit pool. Rewind and replay use the original amounts and rate. A gain of 300 金豆 means three reference wins in either game. Win frequency, volatility and opportunities to win repeatedly still vary. Use native tournament results for [model evaluation](../training/playing-model.md) and keep skill estimates separate from the 金豆 balance.

### What happens after 胡

**Proposed 血流 practice edition.** The source below establishes repeat wins. These additional choices define a testable practice game. On 自摸, put the winning draw face up in a separate win area and retain the previous hand. On a claimed discard, move that one copy to the win area and reference it from every winning record. Keep concealed tiles private. Record the pre-win hand for scoring. Winners continue normally on future turns, may change waits and may win again or pay another winner. On 自摸 all other active seats pay. On a discard the discarder pays each winner. Record each award once and settle the ledger at exhaustion. Continue with the next seat after the drawer or discarder. At the last tile resolve all wins before settlement. Test a repeat win followed by a loss and a shared discard win in one replay. Reject an edition that omits its continuation terms.

Resolve all claims on the same discard together. Track the winners of each event, the seats still playing and whether the hand has ended separately.

| Ruleset | After a confirmed win | When does play stop? |
| --- | --- | --- |
| [日本立直 · WRC](https://www.worldriichi.org/wrc-rules) | Settle the hand and determine the next dealer. | A win ends play for the whole table. Draws follow the ruleset’s draw rules. |
| [四川血战到底](https://mahjchina.com/zh-cn/games/sichuan/) | Each winner stops drawing, discarding and responding. Remaining seats continue with the same hands and wall. | Stop once at least three seats have won or the wall runs out. Apply any remaining adjustments such as 查叫、花猪 or 退杠. |
| [四川血流成河](https://www.gametea.com/ask/201701/4650.html) | Winners remain active. They can win again or deal into someone else’s win. | Continue until the wall runs out, even if three seats have already won. |

In ordinary 血战到底 play, a player who has won can still watch the live hand. Keep opponents’ concealed tiles and the remaining wall private until final settlement. Save each win separately so 悔棋 can restore the active seats, balances and wall position before that win.

### Sichuan settlement checks

Record why the hand ended. Check the last discard and all competing wins before settlement. Use the following independent conditions for 四川血战到底.

| Trigger | Check | Consequence |
| --- | --- | --- |
| Third winner in the family practice ruleset | **未打缺 / 查花猪** — Does the remaining seat still hold any tile of its declared missing suit? | Apply the heavy house penalty even if tiles remain in the wall. A player who cleared the suit owes no penalty merely for finishing last. |
| Wall exhausted | **查叫（查大叫）** — Which eligible players who have yet to win are 听牌? | Charge 未听牌 players according to the ruleset. Determine readiness from legal winning tiles under the ruleset, even though no further draw will occur. |
| Wall exhausted with uncleared suits or earlier 杠 payments | Check the selected edition’s 花猪 and 退杠 rules separately. | Specify eligibility, precedence, whether charges combine and who receives each transfer. Resolve each charge once if the third win also uses the last tile. |

**Example.** A has won. When the wall runs out, B and C are 听牌 and D has cleared the missing suit but is 未听牌. Under a rule where each ready opponent receives their maximum eligible hand value, D pays B and C separately. A receives no 查叫 payment. Use the ruleset’s fixed 金豆 conversion. The legal wait test must account for the edition’s treatment of exhausted tile copies.

**House rules vary.** The [published example](https://mahjchina.com/zh-cn/games/sichuan/) describes adjustments at wall exhaustion and values 查叫 by the highest eligible base score. Keep the family’s third-winner trigger explicit. Set the amounts, payees, treatment of a player who never had enough turns to clear the suit, and the all-unready case when resolving the ruleset. Display the applicable terms before dealing.

## Required families

These four families supply eight practice presets. Botzone and Red-Five have independent identities and fixtures.

| Ruleset | Tiles | Decisions the game and model must handle |
| --- | ---: | --- |
| [国标 · MCR](https://mahjong-europe.org/portal/images/docs/mcr_EN.pdf) | 144 | Replace flowers. Score [81 patterns](https://www.mdpi.com/1999-4893/16/5/235). A hand needs 8 points before flower bonuses. Completing the tile pattern alone can leave a player short. |
| [Botzone · 国标](https://huggingface.co/datasets/Dannibal/mcr-final2026-testset) | 136 | No flowers. The dealer and three other seats each draw from their own segment. |
| [日本 · 四人立直, WRC 2025](https://www.worldriichi.org/wrc-rules) | 136 | Check for a yaku. Track 立直, 宝牌 and 振听. A player in 振听 may still win by self-draw. WRC excludes red fives, while the [MahJax baseline](https://huggingface.co/nissymorimori/mahjax-baselines) includes them. |
| 日本 · 四人立直 Red-Five | 136 | One red 5m, 5p and 5s. Preserve each copy’s identity for scoring. |
| [广东 · 鸡平胡](https://www.gametea.com/news/201106/1903.html) | 136 | The next player may 吃. Allow wins on discards subject to 漏胡. Track the scoring cap. |
| [广东 · 推倒胡](https://www.jj.cn/news/320/20111025103000019369.shtml) | 136 | In this version, allow 碰 and 杠, forbid 吃 and ordinary discard wins, and allow 抢加杠胡. |
| [四川 · 血战到底](https://mahjchina.com/zh-cn/games/sichuan/) | 108 | Use suits only. Support optional 换三张, then 定缺. Clear the missing suit first. No 吃. Winners stop playing. Continue until three winners or wall exhaustion. |
| [四川 · 血流成河](https://www.gametea.com/ask/201701/4650.html) | 108 | Winners keep playing and can win again or deal into another win. Settle after the wall runs out. |

## Variant survey

The [storefront snapshot](../research/market-research.md#regional-storefront-snapshot) identifies names people encounter. The linked examples below illustrate specific versions. A shared name alone cannot establish that two apps, households or tournaments use identical rules.

### 大众麻将, Sichuan, Guangdong, Hong Kong and Taiwan

| Game or option | What changes at the table |
| --- | --- |
| 大众麻将 | 欢乐麻将 lists this separately from 国标麻将. In [JJ’s version](https://www.jj.cn/news/320/20111024134600019345.shtml), immediately discarding the same tile after 吃 reverses the benefit of the call. The previous action matters. |
| 四川麻将 · 四川 / 重庆 | Compare 四川血战 (血战到底) and 血流成河 above. In the [exchange example](https://mahjchina.com/zh-cn/games/sichuan/), each seat chooses three tiles of one suit for 换三张 before 定缺. Reveal suit choices only once everyone has chosen. |
| [四川红中麻将](https://doublewin.me/guides/mahjong-hz) | This 血战 version adds four 红中 wildcards to the 108 suited tiles. A hand can earn a bonus for winning without one. |
| 广东麻将 · [100张](https://wap.gamersky.com/news/Content-1519071.html) | Keep 筒, 条, winds and dragons. Removing 万 changes the possible waits even before the first discard. Compare the 136-tile 鸡平胡 and 推倒胡 examples above. |
| 广东 · [惠州麻将](https://www.jxmj.com/a/a413.html) | The 144-tile version includes eight flowers. Track flower payments separately from hand value and 杠 payments before applying the 马 multiplier. |
| 广东 · [红中王](https://www.taptap.io/tw/app/75296) | Tencent describes a bonus for holding 红中. [雀神广东麻将](https://qsgdmj.com/) lists the same name. The [practice profile](#guangdong-hubei-and-hunan) pins both choices. The app’s precise scoring and wildcard rules remain unverified. |
| [香港清章](https://www.hkmahjong.org/rules) | The local name 廣東牌 can refer to Hong Kong rules. Resolve the edition before applying a Guangdong ruleset. |
| [台湾十六张](https://www.hefenmahjong.com/zh-hant/rules/taiwanese) | A standard win takes five sets and a pair. A solver that always looks for four sets would reject it. |

### Wuhan and other Hubei cities

| Game or option | What changes at the table |
| --- | --- |
| 武汉麻将 · [开口翻](https://www.gameabc.com/news/201707/4178.html) | Track exposed sets, 赖子 use and special 杠 when calculating eligibility and payment. |
| [七皮四赖](https://majiangduiduipeng.com/d/20) (七皮四癞) | The revealed indicator determines the 赖子. The remaining 皮 and 红中 can serve as special 杠. Keep the indicator and the wildcard distinct. |
| [红中杠 / 红中发财杠](https://apps.apple.com/cn/app/id1480355770) | The listing distinguishes two options. In a [dual-dragon example](https://mahjong-manual.readthedocs.io/zh-cn/latest/variants/central.html), a single 红中 or 发财 can form a special 杠. Verify the eligible tiles and replacement draw for each version. |
| [卡五星](https://mahjong-manual.readthedocs.io/zh-cn/latest/variants/hubei.html) | An 襄阳 example uses three seats and 84 tiles (筒, 条, 中发白). [亮倒](https://wenku.baidu.com/view/3eab443ff48a6529647d27284b73f242336c31d5.html) can expose a ready hand to opponents, unlike a declaration that leaves the tiles concealed. |
| [卡五星 city options](https://apps.apple.com/cn/app/id1147496306) | 襄阳、孝感、随州、十堰、宜城 appear separately. Compare 亮倒 restrictions, who pays on a draw and scoring caps before treating city options as interchangeable. |

### Hunan, Shanghai and other regional examples

| Game or option | What changes at the table |
| --- | --- |
| [长沙麻将](https://hi8.com/g/changshamajiang) | 小胡 requires a pair of twos, fives or eights. 大胡 can waive that condition. 起手胡 can pay before ordinary play begins. |
| 湖南 · [红中麻将](https://casualchinesemahjong.com/rules/hunan-hongzhong.pdf) / [转转麻将](https://casualchinesemahjong.com/rules/hunan-zhuanzhuan.pdf) | The first example adds four wild 红中. The second uses 108 suited tiles, forbids 吃 and uses 抓鸟 for settlement. |
| [吉林麻将](https://casualchinesemahjong.com/rules/jilin.pdf) | This example distinguishes 夹胡 and 边胡. Evaluating the wait requires the winning tile and its role in the completed hand. The [local rooms](https://apps.apple.com/cn/app/id1171345565) may differ. |
| 上海麻将 · [敲麻](https://cs10.ala8.net/blog/shanghai-qiaoma-mahjong-knock-declaration-lezi-scoring) | Ordinary wins in this version require a prior 敲 to announce readiness. A declaration can be a prerequisite for winning. |
| 上海 · [百搭](https://www.17dp.com/down/gamelist/id/208) | An indicator determines the wildcard. The mapping has a special case when the indicator is a flower. |
| 上海 · [清混碰](https://hi8.com/g/shanghaimajiang) | This version drops 敲 and restricts winning patterns. 清一色, 混一色 and 碰碰胡 qualify, ordinary 平胡 does not. |
| 贵州 · [贵阳捉鸡](https://jingyan.baidu.com/article/a65957f4d027e624e77f9b56.html) | A reveal after a win changes which tiles score. Flipping 五万 makes 六万 count under 上鸡, and both 四万 and 六万 under 上下鸡. |
| 浙江 · [杭州麻将 / 杭麻](https://casualchinesemahjong.com/rules/hangzhou.pdf) | 财神 can be fixed as 白板 or determined by a reveal for each hand. Record how the wildcard was selected. |
| [沈阳麻将](https://www.pook.com/games/symj.html) | This version checks 开门 and 幺九 requirements. A structurally complete concealed hand can fail the eligibility check. |
| [南京麻将](https://nanjingmj.uc55.com/Rule/Detail/201202_000263.html) | Hard flowers affect eligibility for an open 小胡. A qualifying collection can trigger a 花杠 payment. |
| [南昌麻将](https://www.80166.com/guide/rule/embed_ncmj.html) | 正精 and 副精 have different values. Crossing the 冲关 threshold changes payment and the source of a tile can change who pays. |

### Additional examples from China and across Asia

These examples extend the mainland storefront sample. A rulebook or app listing establishes a version worth considering in the engine design. It gives no population estimate or popularity ranking.

| Example | What the engine needs to distinguish |
| --- | --- |
| [福州麻将](https://casualchinesemahjong.com/rules/fuzhou.pdf#page=1) | In this version all 28 wind and dragon tiles join the eight flowers as bonuses. Drawing 东 triggers a replacement even though 东 is a playable honor in other 144-tile games. |
| [宁波麻将](https://apps.apple.com/us/app/id1448322657) | This app groups 三百搭、七百搭 and 血流七百搭 under one city. Identify the wildcard rules and the continuation rules separately. |
| [哈尔滨麻将](https://apps.apple.com/cn/app/id1546689312) | The listing names 吃听、碰听 and 宝牌. Verify how a claim and a declaration of readiness interact before treating them as independent choices. |
| 日本 · [三人麻雀](https://www.maru-jan.com/guide/table/game_3ma_rule.html) | Maru-Jan treats 北 as a bonus wind in hand. Some [抜きドラ rules](https://mahjongcollege.com/rules/4672/) let the player extract it. A bonus tile can involve a strategic choice. |
| [Singapore Mahjong](https://mahjongsingapore.blogspot.com/2010/02/animal-tiles-and-their-use.html) | Animal tiles can pay immediately in pairs such as cat and rat. Track which bonuses a player already holds and when the pair is completed. |
| [Malaysian three-player Mahjong](https://www.sloperama.com/mahjongg/malaysian.html) | This version uses only dots among the numbered suits and includes Fly jokers. Three seats alone tell us little about the tile set. |
| [Vietnamese Mahjong](https://southerlymahjong.com.au/pages/mahjong-styles/vietnamese-mahjong) | One 160-tile version has 16 flowers and eight jokers with different substitution limits. Check which tiles each joker can represent when evaluating a wait. |

### Competition formats

The [China Mahjong Open](https://ori.hangzhou.com.cn/ornews/content/2026-11/19/content_9374049.htm) lists 国标, 立直 and 四川, including a 四川双人赛. Treat team membership and how results combine separately from the number of seats at a table. A pairs event alone does not establish a two-seat game.

[Local competition rules](https://www.hkexnews.hk/listedco/listconews/sehk/2026/0428/2026042804396_c.pdf) are recorded for 沈阳、上海、长沙、武汉、南京 and 南昌. The city examples above illustrate local play. An official event would need its own published edition.

## Prototype 1 presets

The rows below are the version 1 **provisional baseline** for headless play. They fix executable choices where the [survey](#variant-survey) cites only a name, describes incompatible rooms or gives no wall procedure. A source supports the particular mechanic cited. Practice defaults, settlement simplifications, city profiles, timing and penalties carry no claim of official or family equivalence. Changes require a new resolved version, including when two presets differ by only one switch. Keep behavioral features independent of the slug.

### Reading the preset tables

**Tile sets and hands.** Count four of each ordinary face. `108` = 万筒条 1–9. `112` adds four 中. `136` = 108 + winds and dragons. `136r` replaces one five per suit with a red copy. `144` = 136 + F8. `100` drops 万 from 136. `84k` drops the winds too. `108j` drops 2–8万 from 136. `148` = 144 + cat, rat, rooster and centipede. `84m` = 36 dots + 28 honors + F8 + four distinct faces + those four animals + four Fly. `160` = 136 + four numbered groups of four flowers + eight distinct joker slots. F8 means the seasons and plants, F20 includes all twelve dragons as bonuses, F36 includes all 28 honors. Hand size is ordinary/dealer, also the effective ready/winning size before counting the extra physical tile of each 杠.

**Wall.** Stacks are in East, South, West, North order (omit North at three seats). Count the first dice sum counterclockwise from dealer = 1. Skip the sum of all break dice from that side’s right, or the smaller die for `min`. Walk clockwise upper then lower. `2x2d6` means two throws by dealer then selected seat. The extra 杭州 d6 comes after dealing. H = head, T = reverse live tail, K = reserved 岭上, B = Botzone private segment in reverse order, no break. Reserve count excludes draws. D = dora pairs. I = one protected indicator, H/T specify the end. A bare I role reserves one tile. `10 + I-H` protects ten tail tiles and a separate head marker. `34 incl I-T` counts its marker within the 34. A dash or 0 means none in a setup field. Post-win numbers count flips at H or T, limited to drawable tiles. Opening `chain` finishes one seat’s replacements before moving on. `pass` defers replacement flowers to the next circuit.

**Play.** C allows next-seat 吃, N forbids it. R permits discard, added-kong robbery and self-draw. X permits only self-draw and added-kong robbery. S permits only self-draw. A = four sets and pair. Q adds closed 七对 (a natural quad can count twice). JP and HK use their named shape tables. The floor follows the shape. `end` settles the first winning event, `retire3` skips winners until three or exhaustion, `repeat` retains them with a win area until exhaustion. All rows inherit the 600 金豆 practice table. The rate is exact 金豆 per native point.

**Identity and randomness.** The trusted Rust engine enumerates the resolved physical copies in stable inventory order, shuffles once by Fisher–Yates using the versioned seeded `DeterministicRng`, then rolls each die in listed order with uniform faces 1–6 from that hand’s stream. Store generator version, seed, stream tag, shuffled order, dice vectors, starting dealer, derived break and cursors in full history. Use independent bot streams. A replay checks the recorded wall and events, including protected slots, flower passes, declarations, post-win flips and replacement causes. A branch never reshuffles. A supplied fixture wall or dice vector bypasses the corresponding randomization. No seed, hidden marker, future face or private exchange enters another seat’s input.

**Break and deal.** East deals first. Index the clockwise ring E–N–W–S or E–W–S, counting stacks right to left from each wall owner’s perspective. Skip whole stacks, continuing around corners even if the sum exceeds that side. With dealer index d and n seats in turn order the breaking side is `(d + first_sum - 1) mod n`. First draw is the upper tile of the next stack. Example for two throws of 4+3 and 6+6 on 18 stacks per side, skip 19 from West to start at South’s second stack. At four seats deal three circuits of four per seat. Of the next five tiles East receives 1 and 5, then South, West and North receive 2, 3 and 4. With three seats use 1 and 4 for East, 2 and 3 for South and West. For 16-tile hands use four circuits of four followed by one extra to East. Run opening steps left to right after this deal and before East’s first discard. Botzone has its own deal.

**Wall boundaries.** A fixed reserve is removed from the drawable tail before play. T takes the last unreserved tile first (lower then upper in a complete stack). I-H or I-T removes the first or last available tile after dealing, once, unless the row specifies a different timing. Nanchang turns over a slot inside its reserve. All access skips protected slots. Marker faces are public except 宝. Draws, replacements and flips consume distinct physical copies. No flip occurs on a draw. Multiple winners share a single flip batch unless stated. Never borrow from another deal. Reject a 杠 with no replacement. After the last drawable tile resolve immediate wins, then any required discard and its wins only. If a mandatory bonus cannot be replaced, allow an immediate bonus win, else expose it and end the hand. MCR permits a discard instead. The final replacement can itself win.

**Opening and play.** F8, F20, F36, F16, animals, faces and 大花 are mandatory replacement groups except for MCR’s discard option. Ordinary scored tiles (中 in 红中王, red fives, held 北) stay playable. Expose bonuses in acquisition order from East around the table. The word `deal` in an opening column means no additional action after the normal deal. In a pass each seat replaces all flowers it held at the start of that pass. Chain replacements immediately in normal play. Bonus tiles leave the hand and cannot be claimed unless specified. After opening, turns advance counterclockwise. Process simultaneous wins before 碰/明杠 before 吃, breaking ties by turn order. Accept all legal winners together except MCR, Botzone, JP and HK, which use the nearest winner. Only 加杠 can be robbed, and only under R or X. Winning on it counts as ron against the promoter unless overridden. No separate 杠 money, pass lock, declaration, optional shape, indicator, post-win flip, dead wall or bonus beyond listed terms. For ready declarations choose the discard atomically, test a legal wait, announce publicly on success and lock future turns to win or discard the new draw. Keep tiles private, charge zero and forbid further calls or 杠 unless overridden.

**Scoring.** Use a disjoint best legal decomposition, including the winning tile in its actual role. Natural sequences are three consecutive ranks of one suit. A declared 杠 uses one set slot. Wildcards can fill concealed sets or pairs within their listed domain, never a bonus, indicator or declared meld except explicit Fly calls. No more substitutions than physical wildcards. A discarded wild loses substitution power except in the Vietnamese rule. A dedicated joker with no natural face then cannot be claimed. Next/previous wraps within suit 1–9, 东南西北 or 中发白 unless specified. An ordinary ron transfers one listed share from the discarder. Self-draw collects one share from each other active player. Unpriced shares are 1 native point. Additive awards increase each applicable share before multipliers. Reference cases have no incidental awards, hits or other events. Practice fines are already in 金豆 and never converted twice.

**End and restart.** Settle after the last claim window. An unlisted draw adjustment is zero. Side payments stand. Rotate the deal to the next starting seat for the next hand unless a profile says otherwise. Repeated wins use the [win area procedure](#what-happens-after-胡), with independent records and a single copy per shared winning tile. No further action from a retired winner. All presets use the [practice rulings](#required-steps-and-violations) for 错碰, 诈胡 and 漏打, including retired payees. A wrong-suit discard during 定缺 is impossible. An attempted false supported 胡 is punishable.

The tables give the physical setup, eligibility, continuation and exact rate. The paragraphs immediately below each table define its exceptions. A listed reference gain already sums every payer.

### 国标, Hong Kong and Taiwan

| Preset ID and edition | Set · seats · hand | Stacks · dice · replacement | Reserve · opening · bonuses | Wildcards · declarations · flips | Win · continuation | Reference · native gain · rate |
| --- | --- | --- | --- | --- | --- | --- |
| `mcr-144` 国标 MCR | 144 · 4 · 13/14 | 18/18/18/18 · 2x2d6 · T | 0 · chain · F8 optional discard | - · - · 0 | C R MCR 8 before F · end | 8点 ron 16+8+8 · 32 · 100/32 |
| `mcr-botzone-136` Botzone 国标 | 136 · 4 · 13/14 | 17/17/17/17 · 0 · B | 0 · segments · - | - · - · 0 | C R MCR 8 · end | 8点 ron 16+8+8 · 32 · 100/32 |
| `hong-kong-qingzhang` 香港清章 | 144 · 4 · 13/14 | 18/18/18/18 · 3d6 · T | 0 · pass · F8 正花 +1, set +2 | - · 花糊 · 0 | C R HK 3番 · end | 3番 ron 2×8 · 16 · 100/16 |
| `taiwan-16` 台湾十六张 | 144 · 4 · 16/17 | 18/18/18/18 · 3d6 · T | 16 · pass · F8 正花 +1, set +2 | - · 七搶一 · 0 | C R 5+pair 0台 · end | 0台 ron · 30 · 100/30 |

**MCR.** Apply the [2021 competition rules, §§3.5–3.9 and fan appendix](https://mahjongclublausanne.ch/wp-content/uploads/2024/03/Greenbook2021_Chinese-EN.pdf#page=8) for the two throws, opening chain and complete 81-pattern catalog, including special shapes, exclusion, non-duplication and highest valid total. Count 8 qualifying points before adding one per exposed flower. A player may decline replacement and discard an unreplaced flower on their discard turn. It gives no credit and cannot be claimed. Replacement 胡 is 自摸, with 杠上开花 only on the immediate 杠 replacement. At final value v a discarder pays 8+v and each bystander pays 8. On self-draw each pays 8+v. An 8-point 无番和 on a discard with no flower gives 16+8+8 = 32. A flower cannot rescue 7. Rotate dealer even after a win or draw.

**Botzone.** Use the same floor and payer formula with no flowers, flower decisions or pattern 81 awards. The [Botzone fixture protocol](https://huggingface.co/datasets/Dannibal/mcr-final2026-testset#wall--deal--draw-convention-reproduce-this-or-nothing-matches) uses four private 34-tile segments. The 17 stacks per seat describe storage only. No dice, shared walk or common tail. Seat s takes indices `34*s+33` down through `34*s+21` inclusive. Seat 0 draws index 20 first. Each ordinary or 杠 draw decrements only its owner’s cursor. Stop when the next drawing seat has no tiles, even if other segments remain. Check the owner’s segment before authorizing a 杠. Use the supplied wall and prevalent wind for imports. Generate practice segments by slicing the single seeded permutation in seat order. Never mix 136-tile fixtures with 144-tile MCR results.

**香港清章.** Follow the [HKMA opening][hk-deal] and [flower, hand and score tables][hk-flowers]. Use three dice, the opening pass and a 3番 floor. Number seasons 春夏秋冬 and plants 梅兰菊竹 by seat E/S/W/N. Each 正花 gives 1, each full series 2 more, no flowers 1. Offer 花糊 before replacing flower seven (3番 self-draw with no extra self-draw 番) or eight (practice 10番). Replacement waives that opportunity. A nondealer dealt seven must replace and may declare instead of taking their first draw if they have made no call. For 3 through 10番 use shares 8, 16, 24, 32, 48, 64, 96, 128, capping higher hands at 128 here. Ron costs the supplier two shares. Self-draw costs each opponent one. Robbing adds 1番 and costs the promoter three shares. Use a compulsory final draw in practice.

**台湾十六张.** Use the [Hé Fēn edition](https://www.hefenmahjong.com/zh-hant/rules/taiwanese) for five sets, pair, 台 and 0台 eligibility. Select 底30, 10 per 台, 16 protected tail tiles, no streak extras in the reference. One share is `30 + 10 × 台`. Add 1台 on a dealer transfer plus two per consecutive repeat. Dealer retains on win or draw. Use the HK seat flower numbering and full-set award. Eight flowers win immediately for 8台 self-draw. A seat holding seven may claim the eighth exposed by another for 8台 paid by that seat. One 0台 win between nondealers is worth 30.

### Riichi

| Preset ID and edition | Set · seats · hand | Stacks · dice · replacement | Reserve · opening · bonuses | Wildcards · declarations · flips | Win · continuation | Reference · native gain · rate |
| --- | --- | --- | --- | --- | --- | --- |
| `riichi-wrc-2025` 日本四人立直 WRC 2025 | 136 · 4 · 13/14 | 17/17/17/17 · 2d6 · K | 14 D · Dora · - | - · 立直 · 0 | C R JP 1役 · end | nondealer ron 1/30 · 1000 · 100/1000 |
| `riichi-red-five` 日本四人立直 Red-Five | 136r · 4 · 13/14 | 17/17/17/17 · 2d6 · K | 14 D · Dora · 赤5m/5p/5s | - · 立直 · 0 | C R JP 1役 · end | nondealer ron 1/30 · 1000 · 100/1000 |
| `sanma-nuki` 日本三人麻雀 抜きドラ | 108j · 3 · 13/14 | 18/18/18 · 2d6 · K | 14 D · Dora · extracted 北 +1 | - · 立直,拔北 · 0 | N R JP 1役 · end | nondealer tsumo 300+500 · 800 · 100/800 |
| `sanma-kita` 日本三人麻雀 在手北 | 108j · 3 · 13/14 | 18/18/18 · 2d6 · K | 14 D · Dora · held 北 +1 | - · 立直 · 0 | N R JP 1役 · end | nondealer tsumo 300+500 · 800 · 100/800 |

**WRC 2025.** Apply the [WRC rulebook, §§7–9, 11 and scoring tables](https://www.worldriichi.org/s/WRC-Rules-2025-42fx.pdf) with the [official clarification of §8.4](https://static1.squarespace.com/static/634a7884c297a25f06589b79/t/68608cb45ad3cd32af7f7de5/1751157940958/WRC_2025_Rules_Clarification.pdf). WRC has no red copies. Red-Five inherits every procedure except one red 5m, 5p and 5s replacing ordinary copies. Each scores one additional han even when already dora. Match by base face and retain copy identity for choices, history and scoring.

- Count reserved stacks from the break back into the tail. Take 岭上 from the first two stacks, upper then lower of each, R1 through R4. Stack 3 top is the initial indicator, stacks 4–7 tops are K1–K4. Each has an ura partner directly below. Expose the first indicator at setup. A successful 杠 takes the next R, reveals the next K before discarding and moves the last live tile into the dead wall (lower first) to preserve 14. Four 杠 do not abort play. Forbid a fifth and any 杠 without a live tile. A robbed 加杠 does none of these things. Concealed 杠 cannot be robbed even for 国士无双. Reveal all and only the ura partners of active indicators on an accepted 立直 winner. Dora use the successor in suit, winds or 白发中 order. Count every matching copy per indicator.
- Shapes are A, closed seven distinct pairs or thirteen orphans. Require at least one yaku before dora. Use WRC open/closed yaku, exclusions, fu and liability tables, including open tanyao, ippatsu, closed pinfu, 25 fu 七対子, 20 fu pinfu tsumo, 2 fu double-wind pair, and upward rounding of other fu to tens. Rinshan and last-live-draw yaku exclude each other. No immediate same-tile or opposite-end swap after calls. Use simultaneous practice windows and nearest ron.
- Any current shape wait in own discards causes 振听 on all ron waits. Passing a shape-completing discard or robbery, even without yaku, blocks all ron until own next draw or call, permanently for the hand after 立直. Recompute own-discard restriction after hand changes. Self-draw remains possible.
- Declare 立直 on a closed tenpai discard even in 振听, below 1,000 points or on the last draw. Move 1,000 to the pool. Ron on that discard voids and refunds it before paying prior deposits. A group call accepts it. After acceptance allow only win, discard of the new draw or 暗杠 using that draw when the old triplet is forced in every interpretation and waits are unchanged. The next winner takes the pool, draws carry it and unclaimed match-end deposits stay in the pool.
- For 1–4 han use `base = min(2000, fu × 2^(han+2))`, promoting 1920 to 2000. At 5 / 6–7 / 8–10 / 11–12 / 13+ use 2000 / 3000 / 4000 / 6000 / 8000. Actual yakuman replace ordinary scoring at 8000 each. Round each payer up to hundreds. Ron pays 4× base (dealer winner 6×). On tsumo dealer pays 2×, others 1×, or everyone 2× if dealer wins. A nondealer 1 han 30 fu ron rounds 960 to 1,000. Add 300 per honba on ron or 100 per opponent on tsumo. Exhaustive draw splits 3,000 from noten to tenpai if both groups exist. No abortive draws. Dealer repeats on win or tenpai draw. Increment honba after dealer win or draw and clear on nondealer win.

**Three seats.** Remove 2–8万, wrap 1万 ↔ 9万 for dora, omit 吃 and the absent payer (tsumo loss). A nondealer 1 han 30 fu self-draw therefore collects 500+300. Use 2,000 for a mixed draw and 200 per honba on ron. These two provisional profiles isolate [held 北](https://www.maru-jan.com/guide/table/game_3ma_rule.html) from [optional 抜きドラ](https://mahjongcollege.com/rules/4672/). Held mode grants 1 bonus han per 北 in the winning hand. In extraction mode 北 may instead stay as an ordinary wind, or be publicly removed for 1 bonus han on the owner’s opening or drawn turn, after 立直 only for a newly drawn 北. Extraction keeps the hand closed, breaks ippatsu, uses the next R and shifts one live tile without a K reveal or rinshan yaku. No robbery. Require both free R and live tile. 杠 and extractions share four R slots. Neither 北 mode supplies a yaku.

### Sichuan practice settlement

| Preset ID and edition | Set · seats · hand | Stacks · dice · replacement | Reserve · opening · bonuses | Wildcards · declarations · flips | Win · continuation | Reference · native gain · rate |
| --- | --- | --- | --- | --- | --- | --- |
| `sichuan-xuezhan` 四川血战到底 | 108 · 4 · 13/14 | 14/13/14/13 · 2d6 min · H | 0 · 换三张→定缺 · - | - · - · 0 | N R Q clear 缺 0番 · retire3 | 平胡 ron · 1 · 100/1 |
| `sichuan-xueliu` 四川血流成河 | 108 · 4 · 13/14 | 14/13/14/13 · 2d6 min · H | 0 · 换三张→定缺 · - | - · - · 0 | N R Q clear 缺 0番 · repeat | 平胡 ron · 1 · 100/1 |
| `sichuan-hongzhong` 四川红中麻将 | 112 · 4 · 13/14 | 14/14/14/14 · 2d6 min · H | 0 · 换三张→定缺 · - | 中→suited except 缺 · - · 0 | N R Q clear 缺 0番 · retire3 | soft 平胡 ron · 1 · 100/1 |

Use the [SBR dice and missing-suit procedure](https://www.sanbaiman.com/old_blogs/tools/rules/MIL-SBR.pdf#page=11), [published practice values](https://mahjchina.com/zh-cn/games/sichuan/) and the following **provisional baseline**. The [family confirmation list](#四川麻将-example) remains separate.

1. After the deal choose exactly three concealed numbered tiles in a single suit per seat. No 中. Freeze all choices, move them simultaneously to the next seat in turn order (E→S→W→N→E), reveal faces only to sender and receiver. All four then privately choose any one suit, even an absent suit. Reveal all four choices together. Whenever holding that suit, discard from it first. Never 碰, 杠 or win with the declared suit. Other suits can be called. No exception for too few turns. No 吃. 换三张 is on here. The off option skips directly to 定缺 and leaves the break unchanged.
2. Passing a legal win blocks ron until the next own draw or a strictly greater total win offer. A passed 碰 blocks the same face until the next own draw. Accept all simultaneous 胡. In 血战 retire every winner before taking any next action. Resume with the next active seat after the drawer or supplier. In 血流 follow the [repeat procedure](#what-happens-after-胡). Never stop at the third winner there. The first winner deals next (nearest in turn order for ties). Retain the dealer if nobody won.
3. Take the highest matching base among 平胡 1, 碰碰胡 2, 清一色 / 七对 / 金钩钓 4, 清碰 / 清七对 / 清金钩钓 / 天胡 / 地胡 8. 金钩钓 has four declared triplets or quads and a pair. 天胡 is dealer’s completed deal, 地胡 a nondealer’s first self-draw before any call or 杠. Double once per natural four-of-a-kind including a 杠 or a 龙七对 quad, then cap at 8. In [四川红中](https://doublewin.me/guides/mahjong-hz) double for zero 中 (杀鬼) before that cap. 中 fills only a nonmissing suit. Never call or exchange it. Practice keeps the normal win requirement even with four 中. The soft reference uses one 中 and no other bonus.
4. For capped base B, ordinary ron pays B. Double B for 抢加杠胡 or 杠上炮 on the first discard after the last completed 杠. Multiply by four for 杠上花 on its immediate replacement. Independently double for 海底 on the last draw or its discard. After multipliers add 1 per self-draw share (自摸加底). For a direct 明杠 flower win the tile supplier alone pays **one** adjusted share. All other self-draws collect one from each active opponent. No further event cap. A robbed promotion leaves the 碰, never earns a 杠 fee and never counts as a preceding 杠上炮 here.
5. Book direct 明杠 2 from the supplier, 暗杠 2 each from other active seats, 加杠 1 each. On 杠上炮, 呼叫转移 moves the latest linked 杠 receipts from the declarer to all winning claimants equally, preserving original debits. Earlier consecutive 杠 stand. Example for 3 received and two winners, debit 3 and credit each 3/2. The mutually exclusive cancellation option instead reverses that 杠 to each original payer. Mark that record disposed in either case. An unrelated later discard cannot trigger either. Use cancellation and the [SBR event table](#win-circumstances-and-杠-payments) for an SBR comparison, without attributing the transfer choice to SBR.
6. Resolve the final win batch before testing both stop reasons. At the third distinct 血战 winner **or** wall exhaustion flag each nonwinner still holding its declared suit. Each such 花猪 pays 8 to each other non-花猪 seat, including winners, once even if both triggers coincide. No payment merely for last place. With tiles left stop here. At exhaustion classify never-winners only in both modes. A seat is ready if some hypothetical legal ron completes its current hand, ignoring temporary pass locks and exhausted public copies but never allowing a fifth own physical copy. Price the best such capped B without draw, 杠 or last-tile events. Each cleared unready seat pays that B separately to each ready never-winner. No 查叫 for 花猪, prior winners, all-ready or all-unready groups.
7. Finally 退杠 reverses each still-owned 杠 receipt of an unready never-winner (including 花猪) to its actual original payers, even retired ones. Refunds can combine with 花猪 or 查叫. Never refund a transferred, cancelled or robbed 杠. In 血流 exclude all previous winners from these three debtor checks even if their later hands change. They remain eligible to pay ordinary wins and receive 花猪. Commit each reason once. Undo restores the whole claim batch, win area, active roster and disposition of every 杠.

### Guangdong, Hubei and Hunan

| Preset ID and edition | Set · seats · hand | Stacks · dice · replacement | Reserve · opening · bonuses | Wildcards · declarations · flips | Win · continuation | Reference · native gain · rate |
| --- | --- | --- | --- | --- | --- | --- |
| `guangdong-jipinghu` 广东鸡平胡 | 136 · 4 · 13/14 | 17/17/17/17 · 2d6 · T | 0 · deal · - | - · - · 0 | C R A+十三幺 鸡胡 0番 · end | 鸡胡 ron · 1 · 100/1 |
| `guangdong-tuidaohu` 广东推倒胡 | 136 · 4 · 13/14 | 17/17/17/17 · 2d6 · T | 0 · deal · - | - · - · 0 | N X Q+十三幺 0番 · end | 小胡 self 3×P, P=1 · 3 · 100/3 |
| `guangdong-100` 广东100张 | 100 · 4 · 13/14 | 13/12/13/12 · 2d6 · T | 0 · deal · - | 白→any · - · 马4H | N X Q 0番 · end | self 3×1 · 3 · 100/3 |
| `guangdong-huizhou` 广东惠州麻将 | 144 · 4 · 13/14 | 18/18/18/18 · 2d6 · T | 0 · chain · F8 +1 each payer | - · - · 马6T | N X Q 0番 · end | 鸡胡 self 3×1 · 3 · 100/3 |
| `guangdong-hongzhong-wang` 广东红中王 | 136 · 4 · 13/14 | 17/17/17/17 · 2d6 · T | 0 · deal · 中 +1番 each | 中→any · - · 0 | N X Q 0番 · end | self 3×1 · 3 · 100/3 |
| `wuhan-kaikoufan` 武汉开口翻 | 136 · 4 · 13/14 | 17/17/17/17 · 2d6 · T | 10 + I-H · flip · 中, 赖 special 杠 | next→赖 · - · 0 | C R A open 1翻 · end | open soft ron · 2 · 100/2 |
| `wuhan-qipi-silai` 武汉七皮四赖 | 136 · 4 · 13/14 | 17/17/17/17 · 2d6 · T | 10 + I-H · flip · 皮, 中 special 杠 | next→赖 · - · 0 | C R A open 1翻 · end | open soft ron · 2 · 100/2 |
| `wuhan-hongzhong-gang` 武汉红中杠 | 136 · 4 · 13/14 | 17/17/17/17 · 2d6 · T | 10 · deal · 中 special 杠 | - · - · 0 | C R A open 1翻 · end | open ron · 2 · 100/2 |
| `wuhan-hongzhong-facai-gang` 武汉红中发财杠 | 136 · 4 · 13/14 | 17/17/17/17 · 2d6 · T | 10 · deal · 中, 发 special 杠 | - · - · 0 | C R A open 1翻 · end | open ron · 2 · 100/2 |
| `hubei-kawuxing` 湖北卡五星 襄阳 | 84k · 3 · 13/14 | 14/14/14 · 2d6 · T | 0 · deal · - | - · 亮倒 · 0 | N R Q self ≥×1, ron ≥×2 · end | self 2×1 · 2 · 100/2 |
| `kawuxing-xiaogan` 孝感卡五星 | 84k · 3 · 13/14 | 14/14/14 · 2d6 · T | 0 · deal · - | - · 亮倒 · 0 | N R Q self ≥×1, ron ≥×2 · end | self 2×1 · 2 · 100/2 |
| `kawuxing-suizhou` 随州卡五星 | 84k · 3 · 13/14 | 14/14/14 · 2d6 · T | 0 · deal · - | - · 亮倒 · 0 | N R Q self ≥×1, ron ≥×2 · end | self 2×1 · 2 · 100/2 |
| `kawuxing-shiyan` 十堰卡五星 | 84k · 3 · 13/14 | 14/14/14 · 2d6 · T | 0 · deal · - | - · 亮倒 · 0 | N R Q self ≥×1, ron ≥×2 · end | self 2×1 · 2 · 100/2 |
| `kawuxing-yicheng` 宜城卡五星 | 84k · 3 · 13/14 | 14/14/14 · 2d6 · T | 0 · deal · - | - · 亮倒 · 0 | N R Q self ≥×1, ron ≥×2 · end | self 2×1 · 2 · 100/2 |
| `changsha` 长沙麻将 | 108 · 4 · 13/14 | 14/13/14/13 · 2d6 · T | 0 · 起手胡 · - | - · 起手胡 · 鸟2H | C R Q 小胡 258 pair · end | 小胡 ron · 1 · 100/1 |
| `hunan-hongzhong` 湖南红中麻将 | 112 · 4 · 13/14 | 14/14/14/14 · 2d6 · T | 0 · check 四中 · - | 中→suited · - · 鸟2T | N X Q 0番 · end | self 3×2 · 6 · 100/6 |
| `hunan-zhuanzhuan` 湖南转转麻将 | 108 · 4 · 13/14 | 14/13/14/13 · 2d6 · T | 0 · deal · - | - · - · 鸟2T | N R Q 0番 · end | ron · 1 · 100/1 |

**鸡平胡.** Use the [three-fan small-hand example](https://mahjong-manual.readthedocs.io/zh-cn/latest/variants/south.html). Chicken hand qualifies at 0番 for one share of 1. Start with the best of chicken 0, all runs 1, all triplets or one suit with honors 2. Add 1 each for self-draw, seat wind triplet, round wind triplet and each dragon triplet. Cap ordinary fan at 3 and pay `2^fan`. Set last-draw, direct replacement and robbery wins to at least 3. Replace this table with fixed 4番 for pure suit or mixed flush all triplets, 5 for pure all triplets, small dragons or small winds, 6 for big dragons, big winds, all honors, nine gates or thirteen orphans. Keep the highest fixed price without additions. On 漏胡 block the passed face only until the player draws, 吃, 碰 or 杠. A different wait can still win. No separate 杠 money.

**推倒胡 and Guangdong options.** In [JJ 推倒胡](https://www.jj.cn/news/320/20111025103000019369.shtml) use P = 1 per ordinary share, so the practice gain is 3×P. Double once for any listed 大胡 (天胡, pure suit, all honors, 七对, four concealed triplets, four quads, big dragons, big/small winds or thirteen orphans). A robbed promoter or the supplier of a direct 杠 leading immediately to 胡 pays all three shares. Confirmed direct/added/concealed 杠 receive 3 from supplier / 1 each / 2 each respectively. Optional dealer horse disabled. The other three Guangdong rows use their own shares of 1, no 大胡 table, with the robbed promoter paying all three. 红中王 applies one doubling per physical 中 in the win, including substitutions. Only the holding bonus is documented in the [listing](https://www.taptap.io/tw/app/75296). Its wildcard role and values are practice choices.

- For 马, map numbered ranks from dealer = 1 around turn order. Map 东南西北中发白 to 1–7, 春夏秋冬 and 梅兰竹菊 in listed order to 1–4 (春/梅=1, 夏/兰=2, 秋/竹=3, 冬/菊=4). A hit maps to the winner, multiplier = 1 + hits. [100张](https://wap.gamersky.com/news/Content-1519071.html) flips four from the head. 白 can be discarded but cannot form a called set. Four held 白 double a legal win before 马.
- [惠州](https://www.jxmj.com/a/a413.html) flips six from the tail. Add 1 per exposed winner flower from each opponent even on 鸡胡. Use the 推倒胡 杠 fees as separate entries. Multiply each hand, flower and 杠 entry by the horse multiplier after computing them. Nearest winner only for simultaneous robberies here. If no win retain 杠 fees at ×1.

**Wuhan.** The [开口 example](https://www.gameabc.com/news/201707/4178.html) and [皮/赖 description](https://majiangduiduipeng.com/d/20) vary by room. Use these practice terms for four independent configurations.

- Require ordinary 吃, 碰 or exposed 杠 at least once. No closed win. Small hands require a suited 2/5/8 pair and at most one 赖. All triplets or pure suit waive both restrictions and double once. Opening earns 1翻 exactly once. Add 1 per completed ordinary exposed or single-tile special 杠, 2 per concealed or single 赖杠 instead. In wildcard rooms add 1 for no substitution. Each share is `2^翻` times the big-hand factor. No other threshold.
- For I-H reveal the next head tile after the deal. Use successor rank, or the cycle 东南西北中发白 skipping 中 as a 赖 target. In 七皮四赖 the three other copies of the marker and four of its predecessor are 皮. Treat 中 as a special tile too, counting a physical overlap once. For an honor marker take the first predecessor other than 中 and the chosen 赖 face. In 开口翻 only 中 is forced and a held 赖 may optionally be extracted for 赖杠. In 红中杠 or 红中发财杠 use only the named dragon(s), with no indicator or 赖.
- On the owner’s drawn or opening turn extract each forced special tile publicly, then draw one live-tail replacement per tile, repeating on new specials. They occupy no set, cannot 开口, cannot be robbed, and cannot stay in a win. No fee before completion. With four drawable tiles left use one head draw per seat in turn, only self-draw allowed, no discard or 杠. A special then consumes the draw without winning. The ten-tile tail reserve stays untouched, separate from any opening marker.

**卡五星.** Use [these city examples](https://mahjong-manual.readthedocs.io/zh-cn/latest/variants/hubei.html) as practice switches. From ×1, multiply by 2 each for 46 completed by a 5 in that suit, all triplets, 亮倒, robbery and direct replacement. Pure suit ×4, 七对 ×4 doubled per natural quad. Cap the product at the listed city limit before checking ron ≥2. A plain self-draw gets one from each opponent. No chi. A passed win bars equal or lower ron until own draw. 亮倒 is optional with a ready discard. Expose all remaining tiles and waits to both opponents. Lock to winning or discarding the draw, allowing only a concealed 杠 preserving the exact waits. A pair of fives never earns 卡五. Direct 杠 gets 2 from supplier, added/concealed get 1/2 each.

- 襄阳 caps at 16. On a draw the first 亮倒 pays both opponents 1. 宜城 uses cap 16 and no draw payment. The [city listing](https://apps.apple.com/cn/app/id1147496306) establishes the name only. 宜城 terms are a provisional baseline.
- 孝感 caps at 16, permits a new 亮倒 only with ≥13 drawable tiles, and adds 1 per concealed triplet and per 杠 after capping the win. 随州 and 十堰 cap at 8. In 随州 an unready, unexposed player must avoid every exposed wait if a safe discard exists.
- At exhaustion in these latter three profiles, unready seats pay each ready seat its highest capped shape multiplier on a hypothetical draw, excluding events and 数坎. Use a flat 1 instead for 随州. Skip payments with no debtor or recipient. No additional first-reveal fee.

**长沙.** Follow the [opening and bird example](https://hi8.com/g/changshamajiang). Before the first discard simultaneously offer public 起手胡 once per type for 四喜 (quad), 板板胡 (no 2/5/8), 缺一色 (absent suit), 六六顺 (two distinct triplets). Reveal evidence and collect 1 each per type, plus 1 on each dealer-involved transfer. Continue with no opening birds. Ordinary 小胡 requires a 2/5/8 pair, pays 1. 大胡 pays 6 per matching all-triplets, all 2/5/8, pure suit or 七对, waiving the pair test. Add 1 on dealer transfers. A normal 杠 draws one from the tail. A player left ready by 杠 may instead expose two tail candidates if available. First offer the actor a self-win on either, then opponents a ron on either, one award per winner. Add one 大胡 for this event, still require a valid shape. If nobody wins, leave both public and out of play, pass to the next seat and lock the actor to drawn discards or win. At a win flip two from the head, mapping ranks as 马. Each hit on either endpoint doubles that transfer, twice for two hits.

**Other Hunan profiles.** [红中](https://casualchinesemahjong.com/rules/hunan-hongzhong.pdf) and [转转](https://casualchinesemahjong.com/rules/hunan-zhuanzhuan.pdf) bar 碰 with ≤4 left and all 杠 with ≤1. A passed 碰 locks that face until own draw. In 转转 a passed win blocks all ron until own draw, 碰 or 杠. The two tail birds score one hit per 1, 5, 9 or 中. Self-draw gets 2 + hits each. 转转 ron or robbery gets 1 + hits from the supplier. 红中 robbery gets 3 × (2 + hits) from the promoter. Four 中 held on deal or draw wins immediately as self-draw. Added and concealed 杠 pay 1 and 2 each respectively, direct 杠 pays 3 from the supplier in 红中 or 1 in 转转.

### Other regional and Asian profiles

| Preset ID and edition | Set · seats · hand | Stacks · dice · replacement | Reserve · opening · bonuses | Wildcards · declarations · flips | Win · continuation | Reference · native gain · rate |
| --- | --- | --- | --- | --- | --- | --- |
| `dazhong-jj` 大众麻将 JJ | 108 · 4 · 13/14 | 14/13/14/13 · 2d6 · T | 0 · deal · - | - · 报听 · 中牌5..20T | C R Q 6番 · end | basic ron · 6 · 100/6 |
| `jilin` 吉林麻将 | 136 · 4 · 13/14 | 17/17/17/17 · 2d6 · T | 0 · deal · - | - · - · 0 | C R A 三色/一色 + 幺九 + 平安 0番 · end | two-sided ron · 1 · 100/1 |
| `shanghai-qiaoma` 上海敲麻 | 144 · 4 · 13/14 | 18/18/18/18 · 2d6 · T | 0 · chain · F20 +1 | - · 敲 · 0 | C R A 敲 0花 · end | 敲 ron · 1 · 100/1 |
| `shanghai-baida` 上海百搭 | 144 · 4 · 13/14 | 18/18/18/18 · 2d6 · T | I-T · flip→chain · F20 +1 | next or 东 · - · 0 | C S A 0花 · end | self 3×1 · 3 · 100/3 |
| `shanghai-qinghunpeng` 上海清混碰 | 144 · 4 · 13/14 | 18/18/18/18 · 2d6 · T | 0 · chain · F20 +1 | - · - · 0 | C R A 清/混/碰 ≥1 type · end | all triplets ron · 1 · 100/1 |
| `guiyang-shangji` 贵阳捉鸡 上鸡 | 108 · 4 · 13/14 | 14/13/14/13 · 2d6 · T | 0 · deal · - | - · - · 鸡1H | N R Q 0番 · end | ron · 1 · 100/1 |
| `guiyang-shangxiaji` 贵阳捉鸡 上下鸡 | 108 · 4 · 13/14 | 14/13/14/13 · 2d6 · T | 0 · deal · - | - · - · 鸡1H | N R Q 0番 · end | ron · 1 · 100/1 |
| `hangzhou-white` 杭州麻将 固定财神 | 136 · 4 · 13/14 | 17/17/17/17 · 2d6 · T | 0 · deal · - | 白→any · - · 0 | C S Q 0番 · end | nondealer self 2+1+1 · 4 · 100/4 |
| `hangzhou-flip` 杭州麻将 翻财神 | 136 · 4 · 13/14 | 17/17/17/17 · 2d6+1d6 · T | I-stack · roll→flip · - | face→财神 · - · 0 | C S Q 0番 · end | nondealer self 2+1+1 · 4 · 100/4 |
| `shenyang` 沈阳麻将 | 136 · 4 · 13/14 | 17/17/17/17 · 2d6 · T | 0 · deal · - | - · 听 · 0 | C R A 开门+幺九+三色+刻/箭对 0番 · end | open ron · 1 · 100/1 |
| `nanjing` 南京麻将 | 144 · 4 · 13/14 | 18/18/18/18 · 2d6 · T | 0 · chain · F20 hard, 花杠 | - · - · 0 | N R Q closed or 4硬花 or 大胡 · end | open 4硬花 ron · 18 · 100/18 |
| `nanchang` 南昌麻将 | 136 · 4 · 13/14 | 17/17/17/17 · 2x2d6 · T | 34 incl I-T · flip · - | face 正精, next 副精 · - · 0 | C R Q+字顺/十三烂 0精 · end | ron 2+1+1 · 4 · 100/4 |
| `fuzhou` 福州麻将 | 144 · 4 · 16/17 | 18/18/18/18 · 2d6 · T | I-T · chain→flip · F36 +1 | face→金 suited · 抢金 · 0 | C R 5+pair 0花 · end | ron 3×3 · 9 · 100/9 |
| `ningbo-three` 宁波三百搭 | 144 · 4 · 13/14 | 18/18/18/18 · 2d6 · T | I-T · flip→pass · F8 +1 | face→wild · - · 0 | C R Q 0台 · end | ron · 1 · 100/1 |
| `ningbo-seven` 宁波七百搭 | 144 · 4 · 13/14 | 18/18/18/18 · 2d6 · T | I-T · flip→pass · F8 +1 | face+next→wild · - · 0 | C R Q 0台 · end | ron · 1 · 100/1 |
| `ningbo-xueliu-seven` 宁波血流七百搭 | 144 · 4 · 13/14 | 18/18/18/18 · 2d6 · T | I-T · flip→pass · F8 +1 | face+next→wild · - · 0 | C R Q 0台 · repeat | ron · 1 · 100/1 |
| `harbin` 哈尔滨麻将 | 112 · 4 · 13/14 | 14/14/14/14 · 2d6 · T | I-private-T · reserve 宝 · - | - · 听,吃听,碰听 · 0 | C R A open+听 0番 · end | declared ron · 1 · 100/1 |
| `singapore` Singapore Mahjong | 148 · 4 · 13/14 | 19/18/19/18 · 3d6 · T | 15 · pass · F8 + four animals | - · - · 0 | C R A ≥1台 · end | 1台 ron · 2 · 100/2 |
| `malaysia-3p` Malaysian 3-player Mahjong | 84m · 3 · 13/14 | 14/14/14 · 2d6 · T | 0 · pass · F8 + faces4 + animals4 | Fly ×4 · - · 0 | C R Q ≥5 fan · end | 5 fan ron 200+100 · 300 · 100/300 |
| `vietnam-160` Vietnamese Mahjong | 160 · 4 · 13/14 | 20/20/20/20 · 2d6 · T | 0 · chain · F16 + 大花 | 8 slots, 7 wild · expose joker · 0 | C R A 0 phán · end | ron 2+1+1 · 4 · 100/4 |

**大众麻将.** [JJ](https://www.jj.cn/news/320/20111024134600019345.shtml) restricts the benefit of 吃. If the immediate discard is another copy of the claimed face, accept it and reverse the 吃 credit and two flip credits. This is a free reversal, never 错碰. Charge the supplier 1/2/3 for 吃/碰/直杠. For added 杠, concealed 杠 or 报听 charge each other seat 1/2/1. Add 2/4/6/2/6/2 to the caller’s flip count for these six actions in that order. Use the best of 6 basic, 8 all triplets, 12 pure suit or 七对. A sole winner turns up `min(20, 5 + credits, remaining)` tail tiles. Each flip adds 1 per matching physical copy in the completed hand, including melds. Multiple winners skip flips.

**吉林.** Require one or three numbered suits, at least one terminal or honor and a triplet, 杠 or honor pair. The [cited room](https://casualchinesemahjong.com/rules/jilin.pdf#page=4) labels waits. To exercise scoring, practice gives +2 to a middle-gap 夹胡 and +1 to an edge 边胡 (12+3 or 89+7). Score only the actual winning tile’s role, best legal interpretation once. A two-sided win or pair wait stays at 1. No 宝 in this profile.

**上海.** Use [dragons as flowers](https://hi8.com/g/shanghaimajiang). All three pay `min(20, 1 + exposed bonus count)` per share. 敲麻 requires a prior accepted 敲 on a ready discard, even for 自摸. 百搭 is self-draw only. Use the [indicator mapping](https://www.17dp.com/down/gamelist/id/208), with a practice tail location. Advance suited ranks or winds by one. Any flower or dragon makes 东 wild. 清混碰 needs any of pure suit, one suit plus playable honors, or all triplets. No 敲 or wildcard there.

**贵阳 and 杭州.** For 捉鸡 flip one head tile after all wins. For each copy of the next rank in the winner’s scored hand add 1 to each payment. 上下鸡 also includes the previous rank. Wrap 9→1 and 1→9. [杭州](https://casualchinesemahjong.com/rules/hangzhou.pdf) uses four fixed 白 or a single post-deal d6 selecting the upper tile of the nth stack from the tail. Protect that exact marker. Only the other three copies are 财神. Double for 抱头 (new draw paired with a retained 财神), 七对 and immediate 杠 replacement independently. Each opponent pays one share, doubled for a dealer paying a nondealer. Anchor the nondealer reference to 2+1+1. Winner deals next, or dealer stays on draw.

**沈阳 and 南京.** [沈阳](https://www.pook.com/games/symj.html) requires an exposed 吃/碰/明杠, all three suits, a terminal or honor, and a triplet/杠 or dragon pair. Optional 听 permits wait-preserving 杠. 飘胡 (all triplets) doubles. Last four draws allow only self-draw, no discard. [南京](https://nanjingmj.uc55.com/Rule/Detail/201202_000263.html) counts F20 as 硬花. Four seasons, four plants or all four copies of one dragon trigger 花杠 immediately for 6 each, once per group with no extra replacement. Open 小胡 requires four hard flowers. Closed hands and 大胡 (七对, pure or mixed flush, all triplets, all winds) bypass the test. Pay `10 + 2 × (hard + soft)`, plus 20 for closed or 40 instead for 大胡. Soft flowers count wind triplets, gap, edge or sole pair wait at 1 each and exposed/concealed 杠 at 1/2 each, plus 1 for a wind 杠. Count a 杠 only once. An open small hand with four hard flowers and no soft costs 18.

**南昌.** Reserve [17 stacks](https://www.80166.com/guide/rule/embed_ncmj.html) and reveal the tailmost top tile inside that reserve. Its three other copies are 正精 (2 each), successor copies 副精 (1 each). Accept a set of any three distinct winds or all three dragons, plus closed 十三烂 (14 distinct tiles, same-suit ranks separated by at least three). Price 十三烂 at ×2. Pay the winner 2 from the discarder and 1 each from the rest, or 2 each for self-draw. Robbery costs the promoter 4 and others 1 each. Separately at settlement value each seat’s physically owned 精, including claims and melds. Score j per opponent below 5. Resolve the source’s ambiguous threshold using its worked sequence, 5→10, 6→18, through 10→70, i.e. `j × (j − 3)` for j ≥5. If a claimed 精 crosses from below 5 and remains held above threshold, the supplier alone pays all three incremental bonuses over j. Each still owes the base j. Use acquisition order, recomputing over retained copies, even on a draw. Example for two 正 and one claimed 副, 5 each plus 15 from the supplier. No 下精 or 霸王 multiplier.

**福州.** Use [16 in hand and 17 to win](https://casualchinesemahjong.com/rules/fuzhou.pdf), replacing all F36. After opening replacement, if the 金 flip is a bonus give it to East and repeat until suited. The next marker is fixed, with three remaining wild copies. Before East discards, a nondealer may win by 抢金 on the marker (nearest wins). Otherwise never consume the marker. No discarding 金. Three 金 in hand give an instant win. Base 3 plus 1 per held 金, 1 per bonus (replace a complete group of four identical honors, seasons or plants with 6), 1 per open 杠 and 2 per concealed 杠. Take the largest multiplier among ordinary 1, self 2, 三金倒 3, 金雀 (two 金 pair) 4, 抢金 5. All three opponents pay, even on ron.

**宁波 and 哈尔滨.** In [宁波](https://www.hzbianqu.com/article/1227.html) put a tail marker aside. If it is a flower, give it to East as an extra bonus and repeat until playable. Three-wild uses only the other copies of that face. Seven-wild also uses all four successors. Add 1 per flower to each share. The repeat version keeps winners active, with no Sichuan adjustments. For [哈尔滨](https://www.jj.cn/news/320/20111024100300019327.shtml) reserve one secret tail 宝. 中 is a normal dragon. Require an open set, a sequence, a triplet or 中 pair, a terminal or 中, and at least two suits. No single concealed tile left after declaration. Require 听, allowing 吃听 or 碰听 from any opponent as one legal claim plus ready discard. Resolve win first, then such declarations by turn order, then ordinary calls. Reveal 宝 privately to each declaring seat only after acceptance. An ordinary declared win pays 1 per share. Drawing 宝 after 听 wins at ×2 even outside the wait, ×4 if also a natural win. A discarded 宝 has no special power.

**Singapore.** Use the [19/18 layout and 15 reserved tiles](https://cdn.tabletopia.com/games/singapore-mahjong/rules/singaporean-mahjong-scoring-rules/en#page=3). Each animal and matching seat flower adds 1台, as do self-draw and each dragon, seat or round wind triplet. Require 1台. Each share equals `2^min(台,5)`. Independently upon exposing the second member of [cat–rat or rooster–centipede](https://mahjongsingapore.blogspot.com/2010/02/animal-tiles-and-their-use.html), collect 1 immediately from each other seat before replacement. Each pair pays once, including during opening.

**Malaysia.** Use the [three-player inventory and Fly limits](https://mahjongmalaysia.com/malaysian-3-player-mahjong/). Allow one Fly in a run, up to two in a triplet or pair, including when calling, none in a 杠. Four dealt Fly win immediately at 10 fan. Add 1 per animal, face, seat or fourth flower/season and complete bonus series. Score 1 per dragon, East, North or own wind triplet, counting a given wind once. Add 1 each for mixed dots and honors, all runs with dots pair, 七对 or replacement win, 2 for all triplets and 3 for pure dots. Use the best decomposition. Cap at 10 and require 5. Set share to 20 × fan. On ron collect two shares from the supplier and one from the other opponent, on self-draw two each. Ignore side wagers and loser comparisons.

**Vietnam.** Use the [eight distinct slots](https://southerlymahjong.com.au/pages/mahjong-styles/vietnamese-mahjong). In order, blue tổng = any playable, thùng = dots, soọc = bamboo, màn = characters. Red hợp = any suited, nguyên = dragons, hỉ = winds and đại hoa = no substitution. The last is a mandatory bonus worth 2 phán with replacement. The other seven may fill sets or pairs and can win on a discarded joker only within its domain. On a drawn turn a holder can instead expose a wild for 1 phán and replace it from T. Award 1 per seat-matching flower. Practice share = 1 + phán. On ron the supplier pays two shares and the others one each. With ≤4 drawable tiles left the supplier covers all four shares. On self-draw each opponent pays two.

## Tests that distinguish the rules

- **Seed and cursors** — Repeat a seed with a different bot stream and require identical dice, wall, indicators and first decision. Replay the two-throw 19-stack crossover, the Sichuan 4+3 positions and Botzone dealer offset 20. After a 碰 skips a Botzone seat, its cursor must be unchanged. After a fourth riichi 杠, the reserve must still hold 14 tiles with five visible indicators and five unrevealed ura partners before a 立直 win.
- **Tile roles** — On the same 东 flip or draw, distinguish a playable honor, a 福州 replacement and an 上海 fallback wildcard after a flower indicator. Exercise all eight Vietnamese slots against a suited wait, a wind pair and a dragon pair. Verify that each exposure or replacement moves exactly one physical copy.
- **Post-win reveals** — With one drawable tile left, two 湖南转转 winners share one bird and each gets its own payment. With none left, charge only the hand value. For 贵阳 flip 五万 with exactly one 四万 and one 六万 in the winning hand and require exactly one extra point of difference per payer between the two profiles.
- **Required or optional** — Try the same discard before a required draw and immediately after a valid 碰. Test a missed discard, an optional pass, and a cancelled gesture. Check that premature discards leave tiles and scores unchanged and that any 漏打 penalty applies only once.
- **Different endings** — Test three winners with and without a remaining 缺门 tile, then wall exhaustion with mixed, all-ready and all-unready seats. Include the third win on the final discard. Check each payer, recipient, reason and net balance after 悔棋 and replay.
- **Same wait, different choices** — Replay the 三万 example with an ordinary discard and a 立直 declaration. Compare the public event, deposit and next legal discards. Repeat with a win on the declaration discard and verify the refund. In 四川血战到底, verify that neither the player nor the bot gets a 立直 action and that opponents receive no private 听牌 flag.
- **Same discard, different risk** — Offer an otherwise winning discard to a player with no missed-win restriction. 鸡平胡 can permit 胡. The cited 推倒胡 version forbids it. Even before the discard, the opponent should value the risk differently.
- **Same scale, different payments** — Verify each ruleset’s reference win gives the winner exactly 100 金豆. The MCR example gives +100 / −50 / −25 / −25. A qualifying eight-point MCR 自摸 without flowers instead gives +150 / −50 / −50 / −50. Verify three equal fractional payments total exactly 100. Replay the four 四川 examples, then undo each win and verify all balances.
- **Opening and chained 补花** — Replay the East and South opening example and the 春、菊、六筒 turn. Verify the recipient of each tile, the public flowers and the next wall positions after 悔棋. Check a last-tile flower with no legal replacement. Repeat with flowers disabled and confirm no 补花 action appears.
- **Same winning tile, different cause** — Compare a direct 杠 replacement win with a win after an intervening flower under MCR. Check eligibility and the score breakdown. In the Hong Kong example, allow a legal 花糊 declaration before consuming any replacement.
- **Same first win, different future** — With tiles left in the wall, let D win first. End the hand in WRC. In 血战, skip D and continue with three seats. In 血流, allow D to act and win again. After three distinct winners, check that only 血流 is still playing.
- **Same shape, different eligibility** — In MCR, seven qualifying points plus a flower still fails the minimum. In riichi, test an otherwise valid self-draw separately from a discard blocked by 振听.
- **Same ruleset name, different data** — The [Botzone MCR test set](https://huggingface.co/datasets/Dannibal/mcr-final2026-testset) uses a 136-tile wall. Keep its cases separate from full 144-tile MCR.
