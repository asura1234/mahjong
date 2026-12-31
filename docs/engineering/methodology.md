# How we work on Mahjong

**Current phase — Brainstorming and requirements gathering.** Dylan decides when to break the work up for parallel implementation. Until then, explore ideas, document decisions and flag conflicts that would change what we build. Leave milestones, task assignments, scaffolding and asset production for later.

Keep confirmed decisions distinct from proposals and experiments. When a decision changes, update the document that owns it and check the others for conflicting assumptions. The [goals](../goals.md) explain what success means. The [product requirements](../product/requirements.md) describe what players should experience. The [engineering design](architecture.md) describes how the pieces fit together.

When discussing a feature, ask “How could we [measure improvement inside the app](../goals.md#what-counts-as-success) on fresh hands without help?” Also ask “What makes players want to play another hand?” Use realistic Mahjong situations so skills can carry over to other tables. Building a general teaching platform for other games is outside the project.

## Agile development

**Agree on the goals, then learn from working software.** Before agents work in parallel, agree on the player experience, shared interfaces and decisions that affect more than one task. Leave room to discover edge cases during play. Requirements and architecture are living documents.

Once implementation begins, work in small, playable changes. Keep each PR focused on a coherent change that can be reviewed and tested together. Try each change at the table, compare the experience with the intended outcome and use what we learn to decide what to change next. When a decision changes, update the relevant document and share it with agents working on affected features.

| What playtesting reveals | How we respond |
| --- | --- |
| A drag to the upper row discards 六万 despite a clear requirement. | Reproduce the defect and follow the [test-driven fix workflow](#test-driven-bug-fixes). |
| A player speaks a discard while dragging another tile, and the expected outcome is unclear. | Save the example, agree on what the player should experience and document it before turning that expectation into an assertion. |
| A swipe works as specified but feels too sensitive during ordinary play. | Try an adjustment, play a few hands and revise the requirement if the experience improves. |

Keep useful examples as [saved QA cases](#saved-qa-cases). Add repeatable regression checks where they protect behavior we care about. A follow-up PR can reflect a product decision we learned to make by playing the game.

## Testing policy

**Default to end-to-end tests. Unit tests are the exception.**

### How we test

Automate most routine QA through two complementary workflows. Keep their results separate so a green regression suite cannot hide an untested new feature. Dylan supplements both with occasional hands-on checks.

| When | Who runs it | How we check the result |
| --- | --- | --- |
| Before merging a new player-facing feature | A coding agent follows the [written QA case](#pre-merge-feature-qa), launches the requested platform with `./run` and simulates gestures on the real UI with `./test`. | Compare each visible outcome with the expected behavior. Return a structured HTML report by target, including failures and untested steps. |
| On PRs and scheduled [CI runs](#monorepo-and-ci) | The Mac mini runs `./test regression` against established behavior. Developers can repeat the same scripts locally. | Explicit assertions decide pass or fail. Preserve the failing step and evidence for reproduction. No agent is needed. |
| Occasionally, at Dylan’s discretion | Dylan plays a few hands himself. | Check how dragging feels, whether the table is easy to follow and whether spoken calls sound natural. Personal sign-off is optional. |

For example, an agent can check that swiping 六万 produces one discard. A regression script can assert that the discard count increases by exactly one. Dylan might notice that the swipe feels too sensitive while rearranging tiles. If he can reproduce it, [record the gesture](#record-now-and-assert-later) and use it as a test case.

### Test selection

**Proposed coverage guideline.** Use 60–70% line coverage as a rough reference across the tests we can measure, including end-to-end tests. Keep it out of CI pass criteria. Use coverage reports to find untested behavior that matters to players. Never add tests just to reach a percentage or remove useful tests because coverage is already high.

- For engine behavior, prefer a complete hand or a saved position played through the real Rust engine. Use independently established expected results. A seeded replay can check every seat’s observations, legal moves and final payments in one run.
- Add a unit test only when a specific failure would be hard to expose, isolate or exercise efficiently through those paths. Explain that gap in the PR. Examples include a rare scoring boundary or a tie between simultaneous calls that requires many rule combinations.
- Skip tests that mirror implementation details, verify only mock calls or duplicate a scenario at every layer. During review, ask “What real mistake would this test catch?” If there is no clear answer, leave it out.

### Pre-merge feature QA

1. **Write the case first.** The coding agent describes the starting hand, settings, player actions and expected visible result at each important step. Derive expectations from the product requirements. Include a likely mistake or cancellation when relevant.
2. **Try it on the candidate build.** Follow the [`e2e-test` skill](infra.md#e2e-test-skill). Start an instance with `./run start <target>` and use `./test` to drive that same session. Inspect the table after each simulated gesture. For shared features, repeat the case on standalone web and macOS Electron.
3. **Report the result.** Return a completed [HTML QA report](infra.md#html-qa-report) using the shared template. Summarize the results by target in the PR and include the report as an artifact when available. Keep any untested cases visible.

For example, with 自动理牌 off, drag 六万 from the lower row to an open upper slot. Expect the tile to settle there with the turn unchanged. Start a second drag and cancel it. Expect 六万 back in the upper slot and no new discard. A successful command alone cannot establish either result.

Routine cases can stay in the PR. [Save selected cases](#saved-qa-cases) when the setup is hard to recreate or the interaction is worth revisiting. If a case exposes a bug, use the [test-driven fix workflow](#test-driven-bug-fixes).

### Saved QA cases

**At feature merge**, keep selected cases in the repo outside CI test discovery. Save the written steps, expected and observed results, platform and source PR alongside the starting fixture, gesture recording and [editable replay script](#record-now-and-assert-later). Verify that the case replays locally. Assertions can wait.

**After merge**, Dylan decides which saved cases to add to CI. For each one, review the expected behavior, add or check the assertions and verify repeatable playback before including it in the relevant Playwright or Appium regression suite. Other saved cases remain available for manual QA and debugging.

### Test-driven bug fixes

1. **Reproduce.** Save the shortest reliable example of the bug, such as a recorded gesture or a hand from a 牌谱.
2. **Red.** Before changing the implementation, assert the intended behavior and run the test. Confirm it fails for the reported reason.
3. **Green.** Fix the bug and rerun the same test without weakening its assertions.
4. **Refactor.** Clean up as needed, run the related scenarios and keep the regression test with the fix. For a [saved QA case](#saved-qa-cases), CI inclusion remains a separate decision.

For example, if dragging 六万 to the upper row discards it, replay the recorded drag. Verify that 六万 stays in the hand on the upper row, the discard pile stays unchanged and the same player still has the turn. A test that only checks whether the gesture handler ran would miss the bug.

## Play and test the game before training

**Build the playable game and fully test its rules before building the training pipeline.** The [shared Rust engine](architecture.md#shared-rust-engine) will decide what the model learns from every hand. A scoring bug could teach it to pursue the wrong strategy across millions of games.

- **Play complete games on web and macOS Electron.** Try each training ruleset against 初学者, our simple tree-search bot. For mixed tables, add a rule-based bot or an existing open-source model where its rules and license fit. We can playtest without training our own model.
- **Check every rule in each supported ruleset.** Write down expected outcomes independently of the engine. Test setup, draws, discards, competing calls, passes, timeouts, illegal declarations, penalties, wins, exhaustive draws, scoring and final settlement. Cover enabled and disabled rules and their interactions. Include the [cases that distinguish rulesets](../product/rulesets.md#tests-that-distinguish-the-rules).
- **Verify voice play in the first playable game.** Load the speech pack and disconnect the network. On web and macOS Electron, use a real microphone to [discard by name and declare 碰、杠、吃、胡](../product/requirements.md#spoken-commands) in hands that allow each action. With prompts off and bot speech on, answer a spoken discard before the window closes. Verify that the bot cannot trigger a move, the player's action counts once and the result matches manual play. Repeat online and check that recognition makes no network requests. Repeat on each mobile and desktop target as it becomes playable.
- **Exercise the engine beyond manual play.** Run [seeded tree-search games and independent fixtures](tree-search-bot.md#before-training) to catch lost or duplicated tiles, hidden information leaks, stuck turns and incorrect score transfers. Save failing hands as regression tests. Verify that saving, resuming, replaying and using 悔棋 restore the expected state.
- **Check fairness before training.** Record the complete wall before the deal in a test fixture. Replay identical actions after a restart and 悔棋, then branch with a 碰 or 杠. Check every draw against the original wall and the ruleset’s draw rules. Run the [hidden information checks](../training/playing-model.md#test-for-hidden-information-leaks) with the same visible history across different hidden deals.
- **Test the [牌谱 format](game-history.md) in the game first.** Record human and bot games from the first playtests. Reopen them offline, compare each seat’s view with 神视角 and verify the result without running the bots again. Use those same records to test each training backend later.

Once the game passes these checks, run headless CPU tables with batched inference. Before learning on any backend, replay verified hands and require exact agreement on observations, actions, events and balances after every step. Repeat when rules or backend change. An optional GPU simulator must pass the same tests.

## Platform tiers

When implementation begins, scaffold every supported platform. Use **standalone web and macOS Electron equally** for everyday development, debugging and automated QA. Both are also first-class targets for occasional manual playtesting. All targets share the same product goals.

| Tier | Platforms | Development and testing |
| --- | --- | --- |
| First class | Standalone web and macOS Electron | Build shared features for both from the start. Exercise the same hands in a browser and the installed Mac app. |
| Second class | Android | Use Android as the reference for React Native, touch controls and offline play. Share a signed APK directly with family. |
| Third class | Windows Electron, iPhone and iPad | Start with project shells, entry points and build configuration. Reuse the shared features as they become available. |

Working directly in the browser supports Dylan’s [web development goal](../goals.md#what-i-want-to-learn-by-building-it) and makes accidental dependencies on Electron easy to spot. Dylan can compare both builds on his Macs and serve the web app privately from the Mac mini.

## Design for every platform from the start

**Maximize code sharing across macOS, Windows, web, iOS and Android.** Design each feature once so that bringing another target online takes as little new code as possible.

Keep gameplay, feature behavior and tests in [shared code](architecture.md#application-layer). Isolate the parts that depend on a particular device or runtime. A useful design question is “If we added this feature to the iPad tomorrow, what would we have to rewrite?”

For example, a mouse drag and a finger gesture can both move a tile to the second row. The host normalizes the input. Shared TypeScript uses the [canvas renderer’s geometry](architecture.md#typescript-canvas-renderer) to choose the target and interpret the gesture. The canvas draws the preview. Rust validates and records the committed arrangement for replay.

Keep the UI around the table in React DOM on web and Electron and React Native on mobile. Share behavior through TypeScript. When reviewing code sharing, check which features require a second implementation and why.

For shared features, check both first-class targets and run the relevant shared tests. Record which platforms have actually been tested. When another platform becomes playable, reuse the same scenarios to verify its behavior.

## Build and test capacity

In Dylan’s previous setup, each of two M3 MacBook Pros had two build slots. Compiling, linting and running the app for tests together saturated the CPUs. Automated QA still consumes local compute, even when it saves human attention.

**Plan worktrees and CPU capacity separately.** Eight worktrees can hold eight tasks in progress while only a few run expensive checks. Use the M5 MacBook Pro and 24 GB M4 Mac mini for development. Reserve the 16 GB M4 Mac mini for CI.

**Proposed approach.** Share a limit on concurrent builds, lint jobs and UI test runs across all worktrees on each machine. Compare one and two concurrent jobs on a representative mix of PRs before trying higher limits. Measure completed checks per hour, time spent waiting and time spent running. Tune each machine independently.

If jobs regularly queue while CPUs are saturated, add Mac minis where the queue forms. Track development and CI separately so extra capacity goes to the work holding up merges.

## Persistent worktrees

**Decision.** Keep the main checkout for integration and a pool of numbered Git worktrees for parallel development. [`./run setup`](infra.md#worktree-setup) asks how many worktrees to prepare. The initial default is **eight**, named `mahjong-01` through `mahjong-08` alongside `mahjong/`. The main checkout is separate from that count.

Give each independent implementation task exclusive use of one worktree. Read-only reviewers can inspect the same changes without reserving another directory. Keep each directory and its installed dependencies across PRs so the next task can reuse the previous build.

1. **Acquire.** Reserve a free worktree in one operation so two agents cannot claim it together. Check for unfinished work, fetch the latest `origin/main`, create the task branch and synchronize any changed dependencies. Return the directory and branch to the agent.
2. **Develop and test.** Run [the app and QA commands](infra.md#a-qa-session) from that directory. Give each active worktree distinct ports, app profiles and session IDs so agents can run the same target concurrently.
3. **Release after merge.** Stop only that worktree’s running sessions and release its ports. Verify the checkout is clean and the branch has no unpreserved work. Detach from the merged branch and return the directory to the pool. If a task was interrupted or work remains, keep the directory reserved for recovery. Never discard edits to free a slot.

### What to share between worktrees

| Scope | Resources |
| --- | --- |
| Machine | Compatible toolchains and SDKs, pnpm store, Cargo registry, and Gradle dependency cache |
| Matching build configuration | Reuse compiled Rust artifacts and processed table assets only for matching inputs, toolchains and targets. |
| Individual worktree | `node_modules`, Rust `target/`, CMake build directories, app data, logs and QA reports |

Keep [setup](infra.md#setup-and-builds) idempotent. Check dependency manifests, lockfiles and toolchain versions before reusing an installation. Keep a clean-build option for diagnosing stale artifacts and periodically verify a clean build on the CI Mac mini.

## Monorepo and CI

**Decision.** Keep the game, teacher, training code and tests in one monorepo. Use one of Dylan’s Mac minis as the CI machine. Share the [setup and build commands](infra.md#setup-and-builds) between local development and CI. Keep the same test commands available locally.

**Run regressions with scripts and explicit assertions.** For both PR and scheduled runs, the Mac mini invokes [`./test regression`](infra.md#scripted-regression-runs) with the same target and case options available locally. It replays fixed inputs from a known starting state and checks the expected outcomes in code. No coding agent, Skydive session or live LLM call participates in execution or decides whether a test passes. Use recorded teacher replies for chat flows.

Agents can explore new features before merge, help write scripts and investigate a saved failure on request. Keep the failing assertion, fixture and trace available for local reproduction. A failed run does not automatically start an agent session.

Keep [teacher evaluation in Langfuse](../product/teacher-agent.md#evaluating-the-teacher) entirely outside CI. Dylan manually starts one benchmark per major teacher-agent iteration. CI only tests the chat workflow with recorded replies.

**Build tools.** Use [pnpm workspaces](https://pnpm.io/workspaces) for TypeScript, a [Cargo workspace](https://doc.rust-lang.org/cargo/reference/workspaces.html) for Rust. Keep platform builds in their standard tools and expose common tasks through short root scripts. Keep training archives, model weights and personal game histories outside Git.

- Run a [self-hosted GitHub Actions runner](https://docs.github.com/en/actions/how-tos/manage-runners/self-hosted-runners/add-runners) under a separate non-admin account. Restrict it to trusted changes throughout development and after open-sourcing. Keep untrusted contributions off the Mac mini. Use disposable test profiles and keep personal profiles, signing keys and teacher credentials inaccessible to CI.
- For frequent PRs, [cancel superseded runs on the same PR](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-workflow-concurrency). Run affected checks and a short Playwright regression suite on both first-class targets for game changes. Schedule the broader regression suite separately. If the machine also hosts checkpoint tournaments, schedule them outside CI runs. Leave CUDA checks to the training environment.

## End-to-end tests with Playwright

**Decision.** Use Playwright and TypeScript for repeatable UI regression tests on standalone web and macOS Electron. Run the same scenarios against both builds, each with its own launch and reset steps. Verify [Playwright’s experimental Electron support](https://playwright.dev/docs/api/class-electron) with the actual canvas surface early.

### Record now and assert later

Run captured pointer timelines directly against the TypeScript hit tester and gesture state machine with a virtual clock. Assert previews, cancellation, multi-touch ownership and exactly one final command. Keep end-to-end coverage for actual input delivery, accessibility and drawing on each host.

1. **Record.** Start recording in a development build, play normally and stop. Capture the starting position and the [input that reached the table](architecture.md#gesture-recording), including cancelled and unsuccessful attempts.
2. **Generate.** Produce an editable TypeScript Playwright script and a portable fixture. The script opens the position and repeats the inputs. It must run immediately without any assertions. Keep raw samples in the fixture so the script stays readable.
3. **Review.** Replay the script locally as often as needed. Add assertions by hand at the relevant steps. The observed behavior may be the bug. Never turn it into the expected result automatically.
4. **Save for reuse.** Follow the [saved QA case workflow](#saved-qa-cases). Regenerating a recording must preserve hand-written assertions. On failure, save the [Playwright trace](https://playwright.dev/docs/trace-viewer), screenshot and fixture reference for reproduction.

For example, record dragging 六万 to the upper row, then swiping it up. Later, add assertions after the drag that 六万 is in the upper row and the discard pile is unchanged. After the swipe, check that exactly one 六万 reached the discard pile and the turn advanced. Repeat with cancellation, a separate draw and 自动理牌 on and off where applicable.

Cover complete player journeys too. Miss a 碰, open a teacher hint, use 悔棋, try the call and reopen the saved game. Check that the original decision and retry survive and only the original counts toward the rating.

### Gesture QA cases

Use these cases to check [gesture handoff](architecture.md#gesture-ownership-and-handoff) before merge. Preserve useful examples through the [saved QA case workflow](#saved-qa-cases). Keep the order and timing of individual contacts when recording.

| Player action | Expected result |
| --- | --- |
| Drag one of two 六万 across the other copy and into the upper row. | The grabbed copy follows the pointer. The other stays in the hand and the discard pile is unchanged. |
| Delay the frame showing the first drop. Start dragging another tile, then deliver the first frame and its callback. | The first tile stays in its new row without snapping back or appearing twice. The second tile keeps following the pointer. |
| Resize the Electron window or move it between displays with different scales. Open a teacher tip over a tile, click the tip, then dismiss it and drag that tile. | The tip consumes the click. The [visible tile](architecture.md#visible-table-and-input-coordinates) matches the drag target. The table keeps drawing after old textures are released. |
| Leave 神视角 for a player's seat while a revealed frame is still in flight. | The previous view disappears immediately. No concealed face or hidden tile target returns when the late frame arrives. |
| During a two-tile call experiment, add a second finger mid-drag. Lift either finger early and move the remaining finger upward. | The tiles stay in place at handoff. No accidental discard or incomplete declaration occurs. A fresh gesture still works. |
| Start on a chat control and release over a tile. Then open a menu during a tile drag and release after dismissing it. | Neither release moves a tile. The preview clears and the active seat stays unchanged. |
| Let a response window expire with a partial selection, then release. Repeat with 悔棋 before release. | The timeout follows the ruleset. Neither late release changes the next turn or the restored branch. |

## Mobile end-to-end tests

**Decision.** Use Appium for mobile end-to-end tests, starting with Android and extending to iPhone and iPad. Use Playwright for web and Electron.

Write the mobile tests in TypeScript with [WebdriverIO](https://appium.io/docs/en/latest/quickstart/test-js/). Use Appium’s [UiAutomator2 driver for Android and XCUITest driver for iOS and iPadOS](https://appium.io/docs/en/latest/ecosystem/drivers/).

Share the starting hand, recorded input and expected outcomes across platforms. Give each runner its own launch, input and inspection code. Use accessibility identifiers for native controls. On the canvas table, map the recorded path to the device’s table bounds and use [touch actions](https://appium.github.io/appium-uiautomator2-driver/latest/reference/execute-methods/#gestures). Do not assume each drawn tile is a native view.

On an Android phone, replay a move between rows, a cancelled drag and a swipe to discard. Check the visible tile positions, discard pile and active seat. For multi-finger experiments, compare recorded contacts and lift order with physical input before relying on automation. The same [saved QA case policy](#saved-qa-cases) applies to mobile.

## What we test where

Use the [shared Rust engine](architecture.md#shared-rust-engine) to check rules, scoring and replay across gameplay and self-play. Run routine [model benchmarks](../training/playing-model.md#mac-mini-benchmarks) on the Mac mini independently of manual playtesting.

For example, to check a missed 碰, replay the same deal in the browser and Electron with prompts off and on. The legal options should stay the same. Listen to the discard, try responding, let the window expire and use 悔棋 to try again. Check that the first choice survives in the learning history.

Repeat these scenarios on Android using touch controls. Reuse the same hands on the remaining targets when their turn comes. Their relative order is open.

| Environment | What to try by hand |
| --- | --- |
| Standalone web | Resize the table and reload a save. Once assets and weights load, disconnect during a hand. Verify that bots, calls, 悔棋 and settlement still work. Reconnect and ask for a new explanation. |
| macOS Electron | Play full games, arrange tiles, follow calls by ear, open teacher chat, rewind and review saved games. |
| Android phone | Install the family APK directly. Play offline and try manual calls on a small screen. |
| Windows Electron on a rented cloud PC | Check installation, resizing, text scaling, Chinese and Japanese fonts, saves and exports. |
| iPhone | Try touch sorting, precise discards, interruptions and resuming a game. |
| iPad | Arrange two rows of tiles by touch and keep the table visible alongside teacher chat. |
