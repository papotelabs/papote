import { defineConfig } from "vitest/config";

// The views' own logic, and the tab against a stand-in shell (test/fakeShell.ts). The backend's
// tests are Rust: `cargo test` in backend/.
export default defineConfig({
  test: {
    include: ["test/**/*.test.ts"],
    environment: "node",
    // The tellers bound to a plugin's words are shared with the other plugins, in @papote/plugin-common (tested there and in Map); the Place and the form's Save feedback are shared with Runner: counted here.
    coverage: { include: ["views/**/*.ts", "shared/**/*.ts", "../../packages/plugin-common/src/{place,saveform}/**/*.ts"], allowExternal: true },
  },
});
