import { realpathSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig, type Plugin } from "vite";
import tailwindcss from "@tailwindcss/vite";
import solid from "vite-plugin-solid";
import { expandBreakpoints } from "./src/styles/breakpoints.ts";
import { devServerOptions, inDevLoop } from "./scripts/dev-server-options.mjs";
import { devSourceSnapshot } from "./scripts/dev-source-snapshot.mjs";
import { malformedPageRoute } from "./scripts/malformed-page-route.mjs";
import { pushWorker } from "./scripts/push-worker-build.mjs";
import { XTERM_PATCHED, xtermFrozenPrototype } from "./scripts/xterm-frozen-prototype.mjs";

/** The dev-only seam that hands the sidecar's port and token to the page (see src/api/launch.ts). */
const DEV_LAUNCH_ID = "virtual:papote-dev-launch";

/**
 * `scripts/papote-dev.mjs` starts `papote-server`, then this Vite server with `PAPOTE_DEV_PORT` and
 * `PAPOTE_DEV_TOKEN` in its environment. The module exists only while serving: a production
 * build resolves it to `null`, and `launch.ts` imports it only under `import.meta.env.DEV`,
 * so the token never reaches a built bundle.
 */
function papoteDevLaunch(): Plugin {
  let serving = false;
  return {
    name: "papote-dev-launch",
    configResolved(config) {
      serving = config.command === "serve";
    },
    resolveId(id) {
      return id === DEV_LAUNCH_ID ? `\0${DEV_LAUNCH_ID}` : null;
    },
    load(id) {
      if (id !== `\0${DEV_LAUNCH_ID}`) return null;
      const port = Number(process.env.PAPOTE_DEV_PORT);
      const token = process.env.PAPOTE_DEV_TOKEN ?? "";
      if (!serving || !Number.isInteger(port) || port <= 0 || !/^[0-9a-f]{32,128}$/.test(token)) {
        return "export default null;";
      }
      return `export default ${JSON.stringify({ port, token })};`;
    },
  };
}

/**
 * `bp(regular)` / `bp(wide)` in the shell's stylesheets become the shared breakpoints of
 * src/styles/breakpoints.ts, before any other CSS step (a custom property cannot sit in a query).
 */
function breakpointsPlugin(): Plugin {
  return {
    name: "papote-breakpoints",
    enforce: "pre",
    transform(code, id) {
      const [file = id, query = ""] = id.split("?");
      // `?raw` is the file's text as written (the tests read it so).
      if (!file.endsWith(".css") || /(^|&)raw(&|=|$)/.test(query) || !code.includes("bp(")) return null;
      return { code: expandBreakpoints(code, file), map: null };
    },
  };
}

/**
 * The Markdown parser's entity decoder, as its plain-JS entry (a table). Its `browser` entry
 * decodes through a DOM element's innerHTML: harmless for the names micromark lets through, but
 * the shell keeps no HTML sink at all, and the table needs no DOM (the tests run in Node).
 */
const markdownPackage = realpathSync(fileURLToPath(new URL("./node_modules/mdast-util-from-markdown/package.json", import.meta.url)));
const entityDecoder = createRequire(markdownPackage).resolve("decode-named-character-reference");

/**
 * pdf.js's legacy build, where `ui-pdf`'s worker is served from in dev (`?url`, src/ui/plugins/
 * pdfEngine.ts): pnpm keeps it outside this folder, and the worker's URL is fetched as is, not
 * imported, so the folder is named in `server.fs.allow`.
 */
const pdfjsPackage = realpathSync(fileURLToPath(new URL("./node_modules/pdfjs-dist/package.json", import.meta.url)));
const pdfjsBuild = join(dirname(pdfjsPackage), "legacy", "build");

const fromHere = (path: string) => fileURLToPath(new URL(path, import.meta.url));

/**
 * Under the desktop dev loop only: every shell source served comes from the copy read at the
 * server's start (scripts/dev-source-snapshot.mjs), the repository's files the shell imports with
 * it (the same as `server.fs.allow`'s). First, so its `load` answers before the others'.
 */
const snapshot = inDevLoop(process.env)
  ? [devSourceSnapshot({
      roots: [fromHere("./src"), fromHere("../bindings"), fromHere("../packages/plugin/src"), fromHere("../crates/papote-core/src/places.json")],
      warm: ["./src/main.tsx"],
    })]
  : [];

export default defineConfig({
  // pushWorker: the push service worker, its own bundle at /push-worker.js (scripts/push-worker-build.mjs).
  plugins: [...snapshot, malformedPageRoute(), breakpointsPlugin(), xtermFrozenPrototype(), tailwindcss(), solid(), papoteDevLaunch(), pushWorker()],
  // xterm and its WebGL addon are served as they are, not pre-bundled, so the plugin above reaches them in dev too.
  // Under the desktop dev loop the dependencies are bundled afresh at each start: a cache that misses one
  // makes Vite bundle again mid-load and ask the page to reload, which `hmr: false` never delivers, so the
  // window would stay on the boot screen (504, Outdated Optimize Dep).
  optimizeDeps: { exclude: XTERM_PATCHED, force: inDevLoop(process.env) },
  resolve: {
    alias: [
      { find: "@bindings", replacement: fileURLToPath(new URL("../bindings", import.meta.url)) },
      // The plugin contract from its source, so the shell needs no build of the package; plugins
      // use its built dist/ like any dependency (packages/plugin/README.md).
      { find: /^decode-named-character-reference$/, replacement: entityDecoder },
      { find: /^@papote\/plugin$/, replacement: fileURLToPath(new URL("../packages/plugin/src/index.ts", import.meta.url)) },
    ],
  },
  server: {
    host: "127.0.0.1",
    port: 1420,
    strictPort: true,
    // places.json: the core's table of shell places, which Settings' search reads (src/ui/settings/settingsSearchIndex.ts).
    fs: { allow: [".", "../bindings", "../packages/plugin/src", "../crates/papote-core/src/places.json", pdfjsBuild] },
    // Under the desktop dev loop: no watcher, no HMR, no reload, and the sources as they were at
    // the start (the snapshot above; see scripts/dev-server-options.mjs).
    ...devServerOptions(process.env),
  },
  preview: { host: "127.0.0.1", port: 1421, strictPort: true },
  build: { target: "es2022" },
});
