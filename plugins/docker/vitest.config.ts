import { defineConfig } from "vitest/config";

// The views' logic (views/model.ts) and the tab run against a stand-in shell (test/fakeShell.ts) and
// a fake backend; the backend's tests are cargo's, on a fake engine. No Docker engine is needed.
export default defineConfig({
  test: {
    include: ["test/**/*.test.ts"],
    environment: "node",
    coverage: { include: ["views/**/*.ts"] },
  },
});
