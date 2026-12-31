import { defineConfig } from "vitest/config";

// The views' logic (addresses, groups, answer checks), and the tab and the Changes pane run against
// a stand-in shell (test/fakeShell.ts); the backend's tests are cargo's.
export default defineConfig({
  test: {
    include: ["test/**/*.test.ts"],
    environment: "node",
    // The smoke scripts' shared helper is in @papote/plugin-common and tested here, against a stand-in runner.
    coverage: { include: ["views/**/*.ts", "shared/**/*.ts", "../../packages/plugin-common/src/runner-smoke.mjs"], allowExternal: true },
  },
});
