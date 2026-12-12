import { defineConfig } from "vitest/config";

// The Salt parser and its SVG drawing, and the theme check; Mermaid itself is drawn in the app.
export default defineConfig({
  test: { include: ["test/**/*.test.ts"], environment: "node" },
});
