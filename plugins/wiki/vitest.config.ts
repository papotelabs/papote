import { defineConfig } from "vitest/config";

// The views' logic (addresses, folders, words, answer checks), and the tab and the Pages pane run
// against a stand-in shell (test/fakeShell.ts); the backend's tests are cargo's.
export default defineConfig({
  test: { include: ["test/**/*.test.ts"], environment: "node" },
});
