import { defineConfig } from "vitest/config";

// The Terminal tab (views/tab.ts) runs against a stand-in shell (test/fakeShell.ts) and a fake
// backend; the manifest is read as Papote's strict reader would need it. The backend's tests are
// cargo's, on a stand-in core.
export default defineConfig({
  test: {
    include: ["test/**/*.test.ts"],
    environment: "node",
    coverage: { include: ["views/**/*.ts"] },
  },
});
