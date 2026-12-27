import { defineConfig } from "vitest/config";

// The tab's logic and its view against a stand-in shell and backend, and the manifest; the
// backend's tests are cargo's.
export default defineConfig({
  test: {
    include: ["test/**/*.test.ts"],
    environment: "node",
    // Each file's first test imports the view cold (`vi.resetModules`), which took over the
    // 5 s default on a Windows runner while `pnpm check:plugins` built and tested the other
    // plugins' backends beside it.
    testTimeout: 30_000,
    // The Place and the form's Save feedback are shared with the QA plugin, in @papote/plugin-common: counted here.
    coverage: { include: ["views/**/*.ts", "../../packages/plugin-common/src/{place,saveform}/**/*.ts"], allowExternal: true },
  },
});
