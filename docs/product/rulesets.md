# Mahjong rulesets

**Product scope.** The [four required families](#required-families) are 国标, 日本立直, 广东 and 四川. One playing model covers the rulesets we choose to support. 四川血战到底 is a priority for family practice and a candidate for early emphasis in training. Exact house rules and launch rulesets remain open.

**Track three levels of coverage.** The survey inventories distinct mechanics for long-term design. An implemented ruleset needs passing Rust fixtures for its exact combination. A trained ruleset additionally needs measured checkpoint results on that combination. Track grading readiness separately. At design time no survey entry alone qualifies for play. A supported family does not certify every local variation. Target the four families first and reuse shared mechanics.

## Ruleset selection

- **Rule** — One reusable mechanic. 定缺 governs the suit a player must clear. 血战到底 governs what happens after a win. A rule may have parameters, such as a scoring cap.
- **Ruleset** — A named, versioned collection of rules, such as 四川麻将. Each ruleset specifies its defaults, fixed requirements and permitted changes. A city can have several house versions.

Before dealing, [resolve the ruleset](../engineering/game-engine.md#rules-and-rulesets) and save the exact rules for play, self-play, puzzles and replay. Language, voices, bot difficulty and prompts remain separate preferences. A family groups related rulesets for research and training reports.

### 四川麻将 example

**Family agreement still to confirm.** Use this four-seat practice example for independent checks until the family has settled the terms. Record the exact exchange direction, 定缺 exceptions, qualifying hands, 番 table and cap, 自摸加底 or 加番, 点杠花 payer, 呼叫转移, 退杠 and the 查叫 and 花猪 payees and amounts. The family practice requirement includes 未打缺 when three opponents have won. Confirm whether the last-tile penalties can stack. Save one worked deal with each seat’s opening and closing balance per disputed rule. No family-labelled benchmark until those answers are confirmed.

**Provisional test cases.** With A, B, C and D starting at 1,000 each, an ordinary A win solely paid by B ends at 1,100 / 900 / 1,000 / 1,000. With A retired, B and C ready at 100 each and D unready at exhaustion, add 0 / +100 / +100 / −200 under the per-ready-seat example. Keep these example amounts distinct from a confirmed house agreement.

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

For each surveyed variant, map its differences to the [six parts below](#anatomy-of-a-ruleset). Record any unverified behavior as an open question. Track each distinct rule through engine checks, training exposure and [model evaluation](../training/playing-model.md#training-coverage). Include a legal example that exercises the rule and a contrasting case where the expected outcome changes.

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
| [广东鸡平胡](https://www.gametea.com/news/201106/1903.html) and [广东推倒胡](https://www.jj.cn/news/320/20111025103000019369.shtml) | 136 | Both omit the eight flowers. A confirmed 杠 can still require a replacement draw. |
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
| [四川 SBR `8](https://www.sanbaiman.com/old_blogs/tools/rules/MIL-SBR.pdf#page=16) | Ordinary calls have a three-second limit. At 焦点桌 the cutoff is when the next player properly draws and removes the tile from the playing area. No 吃. |
| [WRC 2025 ``8.1–8.2](https://www.worldriichi.org/s/WRC-Rules-2025-42fx.pdf#page=26) | A group or win can be called until the next draw. The drawing player loses that right upon touching the wall. Timing also affects priority. |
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
| Supported but false 吃、碰、杠、胡 in a response | Collect the fine at resolution and forfeit this claim. Preserve other seats’ valid wins. |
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

**呼叫转移 is a payment rule.** Our example assumes transfer to the winner. Verify the exact terms against [the Chengdu competition document, p. 22](https://www.ssva.org.cn/upload/file/2025-08-22/6389146967009551555075859.pdf#page=22) before attributing them to that edition. This differs from cancelling the 杠 payment. Define the rule for consecutive 杠 and multiple winners before enabling it. Neither edition sets the family’s house terms.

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

The Guangdong row shows how to normalize a self-draw-only game. The exact payment P depends on the selected edition. For every supported ruleset, verify a real reference hand and its full payment breakdown before using that rate.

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

Each row describes a published example within a required family. A family can have several incompatible versions.

| Ruleset | Tiles | Decisions the game and model must handle |
| --- | ---: | --- |
| [国标 · MCR](https://mahjong-europe.org/portal/images/docs/mcr_EN.pdf) | 144 | Replace flowers. Score [81 patterns](https://www.mdpi.com/1999-4893/16/5/235). A hand needs 8 points before flower bonuses. Completing the tile pattern alone can leave a player short. |
| [日本 · 四人立直, WRC 2025](https://www.worldriichi.org/wrc-rules) | 136 | Check for a yaku. Track 立直, 宝牌 and 振听. A player in 振听 may still win by self-draw. WRC excludes red fives, while the [MahJax baseline](https://huggingface.co/nissymorimori/mahjax-baselines) includes them. |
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
| 广东 · [红中王](https://www.taptap.io/tw/app/75296) | Tencent describes a bonus for holding 红中. [雀神广东麻将](https://qsgdmj.com/) lists the same name. Its precise scoring and wildcard rules remain unverified. |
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

## Tests that distinguish the rules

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
