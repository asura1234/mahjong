/**
 * Machine-enforced pairwise modular import boundary matrix for the Mahjong TS workspace.
 *
 * Every workspace layer has a single source of truth in LAYER_ALLOWED_DEPS:
 *   - `eslint-plugin-boundaries` (`boundaries/element-types`, `boundaries/entry-point`,
 *     `boundaries/no-private`, `boundaries/no-unknown-files`) enforces resolved-path
 *     layer edges and barrel-only public entry points (including physical relative sibling
 *     deep imports like `../../table-renderer/src/internal.js`).
 *   - Composed `no-restricted-imports` rules generated from the exact same matrix enforce
 *     specifier-level bans (disallowed `@mahjong/*` packages, deep `/src/` imports, host
 *     subpaths, and platform APIs like `react`, `electron`, `node:*`) using mutually
 *     exclusive file globs and shared helper arrays so later flat-config blocks NEVER
 *     clobber earlier bans.
 *
 * Pairwise layer dependency matrix:
 *   - ui-contract       -> (none)
 *   - i18n              -> ui-contract
 *   - engine-bridge     -> ui-contract (no electron, no node:*)
 *   - engine-bridge-host-> ui-contract, engine-bridge (may use node:*, no electron)
 *   - game-storage      -> ui-contract (no electron, no node:*)
 *   - game-storage-host -> ui-contract, game-storage (may use node:*, no electron)
 *   - game-store        -> ui-contract, engine-bridge, game-storage
 *   - table-renderer    -> ui-contract ONLY (decoupled from gestures/ui/store/bridge/storage/app/react/electron/node)
 *   - table-gestures    -> ui-contract ONLY (decoupled from renderer/ui/store/bridge/storage/app/react/electron/node)
 *   - ui                -> ui-contract, i18n ONLY (pure React views)
 *   - mahjong-app       -> ui-contract, i18n, engine-bridge, game-storage, game-store,
 *                          table-renderer, table-gestures, ui (forbids host subpaths, qa-harness, apps/*, electron, node:*)
 *   - qa-harness        -> (none) (zero workspace/React/DOM/Electron dependencies)
 *   - app-renderer      -> mahjong-app, ui-contract ONLY
 *   - app-host-electron -> ui-contract, engine-bridge, engine-bridge-host, game-storage,
 *                          game-storage-host, qa-harness (+ electron, node:*)
 *   - app-host-web      -> ui-contract, engine-bridge, engine-bridge-host, game-storage,
 *                          game-storage-host, qa-harness (no electron, no node:*)
 */

import boundaries from "eslint-plugin-boundaries";
import { createTypeScriptImportResolver } from "eslint-import-resolver-typescript";

const WORKSPACE_PACKAGES = [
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
];

/**
 * Single source of truth for allowed workspace element dependencies per layer.
 */
const LAYER_ALLOWED_DEPS = {
  "ui-contract": [],
  i18n: ["ui-contract"],
  "engine-bridge": ["ui-contract"],
  "engine-bridge-host": ["ui-contract", "engine-bridge"],
  "game-storage": ["ui-contract"],
  "game-storage-host": ["ui-contract", "game-storage"],
  "game-store": ["ui-contract", "engine-bridge", "game-storage"],
  "table-renderer": ["ui-contract"],
  "table-gestures": ["ui-contract"],
  ui: ["ui-contract", "i18n"],
  "mahjong-app": [
    "ui-contract",
    "i18n",
    "engine-bridge",
    "game-storage",
    "game-store",
    "table-renderer",
    "table-gestures",
    "ui",
  ],
  "qa-harness": [],
  "app-renderer": ["mahjong-app", "ui-contract"],
  "app-host-electron": [
    "ui-contract",
    "engine-bridge",
    "engine-bridge-host",
    "game-storage",
    "game-storage-host",
    "qa-harness",
  ],
  "app-host-web": [
    "ui-contract",
    "engine-bridge",
    "engine-bridge-host",
    "game-storage",
    "game-storage-host",
    "qa-harness",
  ],
};

const NODE_BUILTIN_MODULES = [
  "assert",
  "async_hooks",
  "buffer",
  "child_process",
  "cluster",
  "console",
  "constants",
  "crypto",
  "dgram",
  "diagnostics_channel",
  "dns",
  "domain",
  "events",
  "fs",
  "http",
  "http2",
  "https",
  "inspector",
  "module",
  "net",
  "os",
  "path",
  "perf_hooks",
  "process",
  "punycode",
  "querystring",
  "readline",
  "repl",
  "stream",
  "string_decoder",
  "sys",
  "timers",
  "tls",
  "trace_events",
  "tty",
  "url",
  "util",
  "v8",
  "vm",
  "wasi",
  "worker_threads",
  "zlib",
];

