import { defineConfig } from "vitest/config";

// The views' logic (addresses, folders, words, answer checks), and the tab and the Pages pane run
// against a stand-in shell (test/fakeShell.ts); the backend's tests are cargo's.
export default defineConfig({
  test: {
    include: ["test/**/*.test.ts"],
    environment: "node",
    // The tab's hosting, the folder-tree pane and the locale-bound view are shared with the Mockups plugin, in @papote/plugin-common: counted here.
    coverage: { include: ["views/**/*.ts", "shared/**/*.ts", "../../packages/plugin-common/src/{foldertree,hosting,localized}/**/*.ts"], allowExternal: true },
  },
});
