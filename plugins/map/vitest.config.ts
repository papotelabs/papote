import { defineConfig } from "vitest/config";

// The views' own logic, and the tab and the Dashboard panel run against a stand-in shell
// (test/fakeShell.ts). The backend's tests are Rust: `cargo test` in backend/.
export default defineConfig({
  test: {
    include: ["test/**/*.test.ts"],
    environment: "node",
    coverage: { include: ["views/**/*.ts", "shared/**/*.ts"] },
  },
});
