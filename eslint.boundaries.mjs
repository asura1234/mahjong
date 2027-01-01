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
 *   - app-host-web      -> ui-contract, engine-bridge, game-storage, qa-harness
 *                          (platform-neutral browser/Web-Worker host; no host subpaths, no electron, no node:*)
 */

import boundaries from "eslint-plugin-boundaries";
import { createTypeScriptImportResolver } from "eslint-import-resolver-typescript";

export const WORKSPACE_CODE_EXTS = "{ts,tsx,mts,cts,js,mjs,cjs}";

export const TEST_AND_FIXTURE_IGNORES = [
  `**/*.test.${WORKSPACE_CODE_EXTS}`,
  `**/*.spec.${WORKSPACE_CODE_EXTS}`,
  "**/__tests__/**",
  "**/fixtures/**",
];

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
    "game-storage",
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
      "Host subpaths (@mahjong/*/host) may only be imported from Node-capable desktop host wiring layers.",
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
 * Expand layer root directories into code globs and co-located test/fixture globs
 * so production blocks enforce NODE_PATTERNS while co-located Vitest tests/fixtures
 * can import `node:*` without weakening cross-layer, deep-import, or Electron bans.
 */
function buildLayerRestrictionBlocks({
  name,
  roots,
  ignores = [],
  basePatterns,
  forbidNodeInProd = true,
}) {
  const prodFiles = roots.map((root) => `${root}/**/*.${WORKSPACE_CODE_EXTS}`);
  if (!forbidNodeInProd) {
    return [
      {
        name,
        files: prodFiles,
        ...(ignores.length > 0 ? { ignores } : {}),
        rules: {
          "no-restricted-imports": composeRestrictedImports(...basePatterns),
        },
      },
    ];
  }

  const testFiles = roots.flatMap((root) => [
    `${root}/**/*.test.${WORKSPACE_CODE_EXTS}`,
    `${root}/**/*.spec.${WORKSPACE_CODE_EXTS}`,
    `${root}/**/__tests__/**/*.${WORKSPACE_CODE_EXTS}`,
    `${root}/**/fixtures/**/*.${WORKSPACE_CODE_EXTS}`,
  ]);

  return [
    {
      name,
      files: prodFiles,
      ignores: [...ignores, ...TEST_AND_FIXTURE_IGNORES],
      rules: {
        "no-restricted-imports": composeRestrictedImports(
          ...basePatterns,
          NODE_PATTERNS,
        ),
      },
    },
    {
      name: `${name}-tests`,
      files: testFiles,
      ...(ignores.length > 0 ? { ignores } : {}),
      rules: {
        "no-restricted-imports": composeRestrictedImports(...basePatterns),
      },
    },
  ];
}

