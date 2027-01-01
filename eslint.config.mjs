import process from "node:process";

import js from "@eslint/js";
import eslintComments from "@eslint-community/eslint-plugin-eslint-comments";
import importX from "eslint-plugin-import-x";
import sonarjs from "eslint-plugin-sonarjs";
import unicorn from "eslint-plugin-unicorn";
import tseslint from "typescript-eslint";

import {
  TEST_AND_FIXTURE_IGNORES,
  WORKSPACE_CODE_EXTS,
  buildResolverSettings,
  createBoundaryConfigs,
} from "./eslint.boundaries.mjs";

const DETERMINISTIC_CORE_FILES = [
  "packages/ui-contract/src/**/*.{ts,tsx,mts,cts}",
  "packages/table-renderer/src/**/*.{ts,tsx,mts,cts}",
  "packages/table-gestures/src/**/*.{ts,tsx,mts,cts}",
  "packages/engine-bridge/src/**/*.{ts,tsx,mts,cts}",
  "packages/game-storage/src/**/*.{ts,tsx,mts,cts}",
  "packages/game-store/src/**/*.{ts,tsx,mts,cts}",
  "packages/*/src/core/**/*.{ts,tsx,mts,cts}",
];

const GEOMETRY_HOT_PATH_FILES = [
  "packages/*/src/**/math*.{ts,tsx,mts,cts}",
  "packages/*/src/**/geometry*.{ts,tsx,mts,cts}",
  "apps/*/src/**/math*.{ts,tsx,mts,cts}",
  "apps/*/src/**/geometry*.{ts,tsx,mts,cts}",
];

const DETERMINISM_SYNTAX_BANS = [
  {
    selector: 'NewExpression[callee.name="Date"]',
    message:
      "Direct wall-clock access (`new Date()`) is forbidden in deterministic core/canvas/store modules; inject a clock.",
  },
  {
    selector: 'CallExpression[callee.object.name="Date"][callee.property.name="now"]',
    message:
      "Direct wall-clock access (`Date.now()`) is forbidden in deterministic core/canvas/store modules; inject a clock.",
  },
  {
    selector: 'CallExpression[callee.object.name="Math"][callee.property.name="random"]',
    message:
      "Non-deterministic `Math.random()` is forbidden in core/canvas/store modules; pass a seeded RNG.",
  },
  {
    selector:
      'CallExpression[callee.object.name="crypto"][callee.property.name="randomUUID"]',
    message:
      "Non-deterministic `crypto.randomUUID()` is forbidden in core/canvas/store modules; inject an ID generator.",
  },
  {
    selector:
      'CallExpression[callee.object.name="performance"][callee.property.name="now"]',
    message:
      "Direct `performance.now()` is forbidden in deterministic core/canvas/store modules; inject a monotonic clock.",
  },
  {
    selector: 'CallExpression[callee.property.name="localeCompare"]',
    message:
      "Locale-sensitive `.localeCompare()` is forbidden in deterministic core/canvas/store modules; use codepoint comparison or explicit Intl.Collator in i18n.",
  },
];

const GEOMETRY_TOTAL_FUNCTION_BANS = [
  {
    selector: "ThrowStatement",
    message:
      "Hot-path geometry and math modules must be total functions; return a typed result/fallback instead of throwing.",
  },
];

const DETERMINISTIC_GEOMETRY_FILES = [
  "packages/ui-contract/src/**/math*.{ts,tsx,mts,cts}",
  "packages/ui-contract/src/**/geometry*.{ts,tsx,mts,cts}",
  "packages/table-renderer/src/**/math*.{ts,tsx,mts,cts}",
  "packages/table-renderer/src/**/geometry*.{ts,tsx,mts,cts}",
  "packages/table-gestures/src/**/math*.{ts,tsx,mts,cts}",
  "packages/table-gestures/src/**/geometry*.{ts,tsx,mts,cts}",
  "packages/engine-bridge/src/**/math*.{ts,tsx,mts,cts}",
  "packages/engine-bridge/src/**/geometry*.{ts,tsx,mts,cts}",
  "packages/game-storage/src/**/math*.{ts,tsx,mts,cts}",
  "packages/game-storage/src/**/geometry*.{ts,tsx,mts,cts}",
  "packages/game-store/src/**/math*.{ts,tsx,mts,cts}",
  "packages/game-store/src/**/geometry*.{ts,tsx,mts,cts}",
  "packages/*/src/core/**/math*.{ts,tsx,mts,cts}",
  "packages/*/src/core/**/geometry*.{ts,tsx,mts,cts}",
];

