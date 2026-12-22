// Lints the repository's own scripts (scripts/), the release and dev tools (tools/) and the plugins'
// views (plugins/*/views), which no package's config reaches (the shell, packages/plugin and the
// plugins' typecheck keep theirs). It runs with the eslint of shell/, as scripts/prepush.mjs does
// (`node shell/node_modules/eslint/bin/eslint.js scripts tools "plugins/*/views/**/*.ts"`): the two
// packages it needs are read from shell/node_modules, so the root installs nothing. The rules are
// those of correctness and security (ESLint's and typescript-eslint's recommended sets, no type
// information, which the plugins' own `tsc` already checks), not style.
import { createRequire } from "node:module";

const require = createRequire(new URL("./shell/package.json", import.meta.url));
const js = require("@eslint/js");
const tseslint = require("typescript-eslint");

const NODE_GLOBALS = {
  process: "readonly", console: "readonly", URL: "readonly", URLSearchParams: "readonly", Buffer: "readonly",
  setTimeout: "readonly", clearTimeout: "readonly", setInterval: "readonly", clearInterval: "readonly",
  setImmediate: "readonly", AbortController: "readonly", AbortSignal: "readonly", TextDecoder: "readonly",
  TextEncoder: "readonly", fetch: "readonly", structuredClone: "readonly", queueMicrotask: "readonly",
  AggregateError: "readonly",
};

const VIEWS = ["plugins/*/views/**/*.ts"];
const NODE_FILES = ["scripts/**/*.mjs", "tools/**/*.mjs", "eslint.config.js"];

/** The same rules in these files only. */
const only = (files, configs) => configs.map((c) => ({ ...c, files }));

export default [
  { ignores: ["**/node_modules/**", "**/dist/**", "**/coverage/**"] },
  ...only(NODE_FILES, [js.configs.recommended]),
  {
    files: NODE_FILES,
    languageOptions: { ecmaVersion: "latest", sourceType: "module", globals: NODE_GLOBALS },
    rules: {
      "no-undef": "error",
      "no-unused-vars": ["error", { caughtErrors: "none", argsIgnorePattern: "^_", varsIgnorePattern: "^_", ignoreRestSiblings: true }],
      // Style, not correctness: kept off so the set stays reviewable.
      "no-useless-assignment": "off",
      "no-useless-escape": "off",
      "no-control-regex": "off",
      "no-irregular-whitespace": ["error", { skipComments: true, skipRegExps: true, skipTemplates: true, skipStrings: true }],
      "no-var": "error",
      "prefer-const": "error",
      eqeqeq: ["error", "always", { null: "ignore" }],
      "no-eval": "error",
      "no-implied-eval": "error",
      "no-new-func": "error",
      "max-lines": ["error", { max: 500 }],
    },
  },
  // The views run in a worker: TypeScript, checked by each plugin's `tsc`; here only what it cannot see.
  ...only(VIEWS, [js.configs.recommended, ...tseslint.configs.recommended]),
  {
    files: VIEWS,
    rules: {
      "no-undef": "off",
      "no-useless-assignment": "off",
      "no-useless-escape": "off",
      "no-control-regex": "off",
      "@typescript-eslint/no-unused-vars": ["error", { caughtErrors: "none", argsIgnorePattern: "^_", varsIgnorePattern: "^_", ignoreRestSiblings: true, destructuredArrayIgnorePattern: "^_" }],
      "no-var": "error",
      "prefer-const": "error",
      eqeqeq: ["error", "always", { null: "ignore" }],
      "no-eval": "error",
      "no-implied-eval": "error",
      "no-new-func": "error",
      "@typescript-eslint/no-explicit-any": "error",
      "@typescript-eslint/ban-ts-comment": "error",
      // No max-lines here: prepush's 500-line guard knows the files that are long already.
    },
  },
];
