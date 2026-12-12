import { defineConfig } from "vitest/config";

// The view's logic (the tree, the words, the answer checks); the backend's tests are cargo's.
export default defineConfig({
  test: { include: ["test/**/*.test.ts"], environment: "node" },
});
