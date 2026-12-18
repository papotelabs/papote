import { defineConfig } from "vitest/config";

// The views' model (sign-in state, the status words, the panel's service filter) and the tab and
// the panel run against a stand-in shell (test/fakeShell.ts) with a stand-in backend.
export default defineConfig({
  test: { include: ["test/**/*.test.ts"], environment: "node" },
});
