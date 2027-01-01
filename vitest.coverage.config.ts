import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { defineConfig } from "vitest/config";

interface CoveragePolicy {
  readonly ts_per_file_percent?: unknown;
}

function loadTsPerFilePercent(): number {
  const configDir = dirname(fileURLToPath(import.meta.url));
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

const tsPerFilePercent = loadTsPerFilePercent();

export default defineConfig({
  test: {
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
