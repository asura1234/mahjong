"""End-to-end proof tests for TypeScript tsconfig, ESLint anti-slop, modular boundaries, Knip, and Vitest coverage."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
import test_cli as cli

WORKSPACE_PACKAGES = (
    "ui-contract",
    "i18n",
    "engine-bridge",
    "game-storage",
    "game-store",
    "table-renderer",
    "table-gestures",
    "ui",
    "mahjong-app",
    "qa-harness",
)


def _create_isolated_workspace(tmp_root: Path) -> Path:
    """Create a temporary workspace mirroring root TS configs and node_modules without mutating repo state."""
    for filename in (
        "package.json",
        "pnpm-workspace.yaml",
        "tsconfig.base.json",
        "eslint.boundaries.mjs",
        "eslint.config.mjs",
        "knip.json",
        "vitest.coverage.config.ts",
    ):
        shutil.copy2(ROOT / filename, tmp_root / filename)

    (tmp_root / ".mahjong").mkdir(exist_ok=True)
    shutil.copy2(
        ROOT / ".mahjong/coverage-policy.json",
        tmp_root / ".mahjong/coverage-policy.json",
    )

    repo_nm = ROOT / "node_modules"
    tmp_nm = tmp_root / "node_modules"
    tmp_nm.mkdir()
    for entry in repo_nm.iterdir():
        if entry.name == "@mahjong":
            continue
        os.symlink(entry, tmp_nm / entry.name)

    return tmp_root


def _write(root: Path, rel: str, content: str) -> Path:
    path = root / rel
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content)
    return path


def _link_workspace_packages(root: Path) -> None:
    scope_dir = root / "node_modules" / "@mahjong"
    scope_dir.mkdir(parents=True, exist_ok=True)
    for pkg in WORKSPACE_PACKAGES:
        pkg_dir = root / "packages" / pkg
        if pkg_dir.is_dir():
            link = scope_dir / pkg
            if not link.exists() and not link.is_symlink():
                os.symlink(pkg_dir, link)


def _write_clean_monorepo(root: Path) -> None:
    """Populate a clean, compliant multi-package workspace covering every layer in the boundary matrix."""
    _write(
        root,
        "tsconfig.json",
        json.dumps(
            {
                "extends": "./tsconfig.base.json",
                "compilerOptions": {
                    "types": ["node"],
                    "paths": {
                        "@mahjong/ui-contract": ["./packages/ui-contract/src/index.ts"],
                        "@mahjong/i18n": ["./packages/i18n/src/index.ts"],
                        "@mahjong/engine-bridge": ["./packages/engine-bridge/src/index.ts"],
                        "@mahjong/engine-bridge/host": ["./packages/engine-bridge/src/host/index.ts"],
                        "@mahjong/game-storage": ["./packages/game-storage/src/index.ts"],
                        "@mahjong/game-storage/host": ["./packages/game-storage/src/host/index.ts"],
                        "@mahjong/game-store": ["./packages/game-store/src/index.ts"],
                        "@mahjong/table-renderer": ["./packages/table-renderer/src/index.ts"],
                        "@mahjong/table-gestures": ["./packages/table-gestures/src/index.ts"],
                        "@mahjong/ui": ["./packages/ui/src/index.ts"],
                        "@mahjong/mahjong-app": ["./packages/mahjong-app/src/index.ts"],
                        "@mahjong/qa-harness": ["./packages/qa-harness/src/index.ts"],
                    },
                },
                "include": [
                    "vitest.coverage.config.ts",
                    "packages/**/*.ts",
                    "packages/**/*.tsx",
                    "apps/**/*.ts",
                    "apps/**/*.tsx",
                ],
            },
            indent=2,
        )
        + "\n",
    )

    def pkg_json(name: str, deps: dict[str, str] | None = None, has_host: bool = False) -> str:
        exports: dict[str, str] = {".": "./src/index.ts"}
        if has_host:
            exports["./host"] = "./src/host/index.ts"
        data: dict[str, object] = {
            "name": name,
            "private": True,
            "type": "module",
            "exports": exports,
        }
        if deps:
            data["dependencies"] = deps
        return json.dumps(data, indent=2) + "\n"

    # 1. ui-contract (pure leaf)
    _write(root, "packages/ui-contract/package.json", pkg_json("@mahjong/ui-contract"))
    _write(
        root,
        "packages/ui-contract/src/constants.ts",
        "export const MAX_HAND_TILES = 14;\n",
    )
    _write(
        root,
        "packages/ui-contract/src/math.ts",
        (
            "export function clampIndex(value: number, upper: number): number {\n"
            "  if (value < 0) {\n"
            "    return 0;\n"
            "  }\n"
            "  if (value > upper) {\n"
            "    return upper;\n"
            "  }\n"
            "  return value;\n"
            "}\n"
        ),
    )
    _write(
        root,
        "packages/ui-contract/src/index.ts",
        (
            "import { MAX_HAND_TILES } from \"./constants.js\";\n"
            "import { clampIndex } from \"./math.js\";\n\n"
            "export interface TileSlot {\n"
            "  readonly index: number;\n"
            "}\n\n"
            "export function normalizeSlot(index: number): TileSlot {\n"
            "  return { index: clampIndex(index, MAX_HAND_TILES) };\n"
            "}\n"
        ),
    )

    # 2. i18n -> ui-contract
    _write(root, "packages/i18n/package.json", pkg_json("@mahjong/i18n", {"@mahjong/ui-contract": "workspace:*"}))
    _write(
        root,
        "packages/i18n/src/index.ts",
        (
            "import type { TileSlot } from \"@mahjong/ui-contract\";\n\n"
            "export function formatSlotLabel(slot: TileSlot): string {\n"
            "  return `slot-${String(slot.index)}`;\n"
            "}\n"
        ),
    )

    # 3. engine-bridge -> ui-contract (+ src/host -> node:*)
    _write(
        root,
        "packages/engine-bridge/package.json",
        pkg_json("@mahjong/engine-bridge", {"@mahjong/ui-contract": "workspace:*"}, has_host=True),
    )
    _write(
        root,
        "packages/engine-bridge/src/index.ts",
        (
            "import { normalizeSlot } from \"@mahjong/ui-contract\";\n"
            "import type { TileSlot } from \"@mahjong/ui-contract\";\n\n"
            "export function toEngineSlot(index: number): TileSlot {\n"
            "  return normalizeSlot(index);\n"
            "}\n"
        ),
    )
    _write(
        root,
        "packages/engine-bridge/src/host/index.ts",
        (
            "import path from \"node:path\";\n"
            "import { toEngineSlot } from \"@mahjong/engine-bridge\";\n\n"
            "export function resolveEngineSocket(baseDir: string, slotIndex: number): string {\n"
            "  const slot = toEngineSlot(slotIndex);\n"
            "  return path.join(baseDir, `engine-${String(slot.index)}.sock`);\n"
            "}\n"
        ),
    )

    # 4. game-storage -> ui-contract (+ src/host -> node:*)
    _write(
        root,
        "packages/game-storage/package.json",
        pkg_json("@mahjong/game-storage", {"@mahjong/ui-contract": "workspace:*"}, has_host=True),
    )
    _write(
        root,
        "packages/game-storage/src/index.ts",
        (
            "import type { TileSlot } from \"@mahjong/ui-contract\";\n\n"
            "export function serializeSlot(slot: TileSlot): string {\n"
            "  return JSON.stringify(slot);\n"
            "}\n"
        ),
    )
    _write(
        root,
        "packages/game-storage/src/host/index.ts",
        (
            "import path from \"node:path\";\n"
            "import { serializeSlot } from \"@mahjong/game-storage\";\n"
            "import type { TileSlot } from \"@mahjong/ui-contract\";\n\n"
            "export function storageRecordPath(baseDir: string, slot: TileSlot): string {\n"
            "  return path.join(baseDir, `${String(serializeSlot(slot).length)}.json`);\n"
            "}\n"
        ),
    )

    # 5. game-store -> ui-contract, engine-bridge, game-storage
    _write(
        root,
        "packages/game-store/package.json",
        pkg_json(
            "@mahjong/game-store",
            {
                "@mahjong/ui-contract": "workspace:*",
                "@mahjong/engine-bridge": "workspace:*",
                "@mahjong/game-storage": "workspace:*",
            },
        ),
    )
    _write(
        root,
        "packages/game-store/src/index.ts",
        (
            "import { toEngineSlot } from \"@mahjong/engine-bridge\";\n"
            "import { serializeSlot } from \"@mahjong/game-storage\";\n"
            "import type { TileSlot } from \"@mahjong/ui-contract\";\n\n"
            "export function commitSlot(index: number): { readonly slot: TileSlot; readonly payload: string } {\n"
            "  const slot = toEngineSlot(index);\n"
            "  return { slot, payload: serializeSlot(slot) };\n"
            "}\n"
        ),
    )

    # 6. table-renderer -> ui-contract ONLY
    _write(
        root,
        "packages/table-renderer/package.json",
        pkg_json("@mahjong/table-renderer", {"@mahjong/ui-contract": "workspace:*"}),
    )
    _write(
        root,
        "packages/table-renderer/src/internal.ts",
        (
            "import type { TileSlot } from \"@mahjong/ui-contract\";\n\n"
            "export function formatRenderSlot(slot: TileSlot): string {\n"
            "  return `render:${String(slot.index)}`;\n"
            "}\n"
        ),
    )
    _write(
        root,
        "packages/table-renderer/src/index.ts",
        (
            "import type { TileSlot } from \"@mahjong/ui-contract\";\n"
            "import { formatRenderSlot } from \"./internal.js\";\n\n"
            "export function renderSlot(slot: TileSlot): string {\n"
            "  return formatRenderSlot(slot);\n"
            "}\n"
        ),
    )

    # 7. table-gestures -> ui-contract ONLY
    _write(
        root,
        "packages/table-gestures/package.json",
        pkg_json("@mahjong/table-gestures", {"@mahjong/ui-contract": "workspace:*"}),
    )
    _write(
        root,
        "packages/table-gestures/src/index.ts",
        (
            "import { normalizeSlot } from \"@mahjong/ui-contract\";\n"
            "import type { TileSlot } from \"@mahjong/ui-contract\";\n\n"
            "export function targetGestureSlot(index: number): TileSlot {\n"
            "  return normalizeSlot(index);\n"
            "}\n"
        ),
    )

    # 8. ui -> ui-contract, i18n ONLY
    _write(
        root,
        "packages/ui/package.json",
        pkg_json("@mahjong/ui", {"@mahjong/ui-contract": "workspace:*", "@mahjong/i18n": "workspace:*"}),
    )
    _write(
        root,
        "packages/ui/src/index.ts",
        (
            "import { formatSlotLabel } from \"@mahjong/i18n\";\n"
            "import type { TileSlot } from \"@mahjong/ui-contract\";\n\n"
            "export function renderSlotBadge(slot: TileSlot): string {\n"
            "  return `[${formatSlotLabel(slot)}]`;\n"
            "}\n"
        ),
    )

    # 9. mahjong-app -> composition facade
    _write(
        root,
        "packages/mahjong-app/package.json",
        pkg_json(
            "@mahjong/mahjong-app",
            {
                "@mahjong/ui-contract": "workspace:*",
                "@mahjong/i18n": "workspace:*",
                "@mahjong/engine-bridge": "workspace:*",
                "@mahjong/game-storage": "workspace:*",
                "@mahjong/game-store": "workspace:*",
                "@mahjong/table-renderer": "workspace:*",
                "@mahjong/table-gestures": "workspace:*",
                "@mahjong/ui": "workspace:*",
            },
        ),
    )
    _write(
        root,
        "packages/mahjong-app/src/index.ts",
        (
            "import { toEngineSlot } from \"@mahjong/engine-bridge\";\n"
            "import { serializeSlot } from \"@mahjong/game-storage\";\n"
            "import { commitSlot } from \"@mahjong/game-store\";\n"
            "import { formatSlotLabel } from \"@mahjong/i18n\";\n"
            "import { targetGestureSlot } from \"@mahjong/table-gestures\";\n"
            "import { renderSlot } from \"@mahjong/table-renderer\";\n"
            "import { renderSlotBadge } from \"@mahjong/ui\";\n"
            "import { normalizeSlot } from \"@mahjong/ui-contract\";\n\n"
            "export function runAppTurn(rawIndex: number): string {\n"
            "  const targeted = targetGestureSlot(normalizeSlot(rawIndex).index);\n"
            "  const engineSlot = toEngineSlot(targeted.index);\n"
            "  const committed = commitSlot(engineSlot.index);\n"
            "  const badge = renderSlotBadge(committed.slot);\n"
            "  const label = formatSlotLabel(committed.slot);\n"
            "  const stored = serializeSlot(committed.slot);\n"
            "  return `${renderSlot(committed.slot)}|${badge}|${label}|${stored}`;\n"
            "}\n"
        ),
    )

    # 10. qa-harness -> zero workspace deps
    _write(root, "packages/qa-harness/package.json", pkg_json("@mahjong/qa-harness"))
    _write(
        root,
        "packages/qa-harness/src/index.ts",
        (
            "export function formatQaCommand(action: string): string {\n"
            "  return `qa:${action}`;\n"
            "}\n"
        ),
    )

    # 11. apps/web -> renderer (mahjong-app + ui-contract) and host (engine-bridge/storage/qa-harness, no node/electron)
    _write(
        root,
        "apps/web/package.json",
        json.dumps(
            {
                "name": "@mahjong/web",
                "private": True,
                "type": "module",
                "exports": {
                    "./renderer": "./src/renderer/index.ts",
                    "./host": "./src/host/index.ts",
                },
                "dependencies": {
                    "@mahjong/mahjong-app": "workspace:*",
                    "@mahjong/ui-contract": "workspace:*",
                    "@mahjong/engine-bridge": "workspace:*",
                    "@mahjong/game-storage": "workspace:*",
                    "@mahjong/qa-harness": "workspace:*",
                },
            },
            indent=2,
        )
        + "\n",
    )
    _write(
        root,
        "apps/web/src/renderer/index.ts",
        (
            "import { runAppTurn } from \"@mahjong/mahjong-app\";\n"
            "import { normalizeSlot } from \"@mahjong/ui-contract\";\n\n"
            "export function renderWebTurn(index: number): string {\n"
            "  return runAppTurn(normalizeSlot(index).index);\n"
            "}\n"
        ),
    )
    _write(
        root,
        "apps/web/src/host/index.ts",
        (
            "import { toEngineSlot } from \"@mahjong/engine-bridge\";\n"
            "import { serializeSlot } from \"@mahjong/game-storage\";\n"
            "import { formatQaCommand } from \"@mahjong/qa-harness\";\n\n"
            "export function webHostPing(index: number): string {\n"
            "  return `${formatQaCommand(\"ping\")}:${serializeSlot(toEngineSlot(index))}`;\n"
            "}\n"
        ),
    )

    # 12. apps/electron -> main host (may use node:* and host subpaths)
    _write(
        root,
        "apps/electron/package.json",
        json.dumps(
            {
                "name": "@mahjong/electron",
                "private": True,
                "type": "module",
                "exports": {
                    "./main": "./src/main/index.ts",
                },
                "dependencies": {
                    "@mahjong/ui-contract": "workspace:*",
                    "@mahjong/engine-bridge": "workspace:*",
                    "@mahjong/game-storage": "workspace:*",
                    "@mahjong/qa-harness": "workspace:*",
                },
            },
            indent=2,
        )
        + "\n",
    )
    _write(
        root,
        "apps/electron/src/main/index.ts",
        (
            "import path from \"node:path\";\n"
            "import { resolveEngineSocket } from \"@mahjong/engine-bridge/host\";\n"
            "import { storageRecordPath } from \"@mahjong/game-storage/host\";\n"
            "import { formatQaCommand } from \"@mahjong/qa-harness\";\n"
            "import { normalizeSlot } from \"@mahjong/ui-contract\";\n\n"
            "export function bootElectronHost(baseDir: string, index: number): string {\n"
            "  const slot = normalizeSlot(index);\n"
            "  return path.basename(resolveEngineSocket(baseDir, slot.index))\n"
            "    + \":\" + path.basename(storageRecordPath(baseDir, slot))\n"
            "    + \":\" + formatQaCommand(\"boot\");\n"
            "}\n"
        ),
    )

    # Co-located Vitest tests covering 100% of every production file without crossing layer boundaries
    _write(
        root,
        "apps/web/src/renderer/index.test.ts",
        (
            "import { describe, expect, it } from \"vitest\";\n"
            "import { renderWebTurn } from \"./index.js\";\n\n"
            "describe(\"web renderer fixture\", () => {\n"
            "  it(\"exercises every shared layer and clamp branch cleanly\", () => {\n"
            "    expect(renderWebTurn(-5)).toBe(\"render:0|[slot-0]|slot-0|{\\\"index\\\":0}\");\n"
            "    expect(renderWebTurn(4)).toBe(\"render:4|[slot-4]|slot-4|{\\\"index\\\":4}\");\n"
            "    expect(renderWebTurn(99)).toBe(\"render:14|[slot-14]|slot-14|{\\\"index\\\":14}\");\n"
            "  });\n"
            "});\n"
        ),
    )
    _write(
        root,
        "apps/web/src/host/index.test.ts",
        (
            "import { describe, expect, it } from \"vitest\";\n"
            "import { webHostPing } from \"./index.js\";\n\n"
            "describe(\"web host fixture\", () => {\n"
            "  it(\"wires engine-bridge, game-storage, and qa-harness\", () => {\n"
            "    expect(webHostPing(2)).toBe(\"qa:ping:{\\\"index\\\":2}\");\n"
            "  });\n"
            "});\n"
        ),
    )
    _write(
        root,
        "apps/electron/src/main/index.test.ts",
        (
            "import { describe, expect, it } from \"vitest\";\n"
            "import { bootElectronHost } from \"./index.js\";\n\n"
            "describe(\"electron host fixture\", () => {\n"
            "  it(\"wires host subpaths and node APIs\", () => {\n"
            "    expect(bootElectronHost(\"/tmp\", 3)).toBe(\"engine-3.sock:11.json:qa:boot\");\n"
            "  });\n"
            "});\n"
        ),
    )

    _link_workspace_packages(root)


class TsQualityFixtureTests(unittest.TestCase):
    def _run_cmd(self, cmd: list[str], cwd: Path) -> subprocess.CompletedProcess[str]:
        return subprocess.run(cmd, cwd=cwd, text=True, capture_output=True)

    def test_clean_compliant_monorepo_passes_all_ts_gates(self):
        with tempfile.TemporaryDirectory() as tmp:
            ws = _create_isolated_workspace(Path(tmp))
            _write_clean_monorepo(ws)

            tsc = self._run_cmd(["pnpm", "exec", "tsc", "--noEmit", "-p", "tsconfig.json"], ws)
            self.assertEqual(tsc.returncode, 0, tsc.stdout + tsc.stderr)

            eslint = self._run_cmd(["pnpm", "exec", "eslint", ".", "--max-warnings", "0"], ws)
            self.assertEqual(eslint.returncode, 0, eslint.stdout + eslint.stderr)

            knip = self._run_cmd(["pnpm", "exec", "knip"], ws)
            self.assertEqual(knip.returncode, 0, knip.stdout + knip.stderr)

            vitest = self._run_cmd(
                ["pnpm", "exec", "vitest", "run", "--config", "vitest.coverage.config.ts", "--coverage"],
                ws,
            )
            self.assertEqual(vitest.returncode, 0, vitest.stdout + vitest.stderr)

            cli.check_ts_file_lengths(ws, cli.lint_policy())

    def test_eslint_catches_all_anti_slop_and_modular_boundary_violations(self):
        with tempfile.TemporaryDirectory() as tmp:
            ws = _create_isolated_workspace(Path(tmp))
            _write_clean_monorepo(ws)

            # --- Anti-slop violation files ---
            anti_slop_files: dict[str, tuple[str, set[str]]] = {
                "packages/ui-contract/src/bad_any.ts": (
                    "export function badAny(x: any): number { return Number(x); }\n",
                    {"@typescript-eslint/no-explicit-any"},
                ),
                "packages/ui-contract/src/bad_bool.ts": (
                    "export function badBool(label: string): number {\n"
                    "  if (label) { return 1; }\n"
                    "  return 0;\n"
                    "}\n",
                    {"@typescript-eslint/strict-boolean-expressions"},
                ),
                "packages/ui-contract/src/bad_complexity.ts": (
                    "export function badComplexity(a: number, b: number, c: number, d: number): number {\n"
                    "  let acc = 0;\n"
                    "  for (let i = 0; i < a; i += 1) {\n"
                    "    if (i % 2 === 0) {\n"
                    "      for (let j = 0; j < b; j += 1) {\n"
                    "        if (j > 0) {\n"
                    "          if (c > 0 && d > 0) {\n"
                    "            acc += i + j;\n"
                    "          } else if (c > 0 || d > 0) {\n"
                    "            acc -= i;\n"
                    "          }\n"
                    "        }\n"
                    "      }\n"
                    "    } else if (b > 0) {\n"
                    "      if (c > 1) {\n"
                    "        acc += 1;\n"
                    "      }\n"
                    "    }\n"
                    "  }\n"
                    "  return acc;\n"
                    "}\n",
                    {"sonarjs/cognitive-complexity"},
                ),
                "packages/ui-contract/src/bad_ternary.ts": (
                    "export function badTernary(n: number): string {\n"
                    "  return n < 0 ? \"neg\" : n === 0 ? \"zero\" : \"pos\";\n"
                    "}\n",
                    {"no-nested-ternary"},
                ),
                "packages/ui-contract/src/bad_todo.ts": (
                    "// TODO: remove this placeholder\n"
                    "export const FLAG = true;\n",
                    {"no-warning-comments"},
                ),
                "packages/ui-contract/src/bad_console.ts": (
                    "export function badLog(msg: string): void {\n"
                    "  console.log(msg);\n"
                    "}\n",
                    {"no-console"},
                ),
                "packages/ui-contract/src/bad_abusive_disable.ts": (
                    "/* eslint-disable */\n"
                    "export const DISABLED = 1;\n",
                    {
                        "unicorn/no-abusive-eslint-disable",
                        "@eslint-community/eslint-comments/no-unlimited-disable",
                        "@eslint-community/eslint-comments/require-description",
                    },
                ),
                "packages/ui-contract/src/bad_disable_desc.ts": (
                    "// eslint-disable-next-line no-console\n"
                    "export function silentLog(): void { console.log(\"hi\"); }\n",
                    {"@eslint-community/eslint-comments/require-description"},
                ),
                "packages/game-store/src/bad_determinism.ts": (
                    "export function badClock(): number {\n"
                    "  return Date.now();\n"
                    "}\n",
                    {"no-restricted-syntax"},
                ),
                "packages/table-renderer/src/geometry_bad.ts": (
                    "export function badGeometry(x: number): number {\n"
                    "  if (x < 0) {\n"
                    "    throw new Error(\"negative\");\n"
                    "  }\n"
                    "  return x;\n"
                    "}\n",
                    {"no-restricted-syntax"},
                ),
                "packages/ui-contract/src/bad_domain_lines.ts": (
                    "".join(f"export const LINE_{i} = 1;\n" for i in range(360)),
                    {"max-lines"},
                ),
            }

            # --- Modular import boundary violation files ---
            boundary_files: dict[str, tuple[str, set[str]]] = {
                # 1. packages/ui importing @mahjong/table-renderer
                "packages/ui/src/bad_renderer_import.ts": (
                    "import { renderSlot } from \"@mahjong/table-renderer\";\n"
                    "export const badUi = renderSlot({ index: 0 });\n",
                    {"boundaries/element-types", "no-restricted-imports"},
                ),
                # 2. packages/table-gestures importing @mahjong/table-renderer
                "packages/table-gestures/src/bad_renderer_import.ts": (
                    "import { renderSlot } from \"@mahjong/table-renderer\";\n"
                    "export const badGesture = renderSlot({ index: 0 });\n",
                    {"boundaries/element-types", "no-restricted-imports"},
                ),
                # 3. apps/web/src/renderer importing @mahjong/table-renderer directly
                "apps/web/src/renderer/bad_direct_renderer.ts": (
                    "import { renderSlot } from \"@mahjong/table-renderer\";\n"
                    "export const badWebRenderer = renderSlot({ index: 0 });\n",
                    {"boundaries/element-types", "no-restricted-imports"},
                ),
                # 4. Physical relative sibling deep import ../../table-renderer/src/internal.js
                "packages/ui/src/bad_relative_deep.ts": (
                    "import { formatRenderSlot } from \"../../table-renderer/src/internal.js\";\n"
                    "export const badRelative = formatRenderSlot({ index: 0 });\n",
                    {"boundaries/element-types", "boundaries/entry-point", "no-restricted-imports"},
                ),
                # 5a. packages/qa-harness importing @mahjong/game-store
                "packages/qa-harness/src/bad_store_import.ts": (
                    "import { commitSlot } from \"@mahjong/game-store\";\n"
                    "export const badQaStore = commitSlot(0);\n",
                    {"boundaries/element-types", "no-restricted-imports"},
                ),
                # 5b. packages/qa-harness importing @mahjong/table-renderer
                "packages/qa-harness/src/bad_renderer_import.ts": (
                    "import { renderSlot } from \"@mahjong/table-renderer\";\n"
                    "export const badQaRenderer = renderSlot({ index: 0 });\n",
                    {"boundaries/element-types", "no-restricted-imports"},
                ),
                # 6a. Platform-neutral package importing electron
                "packages/game-store/src/bad_electron.ts": (
                    "import { app } from \"electron\";\n"
                    "export const badElectron: unknown = app;\n",
                    {"no-restricted-imports"},
                ),
                # 6b. Platform-neutral package importing node:fs
                "packages/table-renderer/src/bad_node_fs.ts": (
                    "import fs from \"node:fs\";\n"
                    "export const badNodeFs = typeof fs.existsSync;\n",
                    {"no-restricted-imports"},
                ),
                # 7. Barrel bypass on an allowed dependency
                "packages/i18n/src/bad_barrel_bypass.ts": (
                    "import { MAX_HAND_TILES } from \"../../ui-contract/src/constants.js\";\n"
                    "export const badBarrel = MAX_HAND_TILES;\n",
                    {"boundaries/entry-point", "no-restricted-imports"},
                ),
                # 8. Web host importing node:fs (only Electron host may use node:*/electron)
                "apps/web/src/host/bad_node_import.ts": (
                    "import path from \"node:path\";\n"
                    "export const badWebNode = path.sep;\n",
                    {"no-restricted-imports"},
                ),
                # 9. Circular dependency within a package
                "packages/ui-contract/src/cycle_a.ts": (
                    "import { CYCLE_B } from \"./cycle_b.js\";\n"
                    "export const CYCLE_A = CYCLE_B + 1;\n",
                    {"import-x/no-cycle"},
                ),
                "packages/ui-contract/src/cycle_b.ts": (
                    "import { CYCLE_A } from \"./cycle_a.js\";\n"
                    "export const CYCLE_B = CYCLE_A + 1;\n",
                    {"import-x/no-cycle"},
                ),
            }

            all_cases = {**anti_slop_files, **boundary_files}
            for rel, (content, _expected_rules) in all_cases.items():
                _write(ws, rel, content)

            eslint = self._run_cmd(
                ["pnpm", "exec", "eslint", "--format", "json", *sorted(all_cases.keys())],
                ws,
            )
            self.assertNotEqual(eslint.returncode, 0, "Expected ESLint to report violations")
            report = json.loads(eslint.stdout)
            by_rel = {
                Path(entry["filePath"]).resolve().relative_to(ws.resolve()).as_posix(): {
                    msg["ruleId"] for msg in entry["messages"] if msg.get("ruleId")
                }
                for entry in report
            }
            for rel, (_content, expected_rules) in all_cases.items():
                with self.subTest(file=rel):
                    observed = by_rel.get(rel, set())
                    missing = expected_rules - observed
                    self.assertFalse(
                        missing,
                        f"{rel}: expected rules {sorted(expected_rules)}, observed {sorted(observed)}",
                    )

    def test_tsc_catches_no_unchecked_indexed_access(self):
        with tempfile.TemporaryDirectory() as tmp:
            ws = _create_isolated_workspace(Path(tmp))
            _write_clean_monorepo(ws)
            _write(
                ws,
                "packages/ui-contract/src/bad_index.ts",
                (
                    "export function firstLength(items: readonly string[]): number {\n"
                    "  const first = items[0];\n"
                    "  return first.length;\n"
                    "}\n"
                ),
            )
            tsc = self._run_cmd(["pnpm", "exec", "tsc", "--noEmit", "-p", "tsconfig.json"], ws)
            self.assertNotEqual(tsc.returncode, 0, "Expected tsc to reject unchecked indexed access")
            self.assertIn("TS18048", tsc.stdout + tsc.stderr)

    def test_knip_catches_unused_export_and_orphan_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            ws = _create_isolated_workspace(Path(tmp))
            _write_clean_monorepo(ws)
            # Unused export in an imported helper file
            _write(
                ws,
                "packages/ui-contract/src/constants.ts",
                "export const MAX_HAND_TILES = 14;\nexport const UNUSED_CONSTANT = 99;\n",
            )
            # Completely unreferenced orphan file
            _write(
                ws,
                "packages/ui-contract/src/orphan.ts",
                "export const ORPHAN = 1;\n",
            )
            knip = self._run_cmd(["pnpm", "exec", "knip"], ws)
            output = knip.stdout + knip.stderr
            self.assertNotEqual(knip.returncode, 0, "Expected knip to report dead code")
            self.assertIn("UNUSED_CONSTANT", output)
            self.assertIn("orphan.ts", output)

    def test_vitest_coverage_rejects_file_below_90_percent(self):
        with tempfile.TemporaryDirectory() as tmp:
            ws = _create_isolated_workspace(Path(tmp))
            _write_clean_monorepo(ws)
            # Add an uncovered branch so packages/qa-harness/src/index.ts drops well below 90%
            _write(
                ws,
                "packages/qa-harness/src/index.ts",
                (
                    "export function formatQaCommand(action: string): string {\n"
                    "  if (action === \"never-called-branch\") {\n"
                    "    const a = `${action}-1`;\n"
                    "    const b = `${a}-2`;\n"
                    "    const c = `${b}-3`;\n"
                    "    return c;\n"
                    "  }\n"
                    "  return `qa:${action}`;\n"
                    "}\n"
                ),
            )
            vitest = self._run_cmd(
                ["pnpm", "exec", "vitest", "run", "--config", "vitest.coverage.config.ts", "--coverage"],
                ws,
            )
            output = vitest.stdout + vitest.stderr
            self.assertNotEqual(vitest.returncode, 0, "Expected <90% per-file coverage to fail")
            self.assertIn("90%", output)


if __name__ == "__main__":
    unittest.main()
