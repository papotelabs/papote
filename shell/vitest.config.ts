import { defineConfig, mergeConfig } from "vitest/config";
import viteConfig from "./vite.config.ts";

export default mergeConfig(
  viteConfig,
  defineConfig({
    test: {
      include: ["test/**/*.test.ts"],
      environment: "node",
      // Each test starts with no kept UI state (state/kept.ts): nothing to reset by hand.
      setupFiles: ["test/keptSetup.ts"],
      // test/theme.test.ts and test/breakpoints.test.ts read the stylesheets as text (`?raw`).
      css: { include: [/styles\/[a-z]+\.css/] },
      // Run the Markdown parser through Vite, so its entity decoder takes the alias of
      // vite.config.ts (the plain-JS table) as the built shell does.
      server: { deps: { inline: [/mdast-util-/, /micromark/, /decode-named-character-reference/] } },
    },
  }),
);
