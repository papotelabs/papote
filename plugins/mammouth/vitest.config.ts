import { defineConfig } from "vitest/config";

// The views' model (the check of the backend's answer, prices, tiers) and the tab and the panel
// run against a stand-in shell (test/fakeShell.ts) with a stand-in backend.
export default defineConfig({
  test: {
    include: ["test/**/*.test.ts"],
    environment: "node",
    // The tab and the panel are shared with the other key-based provider plugins, in @papote/plugin-common: counted here too.
    coverage: { include: ["views/**/*.ts", "../../packages/plugin-common/src/keyed/**/*.ts"], allowExternal: true },
  },
});
