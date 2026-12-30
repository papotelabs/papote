// The dev loop's one version of the shell's sources: a Vite plugin, added by vite.config.ts only
// under the dev loop (dev-server-options.mjs, `inDevLoop`).
//
// There Vite neither watches nor reloads, so it never invalidates a module it has transformed; but
// a module first asked for later (a lazy page such as Settings, after a pull or an agent's edit)
// would be read from the disk as it is then, beside the old transforms of the modules it imports:
// a new SettingsView importing an export the old remotePlugins.ts never had, and a blank window.
// So this reads the sources into memory when the server starts and answers every `load` of them
// from that copy: every module served is of the files present at the start, until the loop
// restarts Vite. Its `resolveId` finds a file deleted since in the copy too.
//
// What still reads the disk: index.html and public/ (served as files), assets fetched by URL
// (`?url`, `?worker`), and Tailwind, which scans src/ and reads the stylesheets a stylesheet
// `@import`s by itself; `warm` transforms the entry at once, so that happens at the start too, and
// with no watcher it is never done again.

import { readFileSync, readdirSync } from "node:fs";
import { dirname, extname, isAbsolute, join, posix, resolve, win32 } from "node:path";
import { URLSearchParams } from "node:url";

/** What is kept: the text files the shell imports as modules. Anything else is left to Vite. */
const KEPT = new Set([".ts", ".tsx", ".mts", ".js", ".jsx", ".mjs", ".cjs", ".json", ".css"]);
/** How an import without its extension names a file, as Vite's resolver tries them. */
const TRIED = ["", ".ts", ".tsx", ".mts", ".js", ".jsx", ".mjs", ".json", "/index.ts", "/index.tsx", "/index.js", "/index.jsx"];
/** Queries asking for a URL or a worker, not the module's text: Vite fetches those itself. */
const AS_URL = ["url", "worker", "sharedworker"];

/**
 * A path as the copy's key: absolute, `/`-separated, and lower-case on Windows, whose file names
 * ignore case (Vite writes `C:/…`, a resolver may give `c:\…`).
 * @param {string} file
 * @param {NodeJS.Platform} [platform]
 */
export function keyOf(file, platform = process.platform) {
  return platform === "win32" ? win32.resolve(file).replaceAll("\\", "/").toLowerCase() : posix.resolve(file);
}

/** A path as Vite writes an id: absolute and `/`-separated. @param {string} file */
function idOf(file) {
  return resolve(file).replaceAll("\\", "/");
}

/** An id's file and its query (`?raw`), apart. @param {string} id */
function split(id) {
  const at = id.indexOf("?");
  return at < 0 ? { file: id, query: "" } : { file: id.slice(0, at), query: id.slice(at) };
}

/**
 * Every kept file under `roots` (folders, or single files), read now.
 * @param {readonly string[]} roots
 * @returns {Map<string, { id: string, text: string }>}
 */
export function readSources(roots) {
  /** @type {Map<string, { id: string, text: string }>} */
  const files = new Map();
  const keep = (/** @type {string} */ file) => {
    if (KEPT.has(extname(file))) files.set(keyOf(file), { id: idOf(file), text: readFileSync(file, "utf-8") });
  };
  const walk = (/** @type {string} */ dir) => {
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const path = join(dir, entry.name);
      if (entry.isDirectory()) {
        if (entry.name !== "node_modules") walk(path);
      } else if (entry.isFile()) keep(path);
    }
  };
  for (const root of roots) {
    if (KEPT.has(extname(root))) keep(root);
    else walk(root);
  }
  return files;
}

/**
 * @typedef {object} SnapshotOptions
 * @property {readonly string[]} roots Absolute folders or files whose sources are kept (never node_modules).
 * @property {readonly string[]} [warm] Entries transformed as the server starts (`server.warmup.clientFiles`).
 */

/**
 * The plugin. First in the list, `pre`: its `load` answers before Solid, Tailwind and Vite's own.
 * @param {SnapshotOptions} options
 * @returns {import("vite").Plugin}
 */
export function devSourceSnapshot(options) {
  const roots = options.roots.map((r) => ({ key: keyOf(r), file: KEPT.has(extname(r)) }));
  /** @type {Map<string, { id: string, text: string }>} */
  let files = new Map();
  let root = process.cwd();

  /** Whether `file` is one the copy answers for: kept, under a root. @param {string} file */
  const covered = (file) => {
    if (!KEPT.has(extname(file))) return false;
    const key = keyOf(file);
    return roots.some((r) => (r.file ? key === r.key : key.startsWith(`${r.key}/`)));
  };

  /**
   * The copy's file that `source` (a path, relative or absolute, or a `/@fs/` or root-relative URL)
   * names from `importer`, as Vite's resolver would have found it at the start; null when none.
   * @param {string} source
   * @param {string | undefined} importer
   */
  const fromStart = (source, importer) => {
    const { file, query } = split(source);
    /** @type {string[]} */
    const bases = [];
    if (file.startsWith("/@fs/")) bases.push(file.slice(file[6] === ":" ? 5 : 4));
    else if (file.startsWith("/")) bases.push(file, join(root, file));
    else if (isAbsolute(file)) bases.push(file);
    else bases.push(resolve(importer === undefined ? root : dirname(split(importer).file), file));
    for (const base of bases) {
      for (const ext of TRIED) {
        const hit = files.get(keyOf(base + ext));
        if (hit !== undefined) return hit.id + query;
      }
    }
    return null;
  };

  return {
    name: "papote-dev-source-snapshot",
    enforce: "pre",
    apply: "serve",
    config() {
      return options.warm === undefined ? undefined : { server: { warmup: { clientFiles: [...options.warm] } } };
    },
    configResolved(config) {
      root = config.root;
      files = readSources(options.roots);
      config.logger.info(`[dev-loop] Vite serves the shell's ${String(files.size)} source files as they were at its start.`);
    },
    async resolveId(source, importer, resolveOptions) {
      // A package name is no file of the shell's: left to the others. An alias (`@bindings/…`) comes back here as a path.
      const pathLike = source.startsWith(".") || source.startsWith("/") || isAbsolute(source);
      if (!pathLike || source.startsWith("\0")) return null;
      const found = await this.resolve(source, importer, { ...resolveOptions, skipSelf: true });
      if (found !== null && (found.external || !covered(split(found.id).file) || files.has(keyOf(split(found.id).file)))) return found;
      // Gone from the disk since the start, or new there: the start's file, when one answers.
      return fromStart(source, importer) ?? found;
    },
    load(id) {
      if (id.startsWith("\0")) return null;
      const { file, query } = split(id);
      if (!covered(file)) return null;
      const params = new URLSearchParams(query.slice(1));
      if (AS_URL.some((p) => params.has(p))) return null;
      const kept = files.get(keyOf(file));
      if (kept === undefined) {
        throw new Error(`${file} was added after the dev server started; the dev loop's restart serves it.`);
      }
      // As Vite's own `?raw` (the asset plugin), from the copy.
      return params.has("raw") ? `export default ${JSON.stringify(kept.text)};` : kept.text;
    },
  };
}