const DEEP_AND_RELATIVE_PATTERNS = [
  {
    group: ["@mahjong/*/src", "@mahjong/*/src/**"],
    message:
      "Import only from the package public barrel (or explicit /host subpath where permitted), never internal /src/ paths.",
  },
  {
    group: [
      "../**/packages/**",
      "../**/apps/**",
      "../../**/src/**",
      "../../../**/src/**",
    ],
    message:
      "Physical relative sibling deep imports across workspace packages or apps are forbidden; use the allowed @mahjong/* barrel.",
  },
];

const ELECTRON_PATTERNS = [
  {
    group: ["electron", "electron/*"],
    message:
      "Electron APIs are restricted to apps/electron host layers (main, preload, utility).",
  },
];

const NODE_PATTERNS = [
  {
    group: ["node:*", ...NODE_BUILTIN_MODULES, ...NODE_BUILTIN_MODULES.map((m) => `${m}/*`)],
    message:
      "Node built-in modules are forbidden in platform-neutral packages and renderer code.",
  },
];

const REACT_PATTERNS = [
  {
    group: ["react", "react/*", "react-dom", "react-dom/*", "react-native", "react-native/*"],
    message:
      "React and UI framework imports are forbidden in non-UI domain/canvas/store/contract/harness packages.",
  },
];

const HOST_SUBPATH_PATTERNS = [
  {
    group: ["@mahjong/*/host", "@mahjong/*/host/**"],
    message:
      "Host subpaths (@mahjong/*/host) may only be imported from app host wiring layers.",
  },
];

const APP_SPECIFIER_PATTERNS = [
  {
    group: ["@mahjong/app-*", "@mahjong/web", "@mahjong/electron", "apps/*"],
    message: "Workspace packages must never import from apps/*.",
  },
];

/**
 * Compute disallowed @mahjong/<pkg> patterns mechanically from LAYER_ALLOWED_DEPS.
 */
function disallowedWorkspacePackagePatterns(layerName, selfPackage = null) {
  const allowedElements = new Set(LAYER_ALLOWED_DEPS[layerName]);
  const allowedPackages = new Set();
  if (selfPackage !== null) {
    allowedPackages.add(selfPackage);
  }
  for (const elem of allowedElements) {
    if (elem === "engine-bridge-host") {
      allowedPackages.add("engine-bridge");
    } else if (elem === "game-storage-host") {
      allowedPackages.add("game-storage");
    } else {
      allowedPackages.add(elem);
    }
  }

  const disallowed = WORKSPACE_PACKAGES.filter((pkg) => !allowedPackages.has(pkg));
  if (disallowed.length === 0) {
    return [];
  }
  const groups = disallowed.flatMap((pkg) => [`@mahjong/${pkg}`, `@mahjong/${pkg}/*`]);
  const allowedList =
    allowedElements.size > 0 ? [...allowedElements].join(", ") : "none";
  return [
    {
      group: groups,
      message: `Layer "${layerName}" cannot import these workspace packages (allowed: ${allowedList}).`,
    },
  ];
}

/**
 * Compose multiple no-restricted-imports pattern arrays into a single rule entry
 * so flat-config blocks never clobber one another.
 */
function composeRestrictedImports(...patternGroups) {
  const patterns = patternGroups.flat();
  return ["error", { patterns }];
}

/**
 * Ordered `boundaries/elements` descriptors (folder mode, the v7 default).
 * More specific paths (host subpaths, app-renderer, app-host-*) MUST precede
 * broader patterns so `boundaries/elements-single-type` / single-match selects
 * the most specific layer first.
 */
