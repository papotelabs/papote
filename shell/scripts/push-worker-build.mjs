// The push service worker (src/push/sw.ts) as one self-contained classic script with a stable
// name, `push-worker.js` at the bundle's root: a service worker registered once keeps its address,
// and a classic script needs no module support. Built by Vite apart from the app, with none of
// the app's plugins (no Solid): only what sw.ts imports, which stays pure (src/push/). `vite build`
// emits it beside index.html; the dev server answers /push-worker.js with a fresh build.

import { fileURLToPath } from "node:url";
import { build } from "vite";

/** The worker's file name, at the root of the bundle and of the origin. */
export const PUSH_WORKER_FILE = "push-worker.js";

const shellRoot = fileURLToPath(new URL("..", import.meta.url));
const entry = fileURLToPath(new URL("../src/push/sw.ts", import.meta.url));
const bindings = fileURLToPath(new URL("../../bindings", import.meta.url));

/**
 * Bundles the worker; answers its code. `minify` false keeps it readable (the dev server).
 * @param {{ minify?: boolean }} [options]
 * @returns {Promise<string>}
 */
export async function bundlePushWorker(options = {}) {
  const result = await build({
    configFile: false,
    root: shellRoot,
    logLevel: "silent",
    publicDir: false,
    resolve: { alias: [{ find: "@bindings", replacement: bindings }] },
    build: {
      write: false,
      target: "es2020",
      minify: options.minify ?? true,
      sourcemap: false,
      emptyOutDir: false,
      copyPublicDir: false,
      lib: { entry, formats: ["iife"], name: "papotePushWorker", fileName: () => PUSH_WORKER_FILE },
    },
  });
  const outputs = Array.isArray(result) ? result : [result];
  for (const out of outputs) {
    if (!("output" in out)) continue;
    for (const item of out.output) {
      if (item.type === "chunk" && item.isEntry) return item.code;
    }
  }
  throw new Error("the push worker was not bundled");
}

/**
 * The Vite plugin: `vite build` emits the worker beside index.html; the dev server answers
 * `/push-worker.js` with it (no cache, the right type).
 * @returns {import("vite").Plugin}
 */
export function pushWorker() {
  return {
    name: "papote-push-worker",
    configureServer(server) {
      server.middlewares.use((req, res, next) => {
        if ((req.url ?? "").split("?")[0] !== `/${PUSH_WORKER_FILE}`) {
          next();
          return;
        }
        bundlePushWorker({ minify: false }).then(
          (code) => {
            res.setHeader("Content-Type", "text/javascript; charset=utf-8");
            res.setHeader("Cache-Control", "no-cache");
            res.end(code);
          },
          (error) => { next(error); },
        );
      });
    },
    // Runs in `vite build` only.
    async generateBundle() {
      this.emitFile({ type: "asset", fileName: PUSH_WORKER_FILE, source: await bundlePushWorker() });
    },
  };
}
