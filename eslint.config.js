// Lints the repository's own scripts (scripts/), which no package's config reaches. It imports
// nothing, so it runs with the eslint of shell/ (`node shell/node_modules/eslint/bin/eslint.js scripts`,
// as scripts/prepush.mjs does): the shell, the packages and the plugins keep their own configs.
export default [
  { ignores: ["**/node_modules/**", "**/dist/**", "**/coverage/**"] },
  {
    files: ["scripts/**/*.mjs", "eslint.config.js"],
    languageOptions: {
      ecmaVersion: "latest",
      sourceType: "module",
      globals: { process: "readonly", console: "readonly", URL: "readonly", Buffer: "readonly" },
    },
    rules: {
      "no-undef": "error",
      "no-unused-vars": "error",
      "no-var": "error",
      "prefer-const": "error",
      eqeqeq: "error",
      "max-lines": ["error", { max: 500 }],
    },
  },
];
