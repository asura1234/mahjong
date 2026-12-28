# Mahjong game product requirements

## Product goal

**Success means players get better at Mahjong inside the app.** Playing a full game with the teacher turned off is a complete practice session. Keep the table easy to read and the decisions in the player's hands.

- Build an offline-first, single-player game. One human plays against computer opponents on the device, with optional coaching.
- Make arranging tiles, reading the table, and recognizing when to call part of the skill being practiced.
- **Voice play is foundational.** The first playable game must accept [spoken discards and declarations](#spoken-commands) alongside touch and mouse input. Players can choose whether to use the microphone.
- Let players follow the table by ear, by sight or with both together. Make it easy to tell who acted, what happened and which tile was involved while concentrating on your own hand.
- Spoken discards and calls are part of the training. Practice recognizing tiles and responding at the pace of a real table. Animations make repeated play more enjoyable. Let players mute speech and disable animations independently while keeping every public action legible.
- Help players progress from 初学者 through 筑根 and 心转手 to 上层 by practicing decisions in real games. 鬼神 is the target strength of the playing model.
- [Measure progress inside the app](../goals.md#what-counts-as-success) on fresh, comparable hands without coaching or retries. Design practice so skills can transfer to online and physical tables. External results have no role in ratings or success measures.

## How we talk to players

Describe what people can do at the table. Keep “AI”, “人工智能”, model names and technical acronyms out of the app name, store copy, onboarding, settings, tips and commentary in all five languages. Make it clear that players face computer opponents and that the teacher gives automated advice. Explain when a feature needs a connection or sends data off the device in plain language.

| Player’s question | Example Simplified Chinese wording |
| --- | --- |
| Can I just start playing? | 来一局 · 四川血战到底 |
| Who am I playing against? | 电脑对手 · 上层 |
| Can I call out a discard? | 语音操作 · 说“三万”就能打出三万 |
| How did you read that hand? | 问老师 · 怎么看出对家可能听三万？ |
| Can I revisit a mistake? | 复盘 · 看看哪一步少了听口 |

## Current scope

- Prioritize 四川血战到底 for family practice. Confirm the family’s house rules before labelling a configuration as their preset. The playing model must generalize across all supported rulesets.
- Let family members install the APK directly on Android phones and play against computer opponents without a public release, game account or store access.
- In the private build, let players use the teacher and 悔棋 without checkout or per-tip charges. Dylan pays the provider for actual LLM token usage.
- Calibrate a local player rating through ordinary games under the family preset. Use the same scoring criteria for human players and trained opponents.
- Give 牌型练习 its own tab. Let beginners learn a pattern, solve a puzzle and discuss the answer with the teacher without starting a game.
- Keep game history, progress, replays and teacher conversations locally. The teacher can discuss the current decision or game and answer follow-ups without building a long-term profile of the player.
- Start and finish a game without the trainer. If the trainer disconnects, keep play, local 悔棋 and previously saved explanations available.
- Keep the game ad-free. Defer ads, ad SDKs and payments until an explicit decision to monetize. A public release alone does not enable any of them.
- Defer the public website and store releases until a launch decision.

### Optional additions

- A teacher that remembers a player's habits and preferred explanations across sessions could personalize later lessons. Ordinary tips and 复盘 work independently of that memory.
- Achievements and unlocks can be explored later. Players can already revisit memorable hands through local history.
- Revisit a guided introduction to Mahjong and the app when preparing for a public launch or monetization.
- Explore playing styles such as quick wins or defensive play within the [four generalist models and training budget](../training/playing-model.md#training-run-comparison). Style is separate from scripted voice lines.

## Required platforms and play modes

Aim for the same gameplay, coaching and learning features across all five targets. Adapt controls and layouts to each device. The [platform tiers](../engineering/methodology.md#platform-tiers) make standalone web and macOS Electron equal first-class targets.

- **Desktop** — Installable games for Windows and macOS. Steam distribution can follow at launch.
- **Web** — Play directly in a browser without installing a desktop or mobile app.
- **Phones and tablets** — Installable apps for Android, iPhone and iPad. Include both phone and tablet layouts in [manual testing](../engineering/methodology.md#what-we-test-where).
- On all five targets, let players choose a ruleset, play against computer opponents, request coaching and see the final score.
- On desktop and mobile, let players start and finish games offline with local opponents, even if the website or coaching service shuts down.
- In the browser, run the game and opponents locally once assets and weights load. A lost connection must not interrupt an active hand.
- Require a connection to the trainer for new teacher explanations. Reopening a saved hint on the same device works offline.

## Game settings

Open 游戏设置 from the main menu or the table. Save preferences locally per player. Use switches for independent options and selectors for languages, presets and difficulty levels. Show which changes take effect in the next game.

| Setting | Controls | When changes apply |
| --- | --- | --- |
| Language | English, 日本語, 简体中文, 繁體中文, 한국어 | Immediately across the interface, including puzzles, tips and 复盘. Use the selected language for new teacher replies. Preserve earlier messages. |
| Tile faces (牌面样式) | Choose traditional faces, traditional faces with corner labels, or numbers and symbols without Chinese characters. | Immediately on all visible tiles, including puzzles, 自摆牌型, teacher examples and 复盘. |
| Rules | Select a main ruleset such as 日本立直 or 四川血战到底, then adjust its supported sub-rules such as 换三张 and 定缺. Explain fixed or unavailable options. | Next game. Preview the effective rules before dealing. |
| Opponents | Set 上家, 对家 and 下家 independently to any available difficulty. | Next game. Show the three selected levels at the table. |
| 自动理牌 | Toggle automatic hand sorting. | Next hand. Keep manual arrangement available when off. |
| 吃提示、碰提示、杠提示 | Three independent switches. Disable unsupported calls under the current preset without erasing preferences. | Next decision window. |
| 老师提示 | Toggle dismissible in-game tips independently of call prompts and 复盘. | Immediately. |
| 复盘分析 | Toggle post-game teacher analysis and review chat independently of live tips. | Immediately. Turning it off preserves results, the local timeline and saved messages. |
| 报牌语音 | Toggle bot speech and adjust its volume. All rulesets initially share the 普通话 pack. | From the next announcement. |
| 语音操作 | Enable [spoken commands](#spoken-commands) and choose a spoken language or dialect independently of bot speech and interface language. | Off by default. Show when the microphone is active. |
| Bot reactions | Mute or enable scripted banter independently of spoken discards and calls. | From the next reaction. |
| 牌桌音效 | Adjust tile and table sounds independently of speech. | Immediately. |
| Tile animations | Toggle animated draws, discards and rearrangements. Keep the resulting positions and public action cues visible. | From the next action. |
| 视觉提示 | Toggle a brief seat label and a clear highlight on the latest public action. | From the next action. |
| 大牌动画 | Toggle special celebrations for qualifying wins. | From the next win. The winning hand and score remain visible either way. |
| Table options | Choose whether computer opponents can read visible tile movements. Toggle supported experimental modes. | Next game. |

Start with automatic sorting and call prompts off to preserve manual practice. Keep the app language independent of the ruleset. A player can play 四川麻将 in Japanese.

### Tile faces

Choose tile faces independently of the app language, ruleset and table voices. A player learning to read traditional tiles can turn the corner labels off halfway through a hand without disturbing the table.

- **Traditional** — Show the familiar tile artwork for the selected set.
- **Corner labels** — Keep the artwork and add small Arabic numerals (1–9) for ranks and Latin letters for honors, such as E for 東.
- **Numbers and symbols** — Make every tile identifiable without reading Chinese. Pair large digits with distinct suit symbols, use E/S/W/N for winds and distinguish the three dragons by shape as well as color. Give each flower and season a distinct symbol or label where used.

Keep special tiles such as red fives recognizable in every style. A face-down tile stays unmarked.

## Rules and scoring

- Offer Chinese Competition Mahjong (国标), Japanese riichi (日本立直), Guangdong (广东) and Sichuan (四川) Mahjong.
- Use the [same Rust game engine](../engineering/architecture.md#shared-rust-engine) for player games and training self-play. Resolve the [main ruleset and sub-rules](rulesets.md#ruleset-selection) into one preset used by every seat, puzzle, replay and evaluation for that game.
- For our trained opponents, use one generalist checkpoint per difficulty across all supported rulesets. Switching rulesets changes the rules supplied to the model and keeps the same weights. Test every available difficulty under each released preset.
- Before play, show the exact variant, permitted calls, winning conditions, scoring rules, and penalties.
- Apply the selected rules to all players, including computer opponents. The trainer must follow the same rules.
- Resolve competing calls, missed wins, and end-of-hand conditions according to the selected variant.
- After each hand, explain the outcome and each player's score change, including any penalties.

## Bot voices and 大牌 animations

### Following the table by ear or by sight

When I’m busy arranging my tiles, I want to hear 对家打了六万 without having to look up. When I’m playing with sound off, a glance at the table should tell me the same thing.

| Event | What I hear | What I see |
| --- | --- | --- |
| A bot discards | The bot names the tile over a light tap on the table. | The tile lands in that seat’s discard area. An optional label shows “对家 · 六万”. |
| A player declares 吃、碰、杠 or 胡 | The acting player’s call, distinct from the discard announcement. | The acting seat and confirmed action, with any newly exposed tiles. |
| My turn begins | A recognizable turn cue, the same regardless of the strength of my draw. | My seat becomes active and the new tile is easy to locate. |

- Keep speech clear over tile sounds and celebrations. Preserve the order of quick exchanges such as “六万” followed by “碰”. Avoid overlapping announcements or stale speech after a takeback.
- Distinguish a declaration that already happened from a prompt telling me I can call. Follow the individual prompt settings. Sounds, highlights and their timing must never hint at a disabled prompt.
- Check both experiences in playtests. With prompts and highlights off, can I hear 六万 in 普通话 and decide whether to 碰 while sorting my tiles? With speech and animations off, can I still follow a fast discard and 碰?

### 出牌语音

- When a bot discards, hear that player announce the tile as it lands on the table. Match the spoken tile to the public discard. Keep the tile visible and allow play to continue with sound off.
- **Core game.** Share one offline 普通话 MP3 pack across all bots, rulesets and interface languages. Switching to 日本立直 or changing the teacher language keeps the same spoken announcements.
- **Later add-ons.** Offer 四川话 for 四川麻将 and Japanese for 日本立直. Fall back to 普通话 for any missing clip. Try distinct voices for 上家、对家、下家 so the player can tell who spoke.
- Only announce committed, visible discards. Never give away a concealed draw or a possible call. Keep voices available offline.

### Bot personality

Give each bot a consistent voice and a set of scripted reactions. Two bots can use the same playing model and sound like different people. One might laugh off a 放炮, while another gets increasingly exasperated after doing it twice in a row.

Use occasional reactions to public events. Keep 报牌 clear and let players mute banter separately so they can still follow the game by ear.

### 大牌动画

- Celebrate a qualifying win by a human or bot as soon as the rules engine confirms it. Show who won, the winning pattern and the scoring hand. Keep the score readable.
- Explore a different visual idea for each pattern. For 清一色, fan out the winning tiles in a single suit. For 七对, bring the tiles together in seven pairs. For 龙七对, highlight the four matching tiles as a dragon appears. These are creative directions for presets that recognize those patterns. Which wins qualify remains open.
- Allow skipping the animation. In 四川 variants where play continues after a win, finish or dismiss the celebration before the next timed decision. Show only tiles the rules have revealed.
- Play celebrations offline. Use [Lottie effects or an MP4 backdrop](../engineering/architecture.md#game-animation-and-voice-options). The game renders the winning tiles, localized pattern name and score.

## Opponent difficulty (required from the first playable version)

- Support mixed difficulty offline from the first playable version, including for the family’s 四川麻将 preset. Changing one seat leaves the other two unchanged.
- Offer five levels in increasing order of strength — **初学者 (Monkey) → 筑根 → 心转手 → 上层 → 鬼神**. The 初学者 (Monkey) bot uses simple tree search and requires no trained weights. The other four levels use validated generalist checkpoints. Reserve 鬼神 for demonstrated expert strength.
- Include 初学者 (Monkey) from the [first playtests](../engineering/methodology.md#play-and-test-the-game-before-training). Pair it with provisional opponents for mixed tables until trained levels are available.
- Verify each step up in difficulty through [model tournaments](../training/playing-model.md#tournament-scoring) under the chosen rules. Keep deals, scoring, information access and response windows identical across levels.
- Keep coaching independent of opponent strength. A beginner should get the strongest available analysis even when playing against beginners.

## Tile handling

**Gesture control is a core part of play.** Players should be able to arrange, discard and declare sets by moving the tiles themselves. Keep the choice of tiles and the decision to call in the player's hands.

- **Swipe up to discard.** Swipe a tile toward the center of the table to play it from either row, including the newly drawn tile. This works with 自动理牌 on or off.
- Dragging a tile to another slot within the hand, including the upper row, only rearranges it. Cancelling the gesture leaves the hand unchanged.
- With 自动理牌 off, show the initial hand in deal order. Place each new draw separately until the player moves or discards it.
- With 自动理牌 on, sort the concealed hand by suit and rank after dealing, discarding or calling. Keep the current draw identifiable and exposed sets separate.
- In manual mode, let the player arrange tiles in one or two rows with a mouse or touch. Preserve the relative order of untouched tiles across draws, discards, and calls.
- Automatically arrange tiles for computer opponents that cannot arrange their own hands.
- With tile animations enabled, show bots drawing, inserting, rearranging and discarding tiles even when opponents cannot use those movements. In a normal seat view, keep opaque faces hidden in both display settings.

### Changing or interrupting a gesture

- Keep the tile under the player's finger or pointer. Adding or lifting a finger must never make the tile jump, switch to another copy or turn a partial selection into a discard.
- A touch that starts on chat, a menu or a button stays with that control even if it moves over the hand. If a menu takes over during a drag, clear the preview. Closing the menu must not play the tile underneath.
- If a call window closes during selection, clear the selection and apply the usual [missed-call rules](#call-prompts-and-consequences). Releasing a finger afterward cannot make a move on the next turn.
- When prompts are off, show which tiles the player picked without revealing whether they form a legal call. A cancelled gesture carries no declaration penalty. An intentionally submitted illegal call still follows the ruleset.

### Call gestures to explore

Try these options during playtesting. The exact gestures remain open.

- Swipe two tiles up together with two fingers to 吃 or 碰 a discard.
- Swipe three matching tiles up with three fingers to 杠 a discard.
- Push the tiles forward one at a time to lay down the set.

Try the same calls with a mouse and on small touchscreens. Check whether players can choose the intended tiles in time without accidentally discarding or revealing a call opportunity when prompts are off.

### Spoken commands

**Gameplay voice input must work offline at zero per-command service cost.** Once the selected speech pack is installed or cached, recognize commands on the device. Keep microphone audio on the device. Never use the teacher service or a paid fallback for gameplay. If voice input is unavailable, explain why and keep manual controls working.

Let players call out a move as they would at a real table. Limit recognition to **出牌、碰、杠、吃、胡**. Support a small set of Chinese dialects and Japanese. The proposed Chinese starting set includes 普通话 and 四川话. The same 普通话 bot clips can play regardless of the player's spoken language. Voice input does not depend on producing localized bot voices.

- Say “三万” on your turn to discard 三万. A clear, unambiguous command needs no extra tap. If the choice matters, such as a red or ordinary five, let the player pick the intended tile.
- Say “碰”, “杠”, “吃” or “胡” to declare the action. If the call needs a choice of tiles, use the same selection controls as a manual call. Never choose a sequence for the player.
- Follow the usual [call rules](#call-prompts-and-consequences), including deadlines, disabled prompts and penalties. Unclear speech leaves play unchanged. A clearly declared illegal call follows the same rules as a manual one.
- Keep touch and mouse controls available. Exclude dictation, settings and 悔棋 from game commands. [Spoken teacher chat](future-ideas.md#could-i-talk-to-the-teacher-while-looking-at-my-hand) is a separate future feature.

## Call prompts and consequences

- When enabled, offer each legal 吃, 碰 or 杠 and let the player choose a combination or pass. Include 杠 on the player's own turn. A prompt never declares a call. Keep 胡 and 自摸 manual.
- After each opponent's discard, give the player time to respond even if they have no legal call.
- In manual practice, recognizing an opportunity is part of the exercise. Bots always receive the legal choices and may strategically pass. Never manufacture missed calls to mimic human inattention.
- Keep manual controls available. For each disabled prompt, give no clue through highlights, sound, vibration, button state or timing, even when a different prompt is enabled.
- **Valid call** — Let the player choose which tiles to use if multiple combinations are legal. Apply the ruleset's call priority.
- **Missed call** — Continue play when the window closes. Apply any missed-win restrictions under the selected ruleset.
- **Illegal call** — Allow the declaration, explain why it was illegal, and apply the penalty shown before play.

## 牌型练习

Open this tab directly from the main navigation on every platform. Start with the family’s 四川麻将 preset. Show the active rules and let the player choose a topic or resume where they left off. Allow untimed practice offline from the first launch with loaded assets.

| Topic | What the player does | What the answer shows |
| --- | --- | --- |
| 认识牌型 | Pick a pattern from a visual guide, then mark the groups in a hand. Start with 顺子、刻子、杠、对子 and the role of the 将牌. | Show one worked example and a near miss. Highlight each group in a separate copy of the hand. Accept every valid grouping. |
| 认番型 | Identify the scoring patterns in a completed hand. Introduce examples such as 七对、碰碰胡 and 清一色 when the preset supports them. | Show the matching tiles, requirements, compatible combinations and actual score under this preset. Explain why a tempting answer fails. |
| 胡什么 | Select every winning tile from a tile palette or choose 没听牌. Progress from 单钓、嵌张、边张 and 两面 to 多面听. | Mark correct, missed and extra selections. Tap a winning tile to insert it into a copy and see how the groups change. Distinguish 自摸 from 接炮 and show visible copy counts. |
| 打哪张（何切） | Choose a discard for a stated goal, starting with “打哪张能听牌？” and “打哪张听牌后可胡的未见张数最多？” | Compare the player's choice with all tied best choices. Show each resulting wait and remaining unseen copies. Keep the scope of the conclusion tied to the question. |

- Let the player try a worked example before the first question. Provide optional hints, explicit submission, 重试, 再来一道 and a 错题本. On retry, preserve the first attempt. Offer a different hand that tests the same idea.
- Keep the hand visible when opening **问老师**. Support follow-up questions about the puzzle, including why an answer fails and what changes if one tile moves. Mark help received before submission as assisted.
- Generate and check [puzzle answers](../engineering/architecture.md#offline-puzzles) locally with the rules engine. A disconnected teacher must leave solving, grading and worked answers available.
- Save first-attempt accuracy by topic and preset, hints, retries and missed patterns locally. Export attempts with the rest of the history. Keep puzzle results separate from game calibration, player tiers and reserved assessment hands.

### 自摆牌型

Open **自摆牌型** from 牌型练习 to ask the teacher about a hand from memory. Start empty or copy a position from 复盘. No camera or active game is required.

1. **摆牌** — Choose the rules and tap tiles in a palette to build the hand. Tap a tile in the hand to remove or replace it. Allow undo and clear. A few tiles are enough to ask about a shape.
2. **补充牌局** — Optionally mark the latest draw, 定缺, declared sets and visible discards. Show what is missing for the requested analysis. Let the player skip table details for a hand-only question.
3. **问老师** — Open chat beside the hand. Offer “胡什么？”, “打哪张？” and “这是什么牌型？” alongside free text. Highlight the tiles the teacher refers to. Let the player tap a tile to ask “打这张呢？”.
4. **换一张试试** — Edit a copy and compare the original and revised hands in the same conversation. Show which waits, patterns or discard options changed. Preserve the source replay and earlier answers.

Keep editing and rules-based analysis available offline. Save hands and chat locally for later review. Exclude free-form analysis from puzzle accuracy, calibration and player ratings.

## Player evaluation and progress

- **Show the table result first.** For humans and bots, the selected rules decide the winner and the points earned. Show skill breakdowns and luck estimates separately. Neither changes the result.
- **Calibrate through play.** Show “定级中 · 3/10 局” on the home screen and after each completed game. Start with 10 games as a configurable pilot. Count each eligible settled game once, including draws. Exclude live games that used 神视角. Allow coaching from game one. No separate exam is required.
- **Establish a baseline.** At the end of calibration, show an initial score and, when supported, a tier. Explain the score in plain language, for example “82/100 · 50 次判断中有 9 次明显失误”. Show a provisional result if evidence is sparse and explain what is still missing.
- **Track progress.** Update the score after each eligible game. Show the starting score, current score, trend, tier changes and the skill most worth practicing. Let players progress from 初学者 through 筑根 and 心转手 to 上层 while using the teacher. Keep player tier independent of the selected opponent difficulty.
- **Count the player's own decisions.** Record the first choice before feedback. Reading a tip earns no points and costs none. A replacement after 悔棋 cannot erase a mistake or earn extra credit. Label games where the player used coaching.
- **Keep progress on this device.** Save calibration progress, game history and tier changes locally for each player and rules preset. Restore them after a restart and show them offline without a login. Switching presets and switching back must preserve both histories.
- **Check independent play.** Offer an optional baseline and delayed retest on fresh hands of comparable difficulty. Temporarily disable tips, call prompts, automatic sorting and 悔棋. Restore preferences on exit. Withhold feedback until the end. Show costly mistakes per 100 scored decisions and raw counts by skill. Keep these results separate from the ongoing rating.
- **Explain the score.** Let the player review a missed opportunity from their seat. Show their choice, a better alternative and the evidence available at the time. Accept multiple good moves. If the evidence is inconclusive, show the decision as unscored and report how many were excluded. Scoring must work without the explanation service.
- **Compare fairly.** Grade the same choice from the same position equally. Compare decision quality under matched rules, visible evidence, difficulty and scoring criteria. Label differences in call assistance and tile movement access. A pass alone cannot tell us whether the player noticed the opportunity.
- **Suggest practice.** Identify recurring mistakes and offer practice on fresh examples of that skill. Keep future assessment hands out of lessons.

See [how ratings change](teacher-agent.md#rating-through-ordinary-play), [how assessments are scored](teacher-agent.md#shared-decision-scoring) and [how checkpoints are tested](../training/playing-model.md#decision-tests-during-training).

### Mahjong skill tree

Show 技能树 alongside the overall rating. Use the [same skill definitions](teacher-agent.md#skill-metrics) for the player and trained opponents. Start with three branches.

| Branch | Skills to inspect | Question for the player |
| --- | --- | --- |
| 牌型与效率 | 牌效率、听牌选择 | Am I missing draws that improve my hand? |
| 鸣牌与做牌 | 吃碰杠判断、做大牌 | When is the extra value worth slowing down? |
| 防守与读牌 | 放铳风险、攻守转换 | When should I give up on winning this hand? |

Tap a skill to see the baseline, recent trend, number of scored opportunities and a comparison with a named opponent level when available. Mark sparse evidence as “样本不足”. Show which examples used prompts. Jump from a recurring mistake to its turn in 复盘 or a fresh exercise on the same skill. Keep experimental scores separate from promotion criteria until validated.

## Game history (牌谱)

- Automatically record every player game locally, including those played offline, without coaching or with 神视角. Resume interrupted games and keep original decisions when players use 悔棋.
- Use the [same game history format](../engineering/game-history.md) for player games, training self-play and evaluation matches. Open a saved game at a specific hand or decision, step through it from a seat’s perspective and inspect the original arrangements in developer view.
- Keep player histories on the device. Playing the game does not submit records for model training.

## Export for analysis

- Offer **导出数据** from the progress screen, including during calibration. Default to the current player’s entire saved history across presets. Allow filtering by preset and date range. Show the selected dates and game count before saving.
- Create a ZIP locally. Include spreadsheet-ready CSVs for games and rating history, detailed JSON Lines records for the player's view of each game, decisions, coaching, puzzles and assessments, and a data dictionary. Use stable IDs to join records. Include the baseline and scoring versions needed to interpret the results.
- Make it possible to answer “Did I get better at calls after the teacher pointed them out?” Include the original choice, feedback timing, whether the player opened the tip, any replay, the grade and the reason for including or excluding it. Separate coached play from unassisted tests.
- Let the player save the file offline using the platform’s file picker or browser download. Never upload it automatically. Exclude credentials, other profiles, concealed opponent tiles and future draws. Cancellation or a failed export must leave the history intact.

## In-game trainer

1. **Offer a tip.** After a committed move, check [hard-coded thresholds](teacher-agent.md#live-tip-thresholds) locally. Once live call windows close, an exact rules calculation or a sufficiently reliable estimate can trigger a dismissible topic such as “第 6 巡 · 听牌选择”. Ignoring the tip leaves play running and uses no LLM tokens.
2. **Tap to chat.** Tapping a qualifying tip pauses the table, opens a chat popover over the visible hand and requests the LLM explanation. Let players scroll, interrupt a reply, ask follow-ups and challenge the explanation.
3. **Close the popover.** Offer 继续游戏 and 悔棋 for the reviewed decision. Keep the table paused until the player chooses. Continuing preserves the move. Confirming 悔棋 restores the position before it. Closing chat alone never undoes a move.
4. **Return later.** Save the thread with the decision. If chat fails, the player can still close it and choose locally.

### Feedback

- Let the player commit to a decision before giving feedback. Compare it with a plausible alternative using only information available at the time.
- Use [structured analysis and open conversation](teacher-agent.md#structured-analysis-and-open-conversation) for both live tips and 复盘. Start with a short explanation of what changes between the two moves and one thing to look for next time. Let the player ask free-form questions until satisfied, close at any time and resume the thread later.
- Label exact calculations **确定** and estimates **推测**. A narrower wait can trigger a factual tip on its own. Only call a choice strategically better or worse when the estimated advantage is statistically significant, meaningful in play and understandable at the player’s level.
- Skip unsolicited tips on close calls, uncertain estimates and exceptional moves that lack a reusable lesson (神之一手). When asked directly, explain what is known and where the evidence runs out. Never judge a decision by what happened on the next draw.
- **Hand analysis (手牌)** — Identify useful groups, incomplete sets, and draws that would improve the hand.
- **Winning tiles (听牌)** — When reviewing a wait, identify every tile that could complete a legal win and distinguish self-draw-only wins.
- **Opponent analysis (弃牌)** — After a committed decision, show the teacher’s [live estimates and confidence](teacher-agent.md#live-estimates-and-post-game-facts) for each relevant opponent. Explain which visible clues suggest 听牌, likely waits or danger from a particular discard. Show “证据不足” when the evidence is weak.
- **Discard review** — Compare the chosen discard with an alternative. Explain the trade-off between improving the hand and dealing into an opponent's win (放铳).

## Post-game review (复盘)

- With 复盘分析 enabled, open teacher analysis from results or a saved game, even if live tips were off. When disabled, skip new post-game analysis and chat requests. Keep final scores, saved messages and the hand-by-hand replay available. Neither teacher switch disables local scoring or 悔棋.
- Open with a structured game summary. Select any finding to see the relevant turn and ask about it without restating the position. Keep whole-game questions like “我这局最大的问题是什么？” available. For “当时不碰会怎么样？”, compare alternatives using the original rules and information available then.
- After final settlement, let any player toggle **当时视角 / 神视角** at the same turn. Reveal all four hands and compare the saved live estimate with the exact 听牌 status, legal waits, tile counts and recorded payments. Let players ask the teacher where the read went wrong. Preserve the original grade and skill score.
- For a difficult decision, offer [四家复盘](teacher-agent.md#四家复盘). Four teachers independently assess the same moment from their respective seats. The lead teacher can inspect all four hands and the recorded 牌山, play out alternatives and explain where the four reads diverged. Give the player one explanation, with the option to explore each seat or ask “如果当时没碰呢？”.
- Save the conversation locally. Browsing the replay and reading past replies work offline. New replies need the teacher service. Reviewing a completed game preserves its result. Select 悔棋 to explore a different continuation in a separate practice branch.

### Luck versus skill

Answer “这局是我打得好，还是运气好？” in 复盘. Show the actual result alongside decision quality and [estimates of how favorable the deal and draws were](teacher-agent.md#luck-versus-skill). Link each observation to the relevant hand or turn. Allow “证据不足” when the estimates are uncertain.

For example, if I kept a narrow wait and immediately drew the winning tile, show whether a wider wait was worth the trade-off at the time and how unusual the draw was. Keep the original grade even when I win. Luck estimates never affect skill scores or promotions.

## Takeback (悔棋)

- Allow repeated rewinds to any earlier decision in ordinary play, including 换三张, 定缺, discards, declarations, passes, missed calls and illegal moves that incurred penalties. A later turn, win or settlement does not prevent a retry. Make 悔棋 available without opening a tip or connecting to the teacher.
- Show the target hand, turn and action before confirmation. Restore the position before the action, including the original response window for a missed call. Reverse subsequent score changes, penalties and restrictions in the new continuation. Keep manual prompts off if the player chose manual practice.
- Continue from the replacement choice. Keep the original history for learning metrics. A replay of a settled game is practice and earns no extra calibration credit. Unassisted assessments still record only the first answer.

## Purchase ideas if we decide to monetize

- Sell the desktop and mobile game for a one-time price. Keep ordinary play offline after installation.
- Sell one explanation for one decision (target ¥1 in China) and one 悔棋 separately. Show the local price before confirmation. Rereading a purchased hint on the same device is free.
- Require connectivity for purchases. Skip a separate game login wherever permitted. Players may need to authenticate with their payment provider.
- For either purchase, a cancellation leaves play unchanged. Recover an interrupted purchase without charging twice. No subscription, prepaid balance or virtual currency.

## Fair play and the 牌山

- **Fix the wall before play.** At game creation, shuffle the entire 牌山 before dealing a single tile. In a multi-hand match, each new hand starts with its own complete, fixed wall. Never pick, swap or reroll a draw in response to a player’s hand, skill, difficulty setting, winning streak or coaching use.
- **Keep the same wall through 悔棋.** Resuming or repeating the same moves gives the same draws. A different 碰 can change who draws next. A 杠 can trigger a replacement draw. Both follow the preset and consume tiles from the original wall.
- **鬼神 has the same information as a human in that seat.** This applies during [training](../training/playing-model.md#fair-play-in-self-play), evaluation and ordinary play. A bot can infer that 对家 is waiting for 三万 from visible play. It cannot inspect 对家’s concealed tiles or look ahead in the wall. Difficulty changes playing strength only.

## Behaviors the game must prevent

- **Respect manual sorting** — Never reorder the player's hand while 自动理牌 is off.
- **No autoplay** — The trainer must never move tiles, discard, or declare a call for the player.
- **Respect prompt preferences** — Only enabled call prompts may reveal a live opportunity. The teacher must never reveal one through a tip or its timing.
- **Protect live decisions** — Bots, live coaching and decision grades use only the relevant seat’s evidence at that turn. A developer reveal never changes those inputs. The post-game teacher can discuss verified facts from 神视角 separately.
- **No false certainty** — Never present an inferred concealed hand or wait as a known fact.

## Developer view (神视角)

- In local practice, bot matches and saved replays, toggle 神视角 to reveal all four hands. Keep every tile in its actual row and position so the viewer can follow a draw, rearrangement, call or discard. Leave the wall hidden.
- Pause at a decision and switch between all four hands and any individual seat’s view at the same moment. Step through the action to see what each opponent could infer. Clearly label the current view.
- During live play the reveal affects only the viewer. Bots still play with their usual information. The transparent tile variant has its own rules for what the seats can see.
- Keep unassisted assessments closed to developer views. Mark live human games that use the reveal as practice, even after switching back. Keep them in local history and exclude them from calibration and skill scores. Inspecting an already completed replay preserves its original result and rating.

## Experimental options

- **对手观察理牌** (default off) — Let the player choose before a game whether computer opponents can use other players’ visible tile positions and movements.
- **Off** — A computer opponent can still track discards and calls in order, but receives no row, position or rearrangement information.
- **On** — A computer opponent can also see where opponents insert, move and remove tiles. Concealed faces stay hidden.
- Both settings respect the player’s 自动理牌 and tile animation preferences.

### Transparent tiles (optional game mode)

- Proposed preset for four-player riichi — Make three of each tile’s four copies transparent. Everyone can read transparent tiles in a hand. Only the holder can read the remaining opaque tiles.
- Let players choose which copy to discard or use in a call when the choice changes what opponents can see.
- Let players bluff by moving an opaque tile between visible tiles or into a second row. Moving tiles never commits them to a group or changes the hand’s legal waits.
- Apply the same visibility rules to humans and computer opponents. Turning off arrangement reading still lets opponents see public tile faces, without their positions or movement history.

## Non-goals for this release

- The five opponent levels cover practice. No imitation bot trained on a player's personal history.
- No built-in social sharing or challenge links. Ordinary screenshots suffice. Local data export remains available for analysis.
- No human-versus-human play, online rooms, matchmaking or multiplayer servers. Revisit PvP only after the game has an established active player base.
- No always-online requirement for ordinary play, subject to applicable market rules.
- No PlayStation 5 version, compatibility requirement, testing, or PlayStation Store release.
- No other console targets. The supported platforms are limited to Windows, macOS, browsers, iOS, and Android.

## Open product decisions

- Which 四川麻将 rules does the family use at 春节, including 定缺, 换三张, scoring and what happens after the first 胡?
- Which exact rule editions and regional presets should ship for each of the four families?
- How long should the response window last?
- Which Chinese dialects and regional tile names should [spoken commands](#spoken-commands) recognize?
- Which penalties apply when a ruleset leaves an illegal declaration unspecified?
- Should the browser game also launch from a cold start without a connection?
- If we decide to monetize, what should the base game and a single 悔棋 cost?