export default tseslint.config(
  {
    name: "mahjong/ignores",
    ignores: [
      "node_modules/**",
      "dist/**",
      "**/dist/**",
      "out/**",
      "release/**",
      "temp/**",
      "tmp/**",
      "coverage/**",
      "target/**",
      "crates/**",
      "docs/**",
      "skills/**",
      "tools/**",
      "scripts/**",
      "apps/*/scripts/**",
      "packages/*/scripts/**",
      "packages/engine-bridge/wasm/**",
      "design/**",
      "**/*.d.ts",
    ],
  },
  {
    name: "mahjong/linter-options",
    linterOptions: {
      reportUnusedDisableDirectives: "error",
    },
  },
  js.configs.recommended,
  ...tseslint.configs.strictTypeChecked,
  ...tseslint.configs.stylisticTypeChecked,
  {
    name: "mahjong/typescript-parser",
    files: ["**/*.{ts,tsx,mts,cts}"],
    languageOptions: {
      parserOptions: {
        projectService: true,
        tsconfigRootDir: process.cwd(),
      },
    },
  },
  {
    name: "mahjong/anti-slop-base",
    files: ["**/*.{ts,tsx,mts,cts,js,mjs,cjs}"],
    plugins: {
      sonarjs,
      unicorn,
      "@eslint-community/eslint-comments": eslintComments,
      "import-x": importX,
    },
    settings: buildResolverSettings(),
    rules: {
      // SonarJS anti-slop rules
      "sonarjs/cognitive-complexity": ["error", 15],
      "sonarjs/no-identical-functions": "error",
      "sonarjs/no-collapsible-if": "error",
      "sonarjs/no-redundant-boolean": "error",

      // Core complexity & hygiene
      complexity: ["error", 15],
      "max-depth": ["error", 4],
      "max-nested-callbacks": ["error", 3],
      "no-nested-ternary": "error",
      "no-empty": ["error", { allowEmptyCatch: false }],
      "no-debugger": "error",
      "no-console": "error",
      "no-warning-comments": [
        "error",
        {
          terms: ["todo", "fixme", "xxx"],
          location: "anywhere",
        },
      ],

      // Curated unicorn rules
      "unicorn/no-abusive-eslint-disable": "error",
      "unicorn/prefer-node-protocol": "error",
      "unicorn/no-useless-undefined": "error",
      "unicorn/throw-new-error": "error",
      "unicorn/prefer-optional-catch-binding": "error",
      "unicorn/no-lonely-if": "error",
      "unicorn/error-message": "error",

      // ESLint disable comment discipline
      "@eslint-community/eslint-comments/require-description": [
        "error",
        { ignore: [] },
      ],
      "@eslint-community/eslint-comments/no-unlimited-disable": "error",
    },
  },
  {
    name: "mahjong/typescript-strict-anti-slop",
    files: ["**/*.{ts,tsx,mts,cts}"],
    rules: {
      "@typescript-eslint/strict-boolean-expressions": [
        "error",
        {
          allowString: false,
          allowNumber: false,
          allowNullableObject: false,
          allowNullableBoolean: false,
          allowNullableString: false,
          allowNullableNumber: false,
          allowAny: false,
        },
      ],
      "@typescript-eslint/no-explicit-any": "error",
      "@typescript-eslint/no-unsafe-assignment": "error",
      "@typescript-eslint/no-unsafe-member-access": "error",
      "@typescript-eslint/no-unsafe-call": "error",
      "@typescript-eslint/no-unsafe-return": "error",
      "@typescript-eslint/no-unsafe-argument": "error",
      "@typescript-eslint/no-floating-promises": "error",
      "@typescript-eslint/no-misused-promises": "error",
      "@typescript-eslint/switch-exhaustiveness-check": "error",
      "@typescript-eslint/no-unnecessary-condition": "error",
      "@typescript-eslint/no-redundant-type-constituents": "error",
      "@typescript-eslint/no-non-null-assertion": "error",
      "@typescript-eslint/consistent-type-imports": [
        "error",
        { prefer: "type-imports", fixStyle: "separate-type-imports" },
      ],
      "@typescript-eslint/no-unused-vars": [
        "error",
        {
          argsIgnorePattern: "^_",
          varsIgnorePattern: "^_",
          caughtErrorsIgnorePattern: "^_",
        },
      ],
      "@typescript-eslint/prefer-nullish-coalescing": "error",
      "@typescript-eslint/no-confusing-void-expression": "error",
    },
  },
  {
    name: "mahjong/workspace-no-cycle",
    files: [
      `packages/*/src/**/*.${WORKSPACE_CODE_EXTS}`,
      `apps/*/src/**/*.${WORKSPACE_CODE_EXTS}`,
    ],
    rules: {
      "import-x/no-cycle": ["error", { maxDepth: Infinity }],
    },
  },
  {
    name: "mahjong/domain-core-size-and-magic-numbers",
    files: ["packages/*/src/**/*.{ts,tsx,mts,cts}"],
    ignores: [
      ...TEST_AND_FIXTURE_IGNORES,
      "**/constants*.{ts,tsx,mts,cts}",
      "**/constants/**",
    ],
    rules: {
      "max-lines": [
        "error",
        { max: 350, skipBlankLines: true, skipComments: true },
      ],
      "max-lines-per-function": [
        "error",
        { max: 150, skipBlankLines: true, skipComments: true },
      ],
      "no-magic-numbers": "off",
      "@typescript-eslint/no-magic-numbers": [
        "error",
        {
          ignore: [-1, 0, 1, 2],
          ignoreArrayIndexes: true,
          ignoreDefaultValues: true,
          ignoreClassFieldInitialValues: true,
          enforceConst: true,
          detectObjects: false,
          ignoreEnums: true,
          ignoreNumericLiteralTypes: true,
          ignoreReadonlyClassProperties: true,
          ignoreTypeIndexes: true,
        },
      ],
    },
  },
  {
    name: "mahjong/determinism-core-only",
    files: DETERMINISTIC_CORE_FILES,
    ignores: [...TEST_AND_FIXTURE_IGNORES, ...GEOMETRY_HOT_PATH_FILES],
    rules: {
      "no-restricted-syntax": ["error", ...DETERMINISM_SYNTAX_BANS],
    },
  },
  {
    name: "mahjong/geometry-total-functions-non-core",
    files: GEOMETRY_HOT_PATH_FILES,
    ignores: [...TEST_AND_FIXTURE_IGNORES, ...DETERMINISTIC_CORE_FILES],
    rules: {
      "no-restricted-syntax": ["error", ...GEOMETRY_TOTAL_FUNCTION_BANS],
    },
  },
  {
    name: "mahjong/determinism-and-geometry-total-functions",
    files: DETERMINISTIC_GEOMETRY_FILES,
    ignores: TEST_AND_FIXTURE_IGNORES,
    rules: {
      "no-restricted-syntax": [
        "error",
        ...DETERMINISM_SYNTAX_BANS,
        ...GEOMETRY_TOTAL_FUNCTION_BANS,
      ],
    },
  },
  ...createBoundaryConfigs(),
  {
    name: "mahjong/test-and-fixture-overrides",
    files: TEST_AND_FIXTURE_IGNORES,
    rules: {
      "max-lines": "off",
      "max-lines-per-function": "off",
      "max-nested-callbacks": "off",
      "no-magic-numbers": "off",
      "@typescript-eslint/no-magic-numbers": "off",
      "no-console": "off",
      "no-restricted-syntax": "off",
      "sonarjs/no-identical-functions": "off",
    },
  },
  {
    name: "mahjong/js-config-files",
    files: ["**/*.{js,mjs,cjs}"],
    ...tseslint.configs.disableTypeChecked,
    rules: {
      ...tseslint.configs.disableTypeChecked.rules,
      "no-magic-numbers": "off",
      "@typescript-eslint/no-magic-numbers": "off",
      "max-lines": "off",
    },
  },
);
