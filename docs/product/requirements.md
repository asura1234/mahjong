# Mahjong game product requirements

## Product goal

**Success means players get better at Mahjong inside the app.** Playing a full game with the teacher turned off is a complete practice session. Keep the table easy to read and the decisions in the player's hands.

- Build an offline-first, single-player game with optional coaching. Every live game requires exactly one human and three bots in 四人局 or two bots in 三人局. Keep [all-bot tables](../engineering/architecture.md#seat-assignment) internal to testing, training and evaluation. Never offer them in 对局设置.
- Make arranging tiles, reading the table, and recognizing when to call part of the skill being practiced.
- **Voice play is foundational.** The first playable game must accept [spoken discards and declarations](#spoken-commands) alongside touch and mouse input. Players can choose whether to use the microphone.
- Let players follow the table by ear, by sight or with both together. Make it easy to tell who acted, what happened and which tile was involved while concentrating on your own hand.
- Spoken discards and calls are part of the training. Practice recognizing tiles and responding at the pace of a real table. Animations make repeated play more enjoyable. Let players mute speech and disable animations independently while keeping every public action legible.
- Help players progress from 初学者 through 筑基 and 心转手 to 上层 by practicing decisions in real games. 鬼神 is the target strength of the playing model.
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

- Prioritize 四川血战到底 for family practice. Confirm the family’s house rules before labelling a configuration as their ruleset. The playing model must generalize across all supported rulesets.
- Let family members install the APK directly on Android phones and play against computer opponents without a public release, game account or store access.
- In the private build, let players use the teacher and 悔棋 without checkout or per-tip charges. Dylan pays the provider for actual LLM token usage.
- Calibrate a local player rating through ordinary games under the family ruleset. Use the same scoring criteria for human players and trained opponents.
- Give 牌型练习 its own tab. Let beginners learn a pattern, solve a puzzle and discuss the answer with the teacher without starting a game.
- Keep game history, progress, replays and teacher conversations locally. The teacher can discuss the current decision or game and answer follow-ups without building a long-term profile of the player.
- Start and finish a game without the trainer. If the trainer disconnects, keep play, local 悔棋 and previously saved explanations available.
- Keep the game ad-free. Defer ads, ad SDKs and payments until an explicit decision to monetize. A public release alone does not enable any of them.
- Defer the public website and store releases until a launch decision.

### Optional additions

- A teacher that remembers a player's habits and preferred explanations across sessions could personalize later lessons. Ordinary tips and 复盘 work independently of that memory.
- Achievements and unlocks can be explored later. Players can already revisit memorable hands through local history.
- Revisit a guided introduction to Mahjong and the app when preparing for a public launch or monetization.

## Required platforms and play modes

Aim for the same gameplay, coaching and learning features across all five targets. Adapt controls and layouts to each device. The [platform tiers](../engineering/methodology.md#platform-tiers) make standalone web and macOS Electron equal first-class targets.

- **Desktop** — Installable games for Windows and macOS. Steam distribution can follow at launch.
- **Web** — Play directly in a browser without installing a desktop or mobile app.
- **Phones and tablets** — Installable apps for Android, iPhone and iPad. Include both phone and tablet layouts in [manual testing](../engineering/methodology.md#what-we-test-where).
- On all five targets, let players choose a ruleset, play against computer opponents, request coaching and see the final score.

### Offline vs online

**Players can finish a game without a connection. New teacher explanations require the teacher service.** Installed desktop and mobile apps must also start new games offline, even if the website or coaching service shuts down. In the browser, the game and opponents run locally once the assets and model weights have loaded.

| Feature | Offline | Online |
| --- | --- | --- |
| Gameplay and 悔棋 | Play complete games, undo moves and resume saved games locally | Same controls and behavior |
| [Bot opponents](#opponent-difficulty-required-from-the-first-playable-version) | Choose each seat’s difficulty up to the strongest level the device can run | Same local levels. Stronger online opponents are optional |
| Rules and 金豆 | All supported rulesets, legal actions, scoring and settlement | Same rules and payouts |
| [Voice commands](#spoken-commands) | Recognize commands on device with an installed or cached speech pack | Same on-device recognition with no per-command service fee |
| 牌型练习 and grading | Solve puzzles, check answers and track progress locally | Same grading, with optional teacher explanations |
| History and replay | Save, export and replay games. Inspect 当时视角 and 神视角 after settlement | Same local history and replay controls |
| 老师提示 and chat | Read saved hints and conversations | Open new tips and ask follow-up questions |
| Teacher-led 复盘 | Revisit saved analysis | Request new analysis, including 四家复盘 for eligible games |
| [拍照问牌](future-ideas.md#1-拍照问牌) (future) | Enter tiles manually in 自摆牌型 for local checks | A hosted vision model reads the photo. Confirm the position to get a move from the playing model. |

**Connection loss.** Keep the current hand, response windows and scores intact. If a teacher request fails, let the player close chat and choose 继续游戏 or 悔棋. Show that new coaching needs a connection. The player can retry after reconnecting.

## Game settings

**开始对局 → 对局设置 → 进入牌桌.** The main menu’s primary button always reads **开始对局** and opens setup, even when unfinished games exist. Selecting **进入牌桌** creates a new game with a fresh deal. Backing out of setup creates no game. Starting a new game preserves all earlier saves.

**对局设置.** Browse or search the scrollable ruleset list. Each ruleset specifies 三人局 or 四人局 and determines which opponents appear in 对手难度. 三人局 has 上家 and 下家. 四人局 adds 对家. Set each opponent’s level independently and preserve it when switching rulesets, including the level of a hidden 对家. Show the defining rules alongside each ruleset and the selected levels at the table. Keep opponent difficulty on this page only.

**对局复盘 → 继续对局.** Select an unfinished game in [对局复盘](#game-history-牌谱) to resume it directly at its saved turn. Keep **继续对局** inside 对局复盘 only.

**游戏设置** opens from the main menu and saves preferences locally per player. Group 响应时间 and one 提示弹窗 switch under 对局与操作 → 碰、吃、杠、胡. The separate in-game 牌桌设置 panel provides quick controls such as 自动理牌 and 牌桌音效.

| Setting | Controls | When changes apply |
| --- | --- | --- |
| Language | English, 日本語, 简体中文, 繁體中文, 한국어 | Immediately across the interface, including puzzles, tips and 复盘. Use the selected language for new teacher replies. Preserve earlier messages. |
| 牌桌外观 | Choose a solid table color or a local background image. Set 牌背颜色 independently for opponents’ hands, the wall, concealed melds and tile rims. Keep face markings readable. | Preview immediately, save on this device and preserve the game state. |
| Tile faces (牌面样式) | Choose traditional faces, traditional faces with corner labels, or numbers and symbols without Chinese characters. | Immediately on all visible tiles, including puzzles, 自摆牌型, teacher examples and 复盘. |
| Rules | Choose a regional or competition ruleset such as 四川成都麻将 or 日本立直. Show its rules, including opening choices such as 定缺 and continuation rules such as 血战到底 where applicable. Let players adjust permitted options and explain fixed choices. | Next game. Preview the effective rules before dealing. |
| 自动理牌 | Sort the human player’s opening hand once. Subsequent arrangement is manual. Bots have their own arrangement behavior. | Next opening deal. Changing this during play leaves the current hand untouched. |
| 掷骰动画 | Show the opening roll only for rulesets that use dice. Off skips the visual and preserves the same result, wall and deal. | On by default. Only when starting a new game. |
| 摸牌动画 | Pan along the 牌山 and zoom in on the next tile for a manual draw. When off, place that tile automatically at the far right. Independent of 自动理牌 and 提示弹窗. | Next required draw. Preserve a draw already in progress. |
| 出牌时间 | Default to 60 seconds. Choose 15, 20, 30, 45, 60, 90 or 120 seconds, or 不限时. Expiry incurs the configured 漏打 fine once. The player still chooses the discard. | Next discard decision, independent of 响应时间. |
| 响应时间 | Set the maximum time for an optional response in 游戏设置. Default 3 seconds. Allow longer study settings up to 60 seconds. Ordinary play continues automatically and never requires tapping 过. | Next response window. |
| 提示弹窗 | One switch covers 碰、吃、杠、胡 together. Only show actions allowed by the current ruleset. | Next decision window. |
| 老师提示 | Toggle dismissible in-game tips independently of call prompts and 复盘. | Immediately. |
| 复盘分析 | Toggle post-game teacher analysis and review chat independently of live tips. | Immediately. Turning it off preserves results, the local timeline and saved messages. |
| 报牌语音 | Choose 跟随玩法 or a fixed announcement voice independently of the interface language. 普通话 is the default and the fallback for missing audio. | From the next announcement. |
| 语音操作 | Enable [spoken commands](#spoken-commands) and choose a spoken language or dialect independently of bot speech and interface language. | Off by default. Show when the microphone is active. |
| 牌桌闲聊 | Allow occasional playful remarks from opponents. Off keeps spoken discards and 吃、碰、杠、胡 calls. | On by default. Switching off stops banter immediately. |
| 牌桌音效 | Adjust tile and table sounds independently of speech. | Immediately. |
| Tile animations | Toggle ordinary discard and rearrangement effects independently of the manual draw interaction. Keep the resulting positions and public action cues visible. | From the next action. |
| 视觉提示 | Toggle a brief seat label and a clear highlight on the latest public action. | From the next action. |
| 胡牌动画 | Toggle celebrations for 大牌 by any player. On by default and independent of 摸牌动画. | From the next win. The winning hand and score remain visible either way. |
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
- Cover each distinct [rule](rulesets.md#ruleset-selection) across the engine and playing model. The menu can offer a selection of regional rulesets. Use the [same Rust game engine](../engineering/architecture.md#shared-rust-engine) for player games and training self-play. Resolve the chosen rules into one effective ruleset used by every seat, puzzle, replay and evaluation for that game.
- For our trained opponents, use one generalist checkpoint per difficulty across all supported rulesets. Switching rulesets changes the rules supplied to the model and keeps the same weights. Test every available difficulty under each released ruleset.
- Before play, show the exact variant, permitted calls, winning conditions, scoring rules, and penalties.
- Apply the selected rules to all players, including computer opponents. The trainer must follow the same rules.
- Resolve competing calls, missed wins, and end-of-hand conditions according to the selected variant.
- After each hand, explain the outcome and each player's score change, including any penalties.

### 开局掷骰

Group 掷骰动画, 摸牌动画 and 胡牌动画 in 游戏设置 → 对局与操作 → 动画. Each switch is independent. For a ruleset with an opening roll, show the dice before the first draw. A click or Escape skips the animation. Resuming a game or using 悔棋 never rerolls the dice. The prototype uses a fixed example for 四川血战到底 and 日本立直.

### 摸牌动画

Use the draw itself as a small ritual. The prototype starts with this option off. It belongs in 游戏设置 → 对局与操作 → 动画.

- **On.** When the player owes a draw, start with a wide view of the remaining stacks. Pan along the 牌山 and zoom in on the next draw. Shorten the pan as the wall empties. With reduced motion enabled, show the final view immediately. The player can drag or click outside while the camera is moving. Keep the tiles face down. Drag the indicated tile onto either row of the hand. Reveal it only when the draw succeeds, at the far right. Missing the drop target or cancelling a gesture leaves the same tile available.
- **Off.** Automatically draw the same tile into the same rightmost slot. Preserve all other tiles in their current order in both modes.
- **Outside the window.** Clicking or tapping the backdrop or pressing Escape completes the same draw exactly once. The input cannot also select or discard a tile underneath. The player cannot skip the draw or become 相公.
- **Wall position.** Show the wall from the adjacent seat. For regular Sichuan draws, advance right to left, taking the upper tile before the lower one. If the upper tile is gone, expose the lower tile. The tile begins face down on the felt. Lift the near edge around the horizontal axis until the face is upright toward the player. Never swivel the face toward another seat.

### Center dial and actions

- Show 余牌 during the draw, including the remaining count in the wall close-up. Start the 出牌 countdown when the tile lands or immediately after 碰. Briefly show 轮到你出牌 at center. With 不限时, keep the remaining count visible.
- Use the same dial for 响应 while the discard is open, even when prompts are off. Pause both clocks in the teacher, settings, menus and background. Resume the remaining time when play continues. Rearranging or selecting tiles never resets the clock.
- Keep 碰、胡、杠、吃 in fixed positions above the hand with clear space from the discard pile. Omit a declaration only if the ruleset excludes it, such as 吃 in 四川血战到底. Leave buttons clickable even when the declaration would be a mistake. Add 过 during a response window. Only highlight legal opportunities when prompts are enabled. Revealed sets use short tooltips such as 碰, 明杠 or 暗杠.

### Practicing table procedure

Keep the hand size valid throughout play. Reject a discard before a required draw. A discard immediately after 碰 requires no ordinary draw. An attempt to end a turn while still owing a discard (漏打) must leave that discard due.

- On a committed violation or expiry of an enabled deadline for a required step, explain what was missed, apply the ruleset’s substantial 金豆 penalty once and show how play resumes. On 出牌 timeout keep the same discard due with the clock expired. Reopening the table, retrying, or rearranging cannot repeat that fine. 不限时 has no expiry. Never silently choose a discard for the player.
- Thinking time in untimed play, a cancelled gesture, a paused table and a stale input after 悔棋 carry no penalty. Passing an optional call follows the [call rules](#call-prompts-and-consequences).
- In the family’s 四川血战到底 practice game, apply a heavy penalty for 未打缺 when the other three players have won. At wall exhaustion, penalize unfinished players who have not reached 听牌 under [查叫](rulesets.md#sichuan-settlement-checks). Explain both outcomes in the score breakdown and 复盘.
- Show procedural mistakes and their 金豆 cost in evaluation. Preserve the first attempt for learning even when 悔棋 reverses the payment on the new branch.

### Playing for the final balance

In a 金豆 game, trained opponents must weigh each choice by its expected net 金豆 through final settlement. Near the end of 四川血战到底, a risky discard that keeps 听牌 can cost less on average than a safer discard that leaves the player paying 查叫. The same bot should be able to fold when the risk of 点炮 outweighs the benefit of staying ready. This judgment must work offline. 初学者 deliberately searches only its own hand and is exempt from strategic risk assessment. All seats still pay the same penalties.

Use the same comparison when teaching or grading a human. Explain the risk the player could see at the time. A player who made the better bet can still lose 金豆 on that hand. See the [last-discard example](../training/playing-model.md#the-last-discard).

## Bot voices and 大牌 animations

### Following the table by ear or by sight

When I’m busy arranging my tiles, I want to hear 对家打了六万 without having to look up. When I’m playing with sound off, a glance at the table should tell me the same thing.

| Event | What I hear | What I see |
| --- | --- | --- |
| A bot discards | The bot names the tile over a light tap on the table. | The tile lands in that seat’s discard area. An optional label shows “对家 · 六万”. |
| A player declares 吃、碰、杠 or 胡 | The acting player’s call, distinct from the discard announcement. | The acting seat and confirmed action, with any newly exposed tiles. |
| My turn begins | A recognizable turn cue, the same regardless of the strength of my draw. | My seat becomes active and the new tile is easy to locate. |

- Keep speech clear over tile sounds and celebrations. Preserve the order of quick exchanges such as “六万” followed by “碰”. Avoid overlapping announcements or stale speech after a takeback.
- Distinguish a declaration that already happened from a prompt telling me I can call. Respect the shared 提示弹窗 switch. Sounds, highlights and their timing must never hint at a disabled prompt.
- Check both experiences in playtests. With prompts and highlights off, can I hear 六万 in 普通话 and decide whether to 碰 while sorting my tiles? With speech and animations off, can I still follow a fast discard and 碰?

### 出牌语音

- When a bot discards, hear that player announce the tile as it lands on the table. Match the spoken tile to the public discard. Keep the tile visible and allow play to continue with sound off.
- **Core game.** Share one offline 普通话 MP3 pack across all bots, rulesets and interface languages. Switching to 日本立直 or changing the teacher language keeps the same spoken announcements.
- **Later add-ons.** Under 游戏设置 → 语言与声音 → 报牌语音, 跟随玩法 uses the selected ruleset’s regional voice. Examples include 四川血战到底 → 四川话, 武汉开口翻 → 武汉话, 贵阳捉鸡 → 贵州话 and 日本立直 → 日本語. Show the current match in the setting. A fixed voice stays selected across ruleset changes. Fall back to 普通话 for any missing pack or clip without overwriting the preference. Try distinct voices for 上家、对家、下家 so the player can tell who spoke.
- Only announce committed, visible discards. Never give away a concealed draw or a possible call. Keep voices available offline.

### Bot personality

Give each bot a consistent voice and a set of scripted reactions. Two bots can use the same playing model and sound like different people. One might laugh off a 放炮, while another gets increasingly exasperated after doing it twice in a row.

游戏设置 → 语言与声音 → 牌桌闲聊 controls all opponents together. Use occasional, lighthearted reactions to public events. Skip a remark if it would interrupt a tile name or a call. With 牌桌闲聊 off, opponents only announce discarded tiles and confirmed 吃、碰、杠、胡 calls. Preserve the selected 报牌语音 and volume.

### 大牌动画

- When 游戏设置 → 对局与操作 → 动画 → 胡牌动画 is on, celebrate a qualifying win by a human or bot as soon as the rules engine confirms it. Ordinary wins and wins with celebrations disabled go straight to the result. Show who won, the winning pattern and the scoring hand. Keep the score readable.
- Explore a different visual idea for each pattern. For 清一色, fan out the winning tiles in a single suit. For 七对, bring the tiles together in seven pairs. For 龙七对, highlight the four matching tiles as a dragon appears. These are creative directions for rulesets that recognize those patterns. Which wins qualify remains open.
- Allow skipping the animation. In 四川 variants where play continues after a win, finish or dismiss the celebration before the next timed decision. Show only tiles the rules have revealed.
- Play celebrations offline. Use [Lottie effects or an MP4 backdrop](../engineering/architecture.md#game-animation-and-voice-options). The game renders the winning tiles, localized pattern name and score.

## Opponent difficulty (required from the first playable version)

- Support mixed difficulty offline from the first playable version, including for the family’s 四川麻将 ruleset. Only bot seats have a difficulty selector. Changing one leaves every other seat unchanged.
- Prefer running every level locally. Offline play may have a lower maximum difficulty if the strongest opponent exceeds the device’s limits. Show which levels are available before the deal. Keep the same rules, information limits and grading criteria at every level. Stronger online opponents remain optional.
- Offer five levels in increasing order of strength — **初学者 → 筑基 → 心转手 → 上层 → 鬼神**. [初学者](../engineering/tree-search-bot.md) uses tree search. 筑基 is the generalist model once it [wins tournaments at a high rate](../training/playing-model.md#qualifying-for-筑基) against that bot on every supported ruleset. 心转手, 上层 and 鬼神 use [successively later self-play checkpoints](../training/playing-model.md#difficulty-from-self-play-checkpoints) of the same model. Reserve 鬼神 for demonstrated expert strength.
- Difficulty is the only dimension for choosing a [playing model](../training/playing-model.md#training-run-comparison). Trained bots read opponents from the current hand only. 初学者 ignores all discard history and builds toward a few likely winning patterns in its own hand. [Scripted personality](#bot-personality) affects voice lines and reactions only.
- Include 初学者 from the [first playtests](../engineering/methodology.md#play-and-test-the-game-before-training). Pair it with provisional opponents for mixed tables until trained levels are available.
- Verify each step up in difficulty through [model tournaments](../training/playing-model.md#tournament-scoring) under the chosen rules. Keep deals, scoring, information access and response windows identical across levels. Require a high [external tournament win rate](../training/playing-model.md#mac-mini-benchmarks) for 鬼神. Report movement-enabled and equal-evidence results separately.
- Keep coaching independent of opponent strength. A beginner should get the strongest available analysis even when playing against beginners.

## Tile handling

**Gesture control is a core part of play.** Players should be able to arrange, discard and declare sets by moving the tiles themselves. Keep the choice of tiles and the decision to call in the player's hands.

- **Swipe up to discard.** Swipe a tile toward the center of the table to play it from either row, including the newly drawn tile. This works with 自动理牌 on or off.
- Dragging a tile to another slot within the hand, including the upper row, only rearranges it. Cancelling the gesture leaves the hand unchanged.
- With 自动理牌 off, show the opening hand in deal order. With it on, sort by suit and rank once at the opening deal.
- In both modes, place each newly drawn tile separately at the far right of the hand, on the lower row in a two-row arrangement. Preserve the player's tile order after draws, discards and calls. Keep exposed sets separate.
- In manual mode, tap a gap between tiles or drag up from it to split at that exact point. With two rows, tap a gap or pull the rows together to merge in order. Never create a third row. Starting in a gap must never discard a tile. Preserve the relative order of untouched tiles across draws, discards, and calls.
- Raise the selected hand tile without adding a glow or outline. Let discards land without a persistent highlight.
- Bots visibly organize their hands after draws. Keep familiar groups in place and insert a kept tile near its neighbors. The hand can start with any suit and retain that order for the hand. [Algorithmic bots](../engineering/tree-search-bot.md) always use automatic sorting. Give neural opponents [routine 理牌](../training/playing-model.md#tile-arrangement-input-and-output) after a draw. Any active player may rearrange between other players’ moves without taking the turn. Only advanced trained opponents may occasionally arrange to mislead. Turning off 对手观察理牌 removes access to other seats’ movements while preserving each bot’s own actions.
- For example, a bot that keeps 五万 can tuck it between 四万 and 六万 while throwing 一筒. If it throws the 五万 straight back, leave the hand alone. A well-organized hand needs no artificial shuffle.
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

The microphone beside the sound button switches the same 语音操作 preference as 语言与声音. Show whether the microphone is actively listening, muted or unavailable. The browser prototype starts with the microphone off. It uses on-device Mandarin recognition when available. A final command applies only to the active decision. Ignore delayed results after a pass, a draw, a menu change or 悔棋.

Let players call out a move as they would at a real table. Limit recognition to **出牌、碰、杠、吃、胡**. Support a small set of Chinese dialects and Japanese. The proposed Chinese starting set includes 普通话 and 四川话. The same 普通话 bot clips can play regardless of the player's spoken language. Voice input does not depend on producing localized bot voices.

- Say “三万” on your turn to discard 三万. A clear, unambiguous command needs no extra tap. If the choice matters, such as a red or ordinary five, let the player pick the intended tile.
- Say “碰”, “杠”, “吃” or “胡” to declare the action. If the call needs a choice of tiles, use the same selection controls as a manual call. Never choose a sequence for the player.
- Follow the usual [call rules](#call-prompts-and-consequences), including deadlines, disabled prompts and penalties. Unclear speech leaves play unchanged. A clearly declared illegal call follows the same rules as a manual one.
- Keep touch and mouse controls available. Exclude dictation, settings and 悔棋 from game commands. [Spoken teacher chat](future-ideas.md#could-i-talk-to-the-teacher-while-looking-at-my-hand) is a separate future feature.

## Call prompts and consequences

- With 提示弹窗 on, offer legal 碰, 吃, 杠 and 胡 actions and let the player choose a combination or pass. Include 杠 and 自摸 on the player's own turn. A prompt never declares a call or a win.
- **Pause before drawing.** Once an opponent’s discard is visible, reserve the configured response window for each active human responder. Hold the next draw even if a bot is ready immediately. Accept calls supported by the ruleset, including 明杠. A player can end their own wait with a call or optional 过. Silence counts as 过 at expiry. Never require tapping 过 to continue.
- With prompts off, offer the same time even when no claim is legal. With prompts on, highlight legal choices within the same window. Never let the next draw or its animation begin until all replies or expirations and competing claims have been resolved. A stale response cannot target a later tile. See [practice timing and edition differences](rulesets.md#when-a-discard-can-be-claimed).
- In manual practice, recognizing an opportunity is part of the exercise. Bots receive legal choices and [penalized attempts](../engineering/game-engine.md#attempts-and-legal-moves) through the same engine. A bot can strategically pass or mistakenly call 碰 on its own turn. Apply the same penalty and recovery as for a human. Never manufacture missed calls to mimic human inattention.
- Keep manual controls available. With 提示弹窗 off, give no clue through highlights, sound, vibration, button state or timing.
- **Valid call** — Let the player choose which tiles to use if multiple combinations are legal. Apply the ruleset's call priority.
- **Missed call** — Continue play when the window closes. Apply any missed-win restrictions under the selected ruleset.
- **Illegal call** — Allow the declaration, explain why it was illegal, and apply the penalty shown before play. Apply the [practice ruling table](rulesets.md#required-steps-and-violations). An invalid response forfeits the claim. A false declaration on the player’s own turn preserves the outstanding discard.

## 牌型练习

Open this tab directly from the main navigation on every platform. Start with the family’s 四川麻将 ruleset. Show the active rules and let the player choose a topic or resume where they left off. Allow untimed practice offline from the first launch with loaded assets.

| Topic | What the player does | What the answer shows |
| --- | --- | --- |
| 认识牌型 | Pick a pattern from a visual guide, then mark the groups in a hand. Start with 顺子、刻子、杠、对子 and the role of the 将牌. | Show one worked example and a near miss. Highlight each group in a separate copy of the hand. Accept every valid grouping. |
| 认番型 | Identify the scoring patterns in a completed hand. Introduce examples such as 七对、碰碰胡 and 清一色 when the ruleset supports them. | Show the matching tiles, requirements, compatible combinations and actual score under this ruleset. Explain why a tempting answer fails. |
| 胡什么 | Select every winning tile from a tile palette or choose 没听牌. Progress from 单钓、嵌张、边张 and 两面 to 多面听. | Mark correct, missed and extra selections. Tap a winning tile to insert it into a copy and see how the groups change. Distinguish 自摸 from 接炮 and show visible copy counts. |
| 打哪张（何切） | Choose a discard for a stated goal, starting with “打哪张能听牌？” and “打哪张听牌后可胡的未见张数最多？” | Compare the player's choice with all tied best choices. Show each resulting wait and remaining unseen copies. Keep the scope of the conclusion tied to the question. |

- Let the player try a worked example before the first question. Provide optional hints, explicit submission, 重试, 再来一道 and a 错题本. On retry, preserve the first attempt. Offer a different hand that tests the same idea.
- Keep the hand visible when opening **问老师**. Support follow-up questions about the puzzle, including why an answer fails and what changes if one tile moves. Mark help received before submission as assisted.
- Generate and check [puzzle answers](../engineering/architecture.md#offline-puzzles) locally with the rules engine. A disconnected teacher must leave solving, grading and worked answers available.
- Save first-attempt accuracy by topic and ruleset, hints, retries and missed patterns locally. Export attempts with the rest of the history. Keep puzzle results separate from game calibration, player tiers and reserved assessment hands.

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
- **Track progress.** Update the score after each eligible game. Show the starting score, current score, trend, tier changes and the skill most worth practicing. Let players progress from 初学者 through 筑基 and 心转手 to 上层 while using the teacher. Keep player tier independent of the selected opponent difficulty.
- **Count the player's own decisions.** Record the first choice before feedback. Reading a tip earns no points and costs none. A replacement after 悔棋 cannot erase a mistake or earn extra credit. Label games where the player used coaching.
- **Keep progress on this device.** Save calibration progress, game history and tier changes locally for each player and ruleset. Restore them after a restart and show them offline without a login. Switching rulesets and switching back must preserve both histories.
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

- Automatically record every player game locally, including those played offline, without coaching or with 神视角. Keep original decisions when players use 悔棋.
- In **对局复盘**, mark unfinished games **进行中** and offer **继续对局** on each. Restore the selected game’s ruleset, opponents, balances, wall, active branch and pending decision. Browsing earlier turns leaves the resume point intact. Resuming works offline with 复盘分析 disabled.
- Completed games open in [复盘](#post-game-review-复盘). Use 悔棋 to explore another continuation without changing the settled result.
- Use the [same game history format](../engineering/game-history.md) for player games, training self-play and evaluation matches. Open a saved game at a specific hand or decision, step through it from a seat’s perspective and inspect the original arrangements in developer view.
- Keep player histories on the device. Playing the game does not submit records for model training.

## Export for analysis

- Offer **导出数据** from the progress screen, including during calibration. Default to the current player’s entire saved history across rulesets. Allow filtering by ruleset and date range. Show the selected dates and game count before saving.
- Create a ZIP locally. Include spreadsheet-ready CSVs for games and rating history, detailed JSON Lines records for the player's view of each game, decisions, coaching, puzzles and assessments, and a data dictionary. Use stable IDs to join records. Include the baseline and scoring versions needed to interpret the results.
- Make it possible to answer “Did I get better at calls after the teacher pointed them out?” Include the original choice, feedback timing, whether the player opened the tip, any replay, the grade and the reason for including or excluding it. Separate coached play from unassisted tests.
- Let the player save the file offline using the platform’s file picker or browser download. Never upload it automatically. Exclude credentials, other profiles, concealed opponent tiles and future draws. Cancellation or a failed export must leave the history intact.

## In-game trainer

1. **Offer a tip selectively.** After the response window closes, show a small dismissible notification only for a clear, useful teaching point. Ordinary moves pass silently. Keep playing until the player taps. An ignored topic uses no LLM tokens. Follow the [teacher criteria](teacher-agent.md#live-tip-thresholds).
2. **Tap to chat.** Tapping a qualifying tip pauses the table, opens a chat popover over the visible hand and requests the LLM explanation. Let players scroll, interrupt a reply, ask follow-ups and challenge the explanation.
3. **Close the popover.** Keep 悔棋 visible in the 老师提示 header beside the close button. It restores the position before the reviewed decision. Disable it at the start of the available history. Keep the table paused until the player chooses. Closing live chat leaves the table paused for 继续游戏 or 悔棋. Continue preserves the move and resumes the remaining time.
4. **Return later.** Save the thread with the decision. If chat fails, the player can still close it and choose locally.

### Feedback

- Let the player commit to a decision before giving feedback. Compare it with a plausible alternative using only information available at the time.
- Use [structured analysis and open conversation](teacher-agent.md#structured-analysis-and-open-conversation) for both live tips and 复盘. Start with a short explanation of what changes between the two moves and one thing to look for next time. Let the player ask free-form questions, close at any time and resume the thread later.
- Allow **50 rounds during play** and a separate **100 rounds in 复盘** per game. Keep both [conversation limits](teacher-agent.md#conversation-limits) adjustable for cost control. Players can ask “如果那巡摸到的是五万，没摸到三万，我该怎么打？” and continue exploring that hypothetical in the same thread.
- Distinguish facts, estimates and personal advice. The teacher can confidently say “我会这样打” and explain why even when neither move has a statistically proven advantage. Only formal grades and quantified claims require their respective evidence checks.
- Skip unsolicited tips when the teacher lacks a specific lesson or a clear view. When asked about a [神之一手](teacher-agent.md#making-sense-of-神之一手), the teacher must be able to use the playing model’s decision data to offer a plausible interpretation, label speculation and discuss alternatives. Never judge a decision by what happened on the next draw.
- **Hand analysis (手牌)** — Identify useful groups, incomplete sets, and draws that would improve the hand.
- **Winning tiles (听牌)** — When reviewing a wait, identify every tile that could complete a legal win and distinguish self-draw-only wins.
- **Opponent analysis (弃牌)** — After a committed decision, show the teacher’s [live estimates and confidence](teacher-agent.md#live-estimates-and-post-game-facts) for each relevant opponent. Explain which visible clues suggest 听牌, likely waits or danger from a particular discard. Show “证据不足” when the evidence is weak.
- **Discard review** — Compare the chosen discard with an alternative. Explain the trade-off between improving the hand and dealing into an opponent's win (放铳).

## Post-game review (复盘)

- With 复盘分析 enabled, open teacher analysis from results or a saved game, even if live tips were off. When disabled, skip new post-game analysis and chat requests. Keep final scores, saved messages and the hand-by-hand replay available. Neither teacher switch disables local scoring or 悔棋.
- Open with a structured game summary. Select any finding to see the relevant turn and ask about it without restating the position. Keep whole-game questions like “我这局最大的问题是什么？” available. For “当时不碰会怎么样？”, compare alternatives using the original rules and information available then.
- After final settlement, let any player toggle **当时视角 / 神视角** at the same turn. Reveal the hands of all starting seats and compare the saved live estimate with the exact 听牌 status, legal waits, tile counts and recorded payments. Let players ask the teacher where the read went wrong. Preserve the original grade and skill score.
- Only for a four-seat starting roster, offer [四家复盘](teacher-agent.md#四家复盘). Three-seat games retain ordinary seat-by-seat review. Four teachers independently assess the same moment from their respective seats. The lead teacher can inspect all starting seats’ hands and the recorded 牌山, play out alternatives and explain where the four reads diverged. Keep the turn open in chat so the player can question a read, [change a concealed hand](teacher-agent.md#when-a-win-looks-like-cheating), replay the decision and ask about the result without restating the setup. Keep hypothetical branches distinct from the original game.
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
- Consider charging for [拍照问牌](future-ideas.md#1-拍照问牌) per assisted turn. Charge once on delivery of the recommendation, with retakes and retries included. Leave the price open.
- Keep the teacher interactive under any future pricing model. The opening explanation, follow-up questions and replay experiments belong in one conversation. Leave teacher pricing open. A separately priced 悔棋 remains an idea.
- Require connectivity for purchases. Skip a separate game login wherever permitted. Players may need to authenticate with their payment provider.
- A cancellation leaves play unchanged. Recover an interrupted purchase without charging twice. No subscription, prepaid balance or virtual currency.

## Fair play and the 牌山

- **Fix the wall before play.** At game creation, shuffle the entire 牌山 before dealing a single tile. In a multi-hand match, each new hand starts with its own complete, fixed wall. Never pick, swap or reroll a draw in response to a player’s hand, skill, difficulty setting, winning streak or coaching use.
- **Keep the same wall through 悔棋.** Resuming or repeating the same moves gives the same draws. A different 碰 can change who draws next. A 杠 can trigger a replacement draw. Both follow the ruleset and consume tiles from the original wall.
- **鬼神 has the same information as a human in that seat.** This applies during [training](../training/playing-model.md#fair-play-in-self-play), evaluation and ordinary play. The [Rust engine enforces visibility](../engineering/game-engine.md#seat-access-and-bot-inputs) for each recipient. 东 sees 西’s public actions even on 西’s turn and has no way to query 西’s private hand. A bot can infer that 对家 is waiting for 三万 from visible play. It cannot inspect 对家’s concealed tiles or look ahead in the wall. Difficulty changes playing strength only.
- **Players must be able to question a win.** If a fair 神之一手 leaves the player thinking “它肯定看了我的手牌” after review, the trainer has failed to earn their trust. After settlement, let them revisit the decision from the bot’s seat with their own hand hidden, explore [how the move could make sense](teacher-agent.md#when-a-win-looks-like-cheating) and challenge the explanation. Keep seat replay available offline.

## Behaviors the game must prevent

- **Respect manual sorting** — Never reorder the player's hand while 自动理牌 is off.
- **No autoplay** — The trainer must never move tiles, discard, or declare a call for the player.
- **Respect prompt preferences** — Only enabled call prompts may reveal a live opportunity. The teacher must never reveal one through a tip or its timing.
- **Protect live decisions** — Bots, live coaching and decision grades use only the relevant seat’s evidence at that turn. A developer reveal never changes those inputs. The post-game teacher can discuss verified facts from 神视角 separately.
- **No false certainty** — Never present an inferred concealed hand or wait as a known fact.

## Developer view (神视角)

- In local practice, bot matches and saved replays, toggle 神视角 to reveal all starting seats’ hands. Keep every tile in its actual row and position so the viewer can follow a draw, rearrangement, call or discard. Leave the wall hidden.
- Pause at a decision and switch between all starting seats’ hands and any individual seat’s view at the same moment. Step through the action to see what each opponent could infer. Clearly label the current view.
- During live play the reveal affects only the viewer. Bots still play with their usual information. The transparent tile variant has its own rules for what the seats can see.
- Keep unassisted assessments closed to developer views. Mark live human games that use the reveal as practice, even after switching back. Keep them in local history and exclude them from calibration and skill scores. Inspecting an already completed replay preserves its original result and rating.

## Experimental options

- **对手观察理牌** (default off) — Let the player choose before a game whether computer opponents can use other players’ visible tile positions and movements.
- **Off** — A computer opponent can still track discards and calls in order, but receives no row, position or rearrangement information.
- **On** — A computer opponent can also see where opponents insert, move and remove tiles. Concealed faces stay hidden.
- Both settings respect the player’s 自动理牌 and tile animation preferences.

### Transparent tiles (optional game mode)

- Proposed ruleset for four-player riichi — Make three of each tile’s four copies transparent. Everyone can read transparent tiles in a hand. Only the holder can read the remaining opaque tiles.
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
- Which exact rule editions and regional rulesets should ship for each of the four families?
- Which Chinese dialects and regional tile names should [spoken commands](#spoken-commands) recognize?
- Which provisional practice fines and recipients should the family keep? For the family’s 四川 ruleset, how are 花猪 and 查叫 priced and do they stack?
- Should the browser game also launch from a cold start without a connection?
- If we decide to monetize, what should the base game and a single 悔棋 cost?
