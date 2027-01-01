import { defineConfig } from "vitest/config";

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
        lines: 90,
        branches: 90,
        functions: 90,
        statements: 90,
        perFile: true,
      },
    },
  },
});
