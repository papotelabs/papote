import { defineConfig } from "vitest/config";

// The tab's logic and its view against a stand-in shell and backend, and the manifest; the
// backend's tests are cargo's.
export default defineConfig({
  test: {
    include: ["test/**/*.test.ts"],
    environment: "node",
    coverage: { include: ["views/**/*.ts"] },
  },
});
