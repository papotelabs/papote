import { defineConfig } from "vitest/config";

// The tab runs against a stand-in shell and backend (test/fakeShell.ts); the backend's tests are cargo's.
// The first test of each file imports the tab, transforming its whole module graph: about 0.7 s
// here, past vitest's default 5 s on a CI runner that builds and tests the other plugins' backends
// at the same time. A test cut off by the timeout leaves its tab running into the next one.
export default defineConfig({
  test: { include: ["test/**/*.test.ts"], environment: "node", testTimeout: 30_000 },
});
