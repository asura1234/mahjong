# Developer infrastructure

Give developers, coding agents and CI two commands at the repository root. **`./run` manages builds, running apps and logs. `./test` runs scripted tests or drives a running app in Mahjong terms.** The responsibilities are requirements. The app workflows below are proposals for implementation.

## Available today

Run these commands at the repository root with Python 3.11+, Rust, Node 22+ and pnpm 10 installed. `./test lint`, `./test unit` and `./test coverage` are change-aware by default (comparing against `merge-base(origin/main, HEAD)` plus staged, unstaged and untracked files, falling back to all domains if the base ref is unavailable) and accept `--all`, `--rust-only`, `--ts-only`, `--python-only` and `--base <ref>`.

| Command | Behavior |
| --- | --- |
| `./run build [engine]` | Build the headless Rust workspace in release mode and print the `mahjong-bench` path without launching it. Use `--debug` for a debug build. |
| `./test lint` | Check affected Rust (rustfmt, strict lib/bin Clippy, all-target Clippy, 800-line file cap), TypeScript (`tsc --noEmit`, ESLint anti-slop & modular import boundaries, `knip` dead-code check, 800-line prod file cap) and Python syntax gates. Limits and allowances live in `.mahjong/lint-policy.toml`. |
| `./test unit` | Run affected Rust workspace tests (`--release` optional), TypeScript Vitest tests (`vitest.coverage.config.ts`) and four Python unittest suites. |
| `./test coverage` | Enforce the 70% aggregate production Rust line floor (LLVM) and 90% per-file TypeScript floor (Vitest V8) configured in `.mahjong/coverage-policy.json`. Install Rust LLVM tools with `rustup component add llvm-tools-preview`. |

Coverage counts each executable source line once, excluding tests and the verification crate. The gate removes inline test modules and helpers from LLVM’s line records and writes per-file and per-crate results to `temp/coverage/summary.json`. Three parallel batch tests run separately in release mode because LLVM counters can trigger the worker watchdog. They must pass and contribute no coverage.

Web, macOS, Windows, Android and iOS builds, scripted UI regressions and gesture commands are still planned.

## Two ways to test the app

