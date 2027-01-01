---
name: e2e-test
description: Run isolated, black-box parallel Web and macOS Electron E2E verification sessions for Mahjong using ./run, ./test gesture/inspect/logs commands, and shard-mergeable offline HTML reports.
---

# E2E Test (Web & macOS Electron)

Use this skill to verify user-visible behavior, Canvas 2D gestures, rules enforcement, visibility isolation, and structured logging across Web and macOS Electron in parallel without interfering with sibling sessions or the developer's active desktop window.

## 1. Provision Once

```sh
./run setup
```

`./run setup` is the single source of truth for Rust (`cargo`, `rustup`, `wasm32-unknown-unknown`, `wasm-pack`), TypeScript (`pnpm install --frozen-lockfile`, verifying Playwright and Electron binaries), WASM bundles, `qa-harness`, and Web/Electron builds.

## 2. Launch Isolated Parallel Sessions

Always give parallel sessions distinct `--session <id>` names. Ports, profiles (`temp/sessions/<id>/profile`), metadata (`temp/sessions/<id>/session.json`), and universal NDJSON logs (`temp/sessions/<id>/logs/events.ndjson`) are isolated per session.

```sh
./run start web --session qa-web --viewport 1440x900 --dpr 2 --json
./run start macos --session qa-electron --viewport 1440x900 --dpr 2 --json
./run list --json
```

- `macos` is an alias for `electron`.
- Electron QA sessions launch non-focus-stealing in the background so parallel windows do not hijack focus.
- Pass `--keep-profile` or `--profile <dir>` when testing restart persistence across `stop` + `start`.
- When `>1` session is active, omitting `--session <id>` fails nonzero by design to prevent targeting the wrong runtime.

## 3. Drive Black-Box QA Scenarios (Zero Backdoors)

All gameplay interactions drive real timed Playwright pointer/keyboard events against published Canvas hit targets and visible DOM controls. `--session <id>` is accepted either before or after `<subcommand>`:

```sh
# Deterministic fixture (with optional --seed / --preset) or SavedPosition JSONL setup
./test load manual-sorting --session qa-web --json
./test --session qa-electron load two-row-hand --seed 1002 --json
./test load multi-ruleset-smoke --preset mcr-144 --seed 1010 --session qa-web --json
./test load --position path/to/position.jsonl --session qa-web --json

# Read-only inspection & forbidden-copy / wire-JSON text audit
./test inspect --include-text --session qa-web --json
./test audit-text --session qa-web --json

# Real timed pointer & keyboard gestures
./test tap 1 --session qa-web --json
./test swap 1 2 --session qa-web --json
./test move 1 1:0 --session qa-web --json
./test split 5 --session qa-web --json
./test merge --session qa-web --json
./test drag-cancel 1 --to above-hand --session qa-web --json
./test drag-interrupt 1 --by settings --session qa-web --json
./test press-over-overlay hud-settings-btn --release-on-tile 1 --session qa-web --json
./test discard 1 --session qa-web --json
./test discard 1 --gesture swipe --session qa-web --json
./test swipe-discard drawn --session qa-web --json
./test draw-gesture cancel --session qa-web --json
./test skip-animation click --session qa-web --json

# HUD actions (including disambiguation modal options & cancel), navigation, timers, offline, settings, viewport, locale, god view
./test action pong --session qa-web --json
./test action disambiguation-option-0 --session qa-web --json
./test action disambiguation-cancel-btn --session qa-web --json
./test undo --session qa-web --json
./test view-mode god --session qa-web --json
./test view-mode seat --session qa-web --json
./test setting promptsEnabled true --panel table --session qa-web --json
./test setting feltColor "#1b4f5c" --panel table --session qa-web --json
./test setting tileBackColor "#245885" --panel table --session qa-web --json
./test viewport 1024x640 --dpr 1 --session qa-web --json
./test locale en --session qa-web --json
./test clock advance 3000 --session qa-web --json
./test network offline --session qa-web --json
./test screenshot --out temp/qa/run1/screenshots/web-table.png --session qa-web --json
```

### Mandatory Assertions
- `inspect`: verify `concealed_tiles` is strictly `null` for all opponent seats unless `god_view_open` is `true`, and `drawn_tile.row === 0` (lower row).
- `audit-text`: verify `ok: true` and `violations: []` (zero forbidden AI/model/acronym copy and zero wire-JSON or raw-handle leaks).
- `discard`: never auto-retry blindly if `status === "target_changed"`.
- `locale`: requires a screen with the Settings button (`home` or `table`, or open Settings modal); fast-rejects with `status: "rejected"` on screens like `setup`.

## 4. Inspect Universal NDJSON Logs

Both Web (`renderer`, `worker`, `browser-console`, `pageerror`, `cli`) and Electron (`main`, `preload`, `utility`, `renderer`, `browser-console`, `pageerror`, `cli`) write the exact same sanitized NDJSON schema to `temp/sessions/<id>/logs/events.ndjson`.

```sh
./run logs qa-web --min-level warn --tail 50 --json
./test logs qa-electron --source main,utility,pageerror --since 60s
./test logs qa-web --grep "discard" --limit 20
```

Verify zero `pageerror` entries and zero leaked concealed tiles, wall order, or shuffle seeds in ordinary logs.

## 5. Run Scripted Regression & Merge Offline HTML Report

```sh
./test regression --target web --out-dir temp/qa/run1 --json
./test regression --target macos --out-dir temp/qa/run1 --json
./test report \
  --inputs temp/qa/run1/shard-web.json temp/qa/run1/shard-electron.json \
  --out temp/qa/run1/report.html --json
```

## 6. Always Clean Up Sessions

```sh
./run stop qa-web --json
./run stop qa-electron --json
./run list --json
```