const BOUNDARY_ELEMENTS = [
  {
    type: "engine-bridge-host",
    pattern: "packages/engine-bridge/src/host",
  },
  {
    type: "engine-bridge",
    pattern: "packages/engine-bridge/src",
  },
  {
    type: "game-storage-host",
    pattern: "packages/game-storage/src/host",
  },
  {
    type: "game-storage",
    pattern: "packages/game-storage/src",
  },
  {
    type: "ui-contract",
    pattern: "packages/ui-contract/src",
  },
  {
    type: "i18n",
    pattern: "packages/i18n/src",
  },
  {
    type: "game-store",
    pattern: "packages/game-store/src",
  },
  {
    type: "table-renderer",
    pattern: "packages/table-renderer/src",
  },
  {
    type: "table-gestures",
    pattern: "packages/table-gestures/src",
  },
  {
    type: "ui",
    pattern: "packages/ui/src",
  },
  {
    type: "mahjong-app",
    pattern: "packages/mahjong-app/src",
  },
  {
    type: "qa-harness",
    pattern: "packages/qa-harness/src",
  },
  {
    type: "app-renderer",
    pattern: "apps/*/src/renderer",
  },
  {
    type: "app-host-electron",
    pattern: [
      "apps/electron/src/main",
      "apps/electron/src/preload",
      "apps/electron/src/utility",
    ],
  },
  {
    type: "app-host-web",
    pattern: "apps/web/src/host",
  },
];

const ELEMENT_TYPES_RULES = Object.entries(LAYER_ALLOWED_DEPS).map(([from, allow]) => ({
  from,
  allow: [from, ...allow],
}));

const BARREL_ENTRY_POINTS = [
  "index.ts",
  "index.tsx",
  "index.mts",
  "index.js",
  "index.mjs",
];

const ENTRY_POINT_TARGETS = [
  "ui-contract",
  "i18n",
  "engine-bridge",
  "engine-bridge-host",
  "game-storage",
  "game-storage-host",
  "game-store",
  "table-renderer",
  "table-gestures",
  "ui",
  "mahjong-app",
  "qa-harness",
];

const ENTRY_POINT_RULES = ENTRY_POINT_TARGETS.map((target) => ({
  target,
  allow: BARREL_ENTRY_POINTS,
}));

/**
 * Shared ESLint resolver configuration for both `eslint-plugin-boundaries` (`import/resolver`)
 * and `eslint-plugin-import-x` (`import-x/resolver`).
 */
export function buildResolverSettings() {
  const tsProject = [
    "tsconfig.json",
    "packages/*/tsconfig.json",
    "apps/*/tsconfig.json",
  ];
  const legacyResolver = {
    typescript: {
      alwaysTryTypes: true,
      project: tsProject,
    },
    node: {
      extensions: [".ts", ".tsx", ".mts", ".cts", ".js", ".mjs", ".cjs", ".json"],
    },
  };
  return {
    "import/resolver": legacyResolver,
    "import-x/extensions": [
      ".ts",
      ".tsx",
      ".cts",
      ".mts",
      ".js",
      ".jsx",
      ".cjs",
      ".mjs",
    ],
    "import-x/external-module-folders": [
      "node_modules",
      "node_modules/@types",
    ],
    "import-x/parsers": {
      "@typescript-eslint/parser": [".ts", ".tsx", ".cts", ".mts"],
    },
    "import-x/resolver-next": [
      createTypeScriptImportResolver({
        alwaysTryTypes: true,
        project: tsProject,
      }),
    ],
  };
}

/**
 * Build the flat-config blocks that enforce the Mahjong modular import boundary matrix.
 */
