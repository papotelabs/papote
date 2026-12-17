import { defineConfig } from "vitest/config";

// The views' model (the provider's state, the key's source, the panel's service filter) and the tab
// and the panel run against a stand-in shell (test/fakeShell.ts) with a stand-in backend.
export default defineConfig({
  test: { include: ["test/**/*.test.ts"], environment: "node" },
});
