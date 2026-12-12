import { defineConfig } from "vitest/config";

// The layout functions (on the table the backend's tests run too), the view's model, and the tab
// run against a stand-in shell (test/fakeShell.ts).
export default defineConfig({
  test: { include: ["test/**/*.test.ts"], environment: "node" },
});
