import { defineConfig } from "vitest/config";

// The tab and its answer's check run against a stand-in shell (test/fakeShell.ts) with a stand-in
// backend.
export default defineConfig({
  test: { include: ["test/**/*.test.ts"], environment: "node" },
});
