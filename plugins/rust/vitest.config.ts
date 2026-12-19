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
    // The panel itself is shared with the TypeScript plugin, in @papote/plugin-common: counted here too.
    coverage: { include: ["views/**/*.ts", "../../packages/plugin-common/src/diagnostics/**/*.ts"], allowExternal: true },
  },
});
