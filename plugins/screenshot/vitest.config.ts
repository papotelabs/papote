import { defineConfig } from "vitest/config";

// The camera view's state machine, run against a stand-in shell (test/fakeShell.ts).
export default defineConfig({
  test: { include: ["test/**/*.test.ts"], environment: "node" },
});
