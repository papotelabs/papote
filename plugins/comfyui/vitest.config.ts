import { defineConfig } from "vitest/config";

// The views' model and checks, and the tab and the card against a stand-in shell
// (test/fakeShell.ts) with a stand-in backend.
export default defineConfig({
  test: { include: ["test/**/*.test.ts"], environment: "node", coverage: { include: ["views/**", "shared/**"] } },
});