/**
 * Ordered `boundaries/elements` descriptors (folder mode, the v7 default).
 * More specific paths (host subpaths, app-renderer, app-host-*) MUST precede
 * broader patterns so `boundaries/elements-single-match` selects the most specific
 * layer first.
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
 * and `eslint-plugin-import-x` (`import-x/resolver-next`).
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
    `packages/*/src/**/*.${WORKSPACE_CODE_EXTS}`,
    `apps/*/src/**/*.${WORKSPACE_CODE_EXTS}`,
  ];

  const layerRestrictionBlocks = [
    ...buildLayerRestrictionBlocks({
      name: "mahjong/boundaries/restrict-ui-contract",
      roots: ["packages/ui-contract/src"],
      basePatterns: [
        DEEP_AND_RELATIVE_PATTERNS,
        HOST_SUBPATH_PATTERNS,
        APP_SPECIFIER_PATTERNS,
        ELECTRON_PATTERNS,
        REACT_PATTERNS,
        disallowedWorkspacePackagePatterns("ui-contract", "ui-contract"),
      ],
    }),
    ...buildLayerRestrictionBlocks({
      name: "mahjong/boundaries/restrict-i18n",
      roots: ["packages/i18n/src"],
      basePatterns: [
        DEEP_AND_RELATIVE_PATTERNS,
        HOST_SUBPATH_PATTERNS,
        APP_SPECIFIER_PATTERNS,
        ELECTRON_PATTERNS,
        REACT_PATTERNS,
        disallowedWorkspacePackagePatterns("i18n", "i18n"),
      ],
    }),
    ...buildLayerRestrictionBlocks({
      name: "mahjong/boundaries/restrict-engine-bridge-core",
      roots: ["packages/engine-bridge/src"],
      ignores: ["packages/engine-bridge/src/host/**"],
      basePatterns: [
        DEEP_AND_RELATIVE_PATTERNS,
        HOST_SUBPATH_PATTERNS,
        APP_SPECIFIER_PATTERNS,
        ELECTRON_PATTERNS,
        REACT_PATTERNS,
        disallowedWorkspacePackagePatterns("engine-bridge", "engine-bridge"),
      ],
    }),
    ...buildLayerRestrictionBlocks({
      name: "mahjong/boundaries/restrict-engine-bridge-host",
      roots: ["packages/engine-bridge/src/host"],
      forbidNodeInProd: false,
      basePatterns: [
        DEEP_AND_RELATIVE_PATTERNS,
        APP_SPECIFIER_PATTERNS,
        ELECTRON_PATTERNS,
        REACT_PATTERNS,
        disallowedWorkspacePackagePatterns("engine-bridge-host", "engine-bridge"),
      ],
    }),
    ...buildLayerRestrictionBlocks({
      name: "mahjong/boundaries/restrict-game-storage-core",
      roots: ["packages/game-storage/src"],
      ignores: ["packages/game-storage/src/host/**"],
      basePatterns: [
        DEEP_AND_RELATIVE_PATTERNS,
        HOST_SUBPATH_PATTERNS,
        APP_SPECIFIER_PATTERNS,
        ELECTRON_PATTERNS,
        REACT_PATTERNS,
        disallowedWorkspacePackagePatterns("game-storage", "game-storage"),
      ],
    }),
    ...buildLayerRestrictionBlocks({
      name: "mahjong/boundaries/restrict-game-storage-host",
      roots: ["packages/game-storage/src/host"],
      forbidNodeInProd: false,
      basePatterns: [
        DEEP_AND_RELATIVE_PATTERNS,
        APP_SPECIFIER_PATTERNS,
        ELECTRON_PATTERNS,
        REACT_PATTERNS,
        disallowedWorkspacePackagePatterns("game-storage-host", "game-storage"),
      ],
    }),
    ...buildLayerRestrictionBlocks({
      name: "mahjong/boundaries/restrict-game-store",
      roots: ["packages/game-store/src"],
      basePatterns: [
        DEEP_AND_RELATIVE_PATTERNS,
        HOST_SUBPATH_PATTERNS,
        APP_SPECIFIER_PATTERNS,
        ELECTRON_PATTERNS,
        REACT_PATTERNS,
        disallowedWorkspacePackagePatterns("game-store", "game-store"),
      ],
    }),
    ...buildLayerRestrictionBlocks({
      name: "mahjong/boundaries/restrict-table-renderer",
      roots: ["packages/table-renderer/src"],
      basePatterns: [
        DEEP_AND_RELATIVE_PATTERNS,
        HOST_SUBPATH_PATTERNS,
        APP_SPECIFIER_PATTERNS,
        ELECTRON_PATTERNS,
        REACT_PATTERNS,
        disallowedWorkspacePackagePatterns("table-renderer", "table-renderer"),
      ],
    }),
    ...buildLayerRestrictionBlocks({
      name: "mahjong/boundaries/restrict-table-gestures",
      roots: ["packages/table-gestures/src"],
      basePatterns: [
        DEEP_AND_RELATIVE_PATTERNS,
        HOST_SUBPATH_PATTERNS,
        APP_SPECIFIER_PATTERNS,
        ELECTRON_PATTERNS,
        REACT_PATTERNS,
        disallowedWorkspacePackagePatterns("table-gestures", "table-gestures"),
      ],
    }),
    ...buildLayerRestrictionBlocks({
      name: "mahjong/boundaries/restrict-ui",
      roots: ["packages/ui/src"],
      basePatterns: [
        DEEP_AND_RELATIVE_PATTERNS,
        HOST_SUBPATH_PATTERNS,
        APP_SPECIFIER_PATTERNS,
        ELECTRON_PATTERNS,
        disallowedWorkspacePackagePatterns("ui", "ui"),
      ],
    }),
    ...buildLayerRestrictionBlocks({
      name: "mahjong/boundaries/restrict-mahjong-app",
      roots: ["packages/mahjong-app/src"],
      basePatterns: [
        DEEP_AND_RELATIVE_PATTERNS,
        HOST_SUBPATH_PATTERNS,
        APP_SPECIFIER_PATTERNS,
        ELECTRON_PATTERNS,
        disallowedWorkspacePackagePatterns("mahjong-app", "mahjong-app"),
      ],
    }),
    ...buildLayerRestrictionBlocks({
      name: "mahjong/boundaries/restrict-qa-harness",
      roots: ["packages/qa-harness/src"],
      forbidNodeInProd: false,
      basePatterns: [
        DEEP_AND_RELATIVE_PATTERNS,
        HOST_SUBPATH_PATTERNS,
        APP_SPECIFIER_PATTERNS,
        ELECTRON_PATTERNS,
        REACT_PATTERNS,
        disallowedWorkspacePackagePatterns("qa-harness", "qa-harness"),
      ],
    }),
    ...buildLayerRestrictionBlocks({
      name: "mahjong/boundaries/restrict-app-renderer",
      roots: ["apps/*/src/renderer"],
      basePatterns: [
        DEEP_AND_RELATIVE_PATTERNS,
        HOST_SUBPATH_PATTERNS,
        ELECTRON_PATTERNS,
        disallowedWorkspacePackagePatterns("app-renderer"),
      ],
    }),
    ...buildLayerRestrictionBlocks({
      name: "mahjong/boundaries/restrict-app-host-electron",
      roots: [
        "apps/electron/src/main",
        "apps/electron/src/preload",
        "apps/electron/src/utility",
      ],
      forbidNodeInProd: false,
      basePatterns: [
        DEEP_AND_RELATIVE_PATTERNS,
        REACT_PATTERNS,
        disallowedWorkspacePackagePatterns("app-host-electron"),
      ],
    }),
    ...buildLayerRestrictionBlocks({
      name: "mahjong/boundaries/restrict-app-host-web",
      roots: ["apps/web/src/host"],
      basePatterns: [
        DEEP_AND_RELATIVE_PATTERNS,
        HOST_SUBPATH_PATTERNS,
        ELECTRON_PATTERNS,
        REACT_PATTERNS,
        disallowedWorkspacePackagePatterns("app-host-web"),
      ],
    }),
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
        "boundaries/ignore": TEST_AND_FIXTURE_IGNORES,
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
