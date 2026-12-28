import { defineConfig } from "vitest/config";

// The Salt parser and its SVG drawing, the theme check, and Mermaid as the frame draws it: Mermaid
// 13 needs no DOM, so its drawings are read here too (test/mermaid.test.ts).
export default defineConfig({
  test: { include: ["test/**/*.test.ts"], environment: "node" },
});
