import { defineConfig } from "vitest/config";

// The views' own logic, and the tab and the Dashboard panel run against a stand-in shell
// (test/fakeShell.ts). The backend's tests are Rust: `cargo test` in backend/.
export default defineConfig({
  test: {
    include: ["test/**/*.test.ts"],
    environment: "node",
    // The tellers bound to a plugin's words are shared with the other plugins, in @papote/plugin-common: counted here (test/wordedTellers.test.ts).
    coverage: { include: ["views/**/*.ts", "shared/**/*.ts", "../../packages/plugin-common/src/failures/**/*.ts"], allowExternal: true },
  },
});
