import js from "@eslint/js";
import solid from "eslint-plugin-solid/configs/typescript";
import tseslint from "typescript-eslint";

/**
 * Screens that still draw some raw controls, each waiting on a library component the contract
 * lacks. Remove a file from here once it is migrated: the rule then holds it.
 */
const NOT_MIGRATED = [
  // The palette is a modal combobox (a field driving a listbox): the contract has no such component.
  "src/ui/keys/Palette.tsx",
];

export default tseslint.config(
  { ignores: ["dist", "node_modules", "coverage"] },
  js.configs.recommended,
  ...tseslint.configs.strictTypeChecked,
  {
    languageOptions: {
      parserOptions: { projectService: true, tsconfigRootDir: import.meta.dirname },
    },
  },
  { files: ["src/**/*.{ts,tsx}"], ...solid },
  {
    files: ["src/**/*.{ts,tsx}"],
    rules: {
      // decideInstall (state/preflightWatch.ts) calls its callbacks from an effect.
      "solid/reactivity": ["warn", { customReactiveFunctions: ["decidePreflight"] }],
    },
  },
  {
    // The shell's own UI draws only the component library's controls (src/ui/lib), the same
    // drawing plugin views get, so the two look and behave alike.
    files: ["src/ui/**/*.tsx"],
    ignores: ["src/ui/lib/**", ...NOT_MIGRATED],
    rules: {
      "no-restricted-syntax": [
        "error",
        ...["button", "input", "select", "textarea", "dialog"].map((tag) => ({
          selector: `JSXOpeningElement[name.name='${tag}']`,
          message: `Use the component library (src/ui/lib: Button, IconButton, TextField, TextArea, Select, Checkbox, SwitchControl, Segmented, RadioGroup, Listbox, Chip, Rail, Splitter, Dialog, Menu, Popover, Tabs), not a raw <${tag}>.`,
        })),
      ],
    },
  },
  {
    rules: {
      "@typescript-eslint/no-explicit-any": "error",
      "@typescript-eslint/ban-ts-comment": "error",
      "@typescript-eslint/restrict-template-expressions": ["error", { allowNumber: true }],
      "max-lines": ["error", { max: 500 }],
    },
  },
  {
    // theme-boot.js: a classic script index.html runs before the first paint; view-prelude.js: the
    // module every view worker imports first (src/plugins/workerPrelude.ts).
    files: ["public/**/*.js"],
    ...tseslint.configs.disableTypeChecked,
    languageOptions: {
      ...tseslint.configs.disableTypeChecked.languageOptions,
      sourceType: "script",
      globals: { document: "readonly", localStorage: "readonly", globalThis: "readonly" },
    },
  },
  {
    files: ["scripts/**/*.mjs", "eslint.config.js", "vite.config.ts", "vitest.config.ts"],
    ...tseslint.configs.disableTypeChecked,
    languageOptions: {
      ...tseslint.configs.disableTypeChecked.languageOptions,
      globals: { process: "readonly", console: "readonly", URL: "readonly", Buffer: "readonly", setTimeout: "readonly" },
    },
  },
);
