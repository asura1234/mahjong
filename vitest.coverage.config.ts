import { existsSync, readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { defineConfig } from "vitest/config";

interface CoveragePolicy {
  readonly ts_per_file_percent?: unknown;
}

const configDir = dirname(fileURLToPath(import.meta.url));

function loadTsPerFilePercent(): number {
  const policyPath = resolve(configDir, ".mahjong/coverage-policy.json");
  const parsed = JSON.parse(readFileSync(policyPath, "utf8")) as CoveragePolicy;
  const floor = parsed.ts_per_file_percent;
  if (typeof floor !== "number" || !Number.isFinite(floor) || floor < 0 || floor > 100) {
    throw new Error(
      `Invalid ts_per_file_percent in ${policyPath}: expected finite number in [0, 100].`,
    );
  }
  return floor;
}

function buildWorkspaceAliases(): Record<string, string> {
  const candidates: readonly (readonly [string, string])[] = [
    ["@mahjong/ui-contract", "packages/ui-contract/src/index.ts"],
    ["@mahjong/i18n", "packages/i18n/src/index.ts"],
    ["@mahjong/engine-bridge/host", "packages/engine-bridge/src/host/index.ts"],
    ["@mahjong/engine-bridge", "packages/engine-bridge/src/index.ts"],
    ["@mahjong/game-storage/host", "packages/game-storage/src/host/index.ts"],
    ["@mahjong/game-storage", "packages/game-storage/src/index.ts"],
    ["@mahjong/game-store", "packages/game-store/src/index.ts"],
    ["@mahjong/table-renderer", "packages/table-renderer/src/index.ts"],
    ["@mahjong/table-gestures", "packages/table-gestures/src/index.ts"],
    ["@mahjong/ui/styles.css", "packages/ui/src/styles.css"],
    ["@mahjong/ui", "packages/ui/src/index.ts"],
    ["@mahjong/mahjong-app", "packages/mahjong-app/src/index.ts"],
    ["@mahjong/qa-harness", "packages/qa-harness/src/index.ts"],
    ["@mahjong/wasm-web", "packages/engine-bridge/wasm/web/mahjong_bindings.js"],
  ];
  const aliases: Record<string, string> = {};
  for (const [spec, rel] of candidates) {
    const abs = resolve(configDir, rel);
    if (existsSync(abs)) {
      aliases[spec] = abs;
    }
  }
  return aliases;
}

const tsPerFilePercent = loadTsPerFilePercent();

export default defineConfig({
  resolve: {
    alias: buildWorkspaceAliases(),
  },
  test: {
    environment: "jsdom",
    include: [
      "packages/**/*.{test,spec}.{ts,tsx,mts,cts}",
      "apps/**/*.{test,spec}.{ts,tsx,mts,cts}",
    ],
    exclude: ["**/node_modules/**", "**/dist/**", "**/out/**", "**/temp/**"],
    coverage: {
      provider: "v8",
      reportsDirectory: "temp/coverage/ts",
      reporter: ["text", "json-summary", "lcov"],
      include: [
        "packages/*/src/**/*.{ts,tsx,mts,cts}",
        "apps/*/src/**/*.{ts,tsx,mts,cts}",
      ],
      exclude: [
        "**/*.test.{ts,tsx,mts,cts}",
        "**/*.spec.{ts,tsx,mts,cts}",
        "**/__tests__/**",
        "**/fixtures/**",
        "**/*.d.ts",
      ],
      thresholds: {
        lines: tsPerFilePercent,
        branches: tsPerFilePercent,
        functions: tsPerFilePercent,
        statements: tsPerFilePercent,
        perFile: true,
      },
    },
  },
});