export function createBoundaryConfigs() {
  const workspaceSourceGlobs = [
    "packages/*/src/**/*.{ts,tsx,mts,cts,js,mjs}",
    "apps/*/src/**/*.{ts,tsx,mts,cts,js,mjs}",
  ];

  const layerRestrictionBlocks = [
    {
      name: "mahjong/boundaries/restrict-ui-contract",
      files: ["packages/ui-contract/src/**/*.{ts,tsx,mts,cts}"],
      rules: {
        "no-restricted-imports": composeRestrictedImports(
          DEEP_AND_RELATIVE_PATTERNS,
          HOST_SUBPATH_PATTERNS,
          APP_SPECIFIER_PATTERNS,
          ELECTRON_PATTERNS,
          NODE_PATTERNS,
          REACT_PATTERNS,
          disallowedWorkspacePackagePatterns("ui-contract", "ui-contract"),
        ),
      },
    },
    {
      name: "mahjong/boundaries/restrict-i18n",
      files: ["packages/i18n/src/**/*.{ts,tsx,mts,cts}"],
      rules: {
        "no-restricted-imports": composeRestrictedImports(
          DEEP_AND_RELATIVE_PATTERNS,
          HOST_SUBPATH_PATTERNS,
          APP_SPECIFIER_PATTERNS,
          ELECTRON_PATTERNS,
          NODE_PATTERNS,
          REACT_PATTERNS,
          disallowedWorkspacePackagePatterns("i18n", "i18n"),
        ),
      },
    },
    {
      name: "mahjong/boundaries/restrict-engine-bridge-core",
      files: ["packages/engine-bridge/src/**/*.{ts,tsx,mts,cts}"],
      ignores: ["packages/engine-bridge/src/host/**"],
      rules: {
        "no-restricted-imports": composeRestrictedImports(
          DEEP_AND_RELATIVE_PATTERNS,
          HOST_SUBPATH_PATTERNS,
          APP_SPECIFIER_PATTERNS,
          ELECTRON_PATTERNS,
          NODE_PATTERNS,
          REACT_PATTERNS,
          disallowedWorkspacePackagePatterns("engine-bridge", "engine-bridge"),
        ),
      },
    },
    {
      name: "mahjong/boundaries/restrict-engine-bridge-host",
      files: ["packages/engine-bridge/src/host/**/*.{ts,tsx,mts,cts}"],
      rules: {
        "no-restricted-imports": composeRestrictedImports(
          DEEP_AND_RELATIVE_PATTERNS,
          APP_SPECIFIER_PATTERNS,
          ELECTRON_PATTERNS,
          REACT_PATTERNS,
          disallowedWorkspacePackagePatterns("engine-bridge-host", "engine-bridge"),
        ),
      },
    },
    {
      name: "mahjong/boundaries/restrict-game-storage-core",
      files: ["packages/game-storage/src/**/*.{ts,tsx,mts,cts}"],
      ignores: ["packages/game-storage/src/host/**"],
      rules: {
        "no-restricted-imports": composeRestrictedImports(
          DEEP_AND_RELATIVE_PATTERNS,
          HOST_SUBPATH_PATTERNS,
          APP_SPECIFIER_PATTERNS,
          ELECTRON_PATTERNS,
          NODE_PATTERNS,
          REACT_PATTERNS,
          disallowedWorkspacePackagePatterns("game-storage", "game-storage"),
        ),
      },
    },
    {
      name: "mahjong/boundaries/restrict-game-storage-host",
      files: ["packages/game-storage/src/host/**/*.{ts,tsx,mts,cts}"],
      rules: {
        "no-restricted-imports": composeRestrictedImports(
          DEEP_AND_RELATIVE_PATTERNS,
          APP_SPECIFIER_PATTERNS,
          ELECTRON_PATTERNS,
          REACT_PATTERNS,
          disallowedWorkspacePackagePatterns("game-storage-host", "game-storage"),
        ),
      },
    },
    {
      name: "mahjong/boundaries/restrict-game-store",
      files: ["packages/game-store/src/**/*.{ts,tsx,mts,cts}"],
      rules: {
        "no-restricted-imports": composeRestrictedImports(
          DEEP_AND_RELATIVE_PATTERNS,
          HOST_SUBPATH_PATTERNS,
          APP_SPECIFIER_PATTERNS,
          ELECTRON_PATTERNS,
          NODE_PATTERNS,
          REACT_PATTERNS,
          disallowedWorkspacePackagePatterns("game-store", "game-store"),
        ),
      },
    },
    {
      name: "mahjong/boundaries/restrict-table-renderer",
      files: ["packages/table-renderer/src/**/*.{ts,tsx,mts,cts}"],
      rules: {
        "no-restricted-imports": composeRestrictedImports(
          DEEP_AND_RELATIVE_PATTERNS,
          HOST_SUBPATH_PATTERNS,
          APP_SPECIFIER_PATTERNS,
          ELECTRON_PATTERNS,
          NODE_PATTERNS,
          REACT_PATTERNS,
          disallowedWorkspacePackagePatterns("table-renderer", "table-renderer"),
        ),
      },
    },
    {
      name: "mahjong/boundaries/restrict-table-gestures",
      files: ["packages/table-gestures/src/**/*.{ts,tsx,mts,cts}"],
      rules: {
        "no-restricted-imports": composeRestrictedImports(
          DEEP_AND_RELATIVE_PATTERNS,
          HOST_SUBPATH_PATTERNS,
          APP_SPECIFIER_PATTERNS,
          ELECTRON_PATTERNS,
          NODE_PATTERNS,
          REACT_PATTERNS,
          disallowedWorkspacePackagePatterns("table-gestures", "table-gestures"),
        ),
      },
    },
    {
      name: "mahjong/boundaries/restrict-ui",
      files: ["packages/ui/src/**/*.{ts,tsx,mts,cts}"],
      rules: {
        "no-restricted-imports": composeRestrictedImports(
          DEEP_AND_RELATIVE_PATTERNS,
          HOST_SUBPATH_PATTERNS,
          APP_SPECIFIER_PATTERNS,
          ELECTRON_PATTERNS,
          NODE_PATTERNS,
          disallowedWorkspacePackagePatterns("ui", "ui"),
        ),
      },
    },
    {
      name: "mahjong/boundaries/restrict-mahjong-app",
      files: ["packages/mahjong-app/src/**/*.{ts,tsx,mts,cts}"],
      rules: {
        "no-restricted-imports": composeRestrictedImports(
          DEEP_AND_RELATIVE_PATTERNS,
          HOST_SUBPATH_PATTERNS,
          APP_SPECIFIER_PATTERNS,
          ELECTRON_PATTERNS,
          NODE_PATTERNS,
          disallowedWorkspacePackagePatterns("mahjong-app", "mahjong-app"),
        ),
      },
    },
    {
      name: "mahjong/boundaries/restrict-qa-harness",
      files: ["packages/qa-harness/src/**/*.{ts,tsx,mts,cts}"],
      rules: {
        "no-restricted-imports": composeRestrictedImports(
          DEEP_AND_RELATIVE_PATTERNS,
          HOST_SUBPATH_PATTERNS,
          APP_SPECIFIER_PATTERNS,
          ELECTRON_PATTERNS,
          REACT_PATTERNS,
          disallowedWorkspacePackagePatterns("qa-harness", "qa-harness"),
        ),
      },
    },
    {
      name: "mahjong/boundaries/restrict-app-renderer",
      files: ["apps/*/src/renderer/**/*.{ts,tsx,mts,cts}"],
      rules: {
        "no-restricted-imports": composeRestrictedImports(
          DEEP_AND_RELATIVE_PATTERNS,
          HOST_SUBPATH_PATTERNS,
          ELECTRON_PATTERNS,
          NODE_PATTERNS,
          disallowedWorkspacePackagePatterns("app-renderer"),
        ),
      },
    },
    {
      name: "mahjong/boundaries/restrict-app-host-electron",
      files: [
        "apps/electron/src/main/**/*.{ts,tsx,mts,cts}",
        "apps/electron/src/preload/**/*.{ts,tsx,mts,cts}",
        "apps/electron/src/utility/**/*.{ts,tsx,mts,cts}",
      ],
      rules: {
        "no-restricted-imports": composeRestrictedImports(
          DEEP_AND_RELATIVE_PATTERNS,
          REACT_PATTERNS,
          disallowedWorkspacePackagePatterns("app-host-electron"),
        ),
      },
    },
    {
      name: "mahjong/boundaries/restrict-app-host-web",
      files: ["apps/web/src/host/**/*.{ts,tsx,mts,cts}"],
      rules: {
        "no-restricted-imports": composeRestrictedImports(
          DEEP_AND_RELATIVE_PATTERNS,
          ELECTRON_PATTERNS,
          NODE_PATTERNS,
          REACT_PATTERNS,
          disallowedWorkspacePackagePatterns("app-host-web"),
        ),
      },
    },
  ];

  return [
    {
      name: "mahjong/boundaries/plugin",
      files: workspaceSourceGlobs,
      plugins: {
        boundaries,
      },
      settings: {
        ...buildResolverSettings(),
        "boundaries/legacy-warnings": false,
        "boundaries/elements-single-match": true,
        "boundaries/include": [
          "packages/*/src/**/*",
          "apps/*/src/**/*",
        ],
        "boundaries/ignore": [
          "**/*.test.{ts,tsx,mts,cts,js,mjs}",
          "**/*.spec.{ts,tsx,mts,cts,js,mjs}",
          "**/__tests__/**/*",
          "**/fixtures/**/*",
        ],
        "boundaries/elements": BOUNDARY_ELEMENTS,
      },
      rules: {
        "boundaries/element-types": [
          "error",
          {
            default: "disallow",
            message:
              'Boundary violation: "${file.type}" is not allowed to import "${dependency.type}".',
            rules: ELEMENT_TYPES_RULES,
          },
        ],
        "boundaries/entry-point": [
          "error",
          {
            default: "disallow",
            message:
              'Barrel violation: import "${dependency.type}" through its public index entry point, not internal files.',
            rules: ENTRY_POINT_RULES,
          },
        ],
        "boundaries/no-private": ["error", { allowUncles: false }],
        "boundaries/no-unknown-files": "error",
      },
    },
    ...layerRestrictionBlocks,
  ];
}
