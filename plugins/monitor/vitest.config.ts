import { defineConfig } from "vitest/config";

// The views' shared logic (formats, charts, the polling store, the answers' checks) and the tab
// against a stand-in shell (test/fakeShell.ts) and a fake backend. No live process is needed.
export default defineConfig({
  test: {
    include: ["test/**/*.test.ts"],
    environment: "node",
    coverage: { include: ["views/**/*.ts"] },
  },
});