See [how we test](methodology.md#how-we-test) for when to use each workflow and where Dylan’s occasional manual checks fit.

| Workflow | Who drives the app | Who checks the result |
| --- | --- | --- |
| [Automated CI regression](methodology.md#monorepo-and-ci) | `./test regression` runs test scripts from fixed fixtures, locally or on the CI machine. | Explicit assertions determine pass or fail. No agent or live model call is involved. |
| [Agent-driven QA](methodology.md#pre-merge-feature-qa) | Following the [`e2e-test` skill](#e2e-test-skill), the agent starts the requested target with `./run` and drives that instance with `./test`. | The agent compares visible results against expectations and returns a structured HTML report. |

**One CLI across platforms.** The session identifies the target. Commands, arguments, result fields and errors stay the same across web, Electron and mobile. The agent never needs to choose a driver, write selectors, calculate coordinates or manage an automation session. If a device cannot perform a gesture, return an explicit unsupported result.

**Proposed implementation.** Both modes share TypeScript helpers for fixtures, table inspection, gestures and evidence capture. Keep Playwright and Appium behind platform adapters. [Saving a QA session](methodology.md#saved-qa-cases) does not automatically enroll it in CI.

## Scripted regression runs

Use the same commands in GitHub Actions on the Mac mini and in a local shell to reproduce a failure.

```sh
./test regression --target web
./test regression --target macos
./test regression --target web --case manual-sorting
```

The command starts an isolated app session for the selected target, runs the requested scripts, reports the results and closes its own session. It needs no existing interactive session. Return a nonzero exit status for failed assertions, setup failures or a requested case that could not run. Print paths to the report and any failure traces, screenshots and logs. Use the same interface on mobile with a device selector when needed.

## e2e-test skill

Keep the skill short. Include [one worked example](#a-qa-session) and the reporting instructions. Keep the command reference in the CLI so new gestures do not require rewriting the skill.

- Run `./test --help` to discover commands and `./test discard --help` for a command’s arguments, examples and limitations. Help must work before launching the app.
- Write or load the [QA cases](methodology.md#pre-merge-feature-qa) before execution. Record the expected visible result for each important step.
- Start the requested platform with `./run start <target>`. Wait for the app to be ready and use the returned session ID for every command and log capture in that run.
- Inspect the numbered hand with `./test --session <id> inspect`. Execute the written steps using [Mahjong commands](#mahjong-commands) against that session. Each gesture goes through the real UI. Compare the observed hand, discard pile, prompts and turn with expectations. Capture evidence when something differs. Keep exploratory steps separate from the original case.
- Fill in the [shared HTML template](#html-qa-report) and return a link to the completed report, including any cases the agent could not finish. Scripted CI runs independently of the skill.

## HTML QA report

Use one template for agent-led QA across all targets. A reviewer should be able to identify a failure in the summary, open the failing step and reproduce it without reading the agent’s chat.

| Section | Contents |
| --- | --- |
| Run summary | Feature, build or commit, time, tested targets and counts of passed, failed and untested cases per target |
| Case | ID, title, target and device, fixture, rules, settings and starting state |
| Steps | Player action, exact `./test` command, expected result, observed result, status and links to supporting evidence |
| Findings | First failing step, shortest known reproduction, and reasons for any untested steps or targets |

Count a case as passed only when every required result was observed. A confirmed mismatch fails the case even if later steps are untested. If a gesture is unsupported or observation is incomplete, mark the affected steps untested and explain why. Keep results separate by target.

**Proposed output.** Save `tmp/qa/<run-id>/report.html` with relative links to screenshots, traces and relevant log excerpts in the same run folder. A reviewer can open the report offline or move the whole folder. Use a fresh folder for each run so a rerun preserves the original failure.

## A QA session

Suppose a player reports that swapping two tiles sometimes discards one. Start with [a written case](methodology.md#pre-merge-feature-qa) and a known hand with 自动理牌 off, no open overlays and the player ready to discard.

```sh
./run setup
./run start web --session swap-web
./test --session swap-web load manual-sorting
./test --session swap-web inspect
./test --session swap-web swap 1 3
./test --session swap-web discard 4
./run logs swap-web
```

The fixture starts with 一万, 二万, 三万 and 六万 in the first four positions. After the swap, expect 三万, 二万, 一万, 六万. The discard pile and turn should be unchanged. After the swipe, expect exactly one new 六万 in the player's discard pile. Inspect the visible result after each gesture. Repeat on macOS Electron or Android by changing only the launch target and session. A CI regression for this case would assert the tile order, turn and discard count in code.

## Setup and builds

Keep the standard [project build tools](methodology.md#monorepo-and-ci) behind a common command line. The same commands should work for a developer, a coding agent and the Mac mini runner.

| Proposed command | Responsibility |
| --- | --- |
| `./run setup` | Install and verify the required build and QA tools for this host. Ask the developer [how many worktrees to prepare](#worktree-setup) and install dependencies in each. |
| `./run setup android` | Install only the shared prerequisites and the selected target’s tools, including the automation driver. |
| `./run build macos` | Compile the shared Rust and TypeScript components and the target app. Print the output path without starting the app. |
| `./run start android --device <id> --session phone` | Build as needed, install or serve the development build, launch it and return a session handle once it is ready for commands. |
| `./run list` | List available devices and running development instances with their target, build, device or window and session ID. |
| `./run stop phone` | Stop only the selected development session and retain its logs. |

Use the same target names for setup, build and start. Follow the existing [platform tiers](methodology.md#platform-tiers).

| Target | Application | UI driver |
| --- | --- | --- |
| `web` | Standalone browser tab | Playwright |
| `macos`, `windows` | Electron desktop window on the corresponding host | Playwright with the Electron launcher |
| `android` | Android emulator or physical device | Appium |
| `ios` | iPhone or iPad simulator or physical device | Appium |

Report any missing host prerequisite, license acceptance, signing configuration or device authorization that setup cannot complete. Distinguish a target that is still a scaffold from a playable build. Keep model training infrastructure outside app setup.

### Worktree setup

During interactive setup, ask **How many development worktrees should I prepare? [8]** Pressing Enter on first setup creates eight numbered worktrees in addition to the main checkout. Follow the [persistent worktree workflow](methodology.md#persistent-worktrees).

**Proposed behavior.** Remember the chosen count on this machine. On subsequent runs, offer that count as the default, reuse existing directories and create only missing ones. A smaller count leaves existing directories and work intact. Keep the prompt out of target-specific setup and dependency checks during acquisition. For unattended setup, accept an explicit count such as `./run setup --worktrees 0` for a CI job that only needs its own checkout.

| Proposed command | Responsibility |
| --- | --- |
| `./run worktree list` | Show each directory, branch, availability and current task. |
| `./run worktree acquire feat/tile-gesture` | Reserve a clean directory and prepare the requested branch. Report when all worktrees are busy. |
| `./run worktree release 03` | Return `mahjong-03` to the pool after merge while preserving its dependencies and build caches. |
| `./run worktree refresh` | Refresh dependencies in idle worktrees and skip active ones. |

## Running instances and logs

Both tools must address the same instance across shell calls. Keep the connection to the running browser, Electron window or mobile app alive for the session. If only one instance is available, allow `./test swap 1 3` and `./test discard 4`. If several are running, require a selection. Never guess which agent’s window or device to control.

- `./run logs phone` collects available logs from the selected running instance without restarting it. Support instances launched manually when the host exposes their logs. `./run logs phone --follow` continues saving new entries until interrupted.
- Capture browser console messages and page errors, Electron main and renderer logs, or app-scoped device logs on Android and iOS. Include Rust and canvas diagnostics emitted by that build. Identify unavailable sources or missing earlier output.
- Save each capture under the project's Git-ignored `tmp/<session>/logs/` directory. Print the resulting path. Include timestamps, build, target and source so an agent can match an error to the gesture trace. Keep different sessions and captures separate.
- Keep credentials, microphone recordings, unrevealed tiles and shuffle seeds out of ordinary logs. Scope collection to the selected app. Use a disposable QA profile for fixtures.

## Mahjong commands

The agent specifies the intended action. The tool handles screen geometry, timing and platform input. Use one shared TypeScript implementation for interpreting commands and resolving targets.

| Proposed command | What happens on screen |
| --- | --- |
| `./test inspect` | Return the visible table, turn, prompts and numbered hand, with the separate draw identified. |
| `./test swap 1 3` | Exchange the first and third tiles through the same drag gestures available to a player. Preserve the order of the other tiles. |
| `./test move 2 upper:1` | Drag the second tile into the first slot of the upper row. |
| `./test discard 4` | Swipe the fourth tile toward the center of the table. |
| `./test discard drawn` | Swipe the separate draw, even if an identical tile is in the hand. |
| `./test screenshot` | Save the current view alongside the session logs and print its path. |

**Numbering.** Start at 1 and count the player's arranged tiles left to right, lower row first, then upper row. Skip empty slots and exposed sets. Address the separate draw as `drawn`. Resolve each command against the current displayed layout. Within a command, follow the selected tile copies even if intervening drags move them.

**Gesture delivery.** Use [the displayed canvas frame’s hit targets](architecture.md#visible-table-and-input-coordinates) and the current table bounds. For an insertion-based layout, a swap may take two drags. Re-read the layout between drags. Deliver each timed gesture through Playwright or Appium without a shell round trip between pointer events. Fixture loading may set up the game. Gameplay commands must go through the UI and leave the engine to decide the outcome.

**Result.** Return the session, requested action, before and after views and artifact paths in a form a script can read. If a target disappears, the turn changes before input, or the driver cannot deliver a gesture, report what happened and any partial movement. Never retry a potentially committed discard automatically. Successful input delivery alone cannot establish that the app behaved correctly.

## Recording and regression

Keep the high-level command alongside the [actual input trace](architecture.md#gesture-recording) when recording is enabled. A command can exercise the same intention on different screens. A recorded path can reproduce a particular failed drag or cancellation. Keep temporary evidence under `tmp/<session>/` until a case is deliberately [saved for later](methodology.md#saved-qa-cases). Only selected scripts with explicit assertions enter regression CI.
