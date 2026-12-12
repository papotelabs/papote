import { defineConfig } from "vitest/config";

// The tab runs against a stand-in shell and backend (test/fakeShell.ts); the backend's tests are cargo's.
export default defineConfig({
  test: { include: ["test/**/*.test.ts"], environment: "node" },
});
