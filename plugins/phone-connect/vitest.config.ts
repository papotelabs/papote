import { defineConfig } from "vitest/config";

// The views run against a stand-in shell (test/fakeShell.ts) that answers the `papote:phone.*`
// host calls; the QR encoder has its own tests.
export default defineConfig({
  test: {
    include: ["test/**/*.test.ts"],
    environment: "node",
    coverage: { include: ["views/**/*.ts"] },
  },
});
