import { defineConfig } from "vitest/config";

// The views' model (the key's line, the rate-limit meters, the status's look) and the tab and the
// panel run against a stand-in shell (test/fakeShell.ts) with a stand-in backend.
export default defineConfig({
  test: { include: ["test/**/*.test.ts"], environment: "node" },
});
