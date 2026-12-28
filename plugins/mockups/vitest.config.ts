import { defineConfig } from "vitest/config";

// The shared format, the `ui` kind's HTML and the CSS rewriting run in Node; the views' logic too.
// The picture itself needs a browser's layout: it is checked in the app. The backend's tests are cargo's.
export default defineConfig({
  test: {
    include: ["test/**/*.test.ts"],
    environment: "node",
    // The tab's hosting, the folder-tree pane and the locale-bound view are shared with the Wiki plugin, in @papote/plugin-common: counted here.
    coverage: { include: ["views/**/*.ts", "frame/**/*.ts", "shared/**/*.ts", "../../packages/plugin-common/src/{foldertree,hosting,localized}/**/*.ts"], allowExternal: true },
  },
});
