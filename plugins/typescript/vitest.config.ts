import { defineConfig } from "vitest/config";

// The Diagnostics panel's view against a stand-in shell, and the manifest; the backend's tests
// are cargo's.
export default defineConfig({
  test: {
    include: ["test/**/*.test.ts"],
    environment: "node",
    // Each test imports the view cold (`vi.resetModules`), which can take seconds on a Windows
    // runner while `pnpm check:plugins` builds and tests the other plugins beside it.
    testTimeout: 30_000,
    coverage: { include: ["views/**/*.ts"] },
  },
});
