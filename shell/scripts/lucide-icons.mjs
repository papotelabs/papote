// Writes the whole Lucide library's data from the pinned lucide-static package (the shell's
// devDependency, its version in pnpm-lock.yaml). Run from shell/ after changing that version:
//   pnpm icons:lucide   (node scripts/lucide-icons.mjs)
// It writes:
//   - src/ui/lib/lucide/drawings.json: every icon's drawing, and Lucide's older names (aliases) of
//     each, which the shell loads as its own chunk the first time a name it does not hold is drawn
//     (src/ui/lib/lucide/library.ts);
//   - src/ui/lib/lucide/tags.json: each icon's search words, loaded by a picker that offers the
//     whole library;
//   - ../packages/plugin/src/lucideNames.ts: every current name, for the SDK's ICON_CATALOGUE;
//   - ../tools/notices/vendored/lucide-LICENSE.txt: the package's licence (ISC, and MIT for the
//     icons taken from Feather), which the app's third-party notices carry.
// A drawing is a list of nodes: a path's `d` alone as a string, any other shape as [tag, attrs].
// Only the SVG shapes and attributes Lucide uses are accepted; anything else fails the run.

import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

/** @typedef {string | [string, Record<string, string>]} DrawNode */

export const SHAPES = new Set(["path", "circle", "rect", "line", "polyline", "polygon", "ellipse"]);
const ATTRIBUTES = new Set(["d", "cx", "cy", "r", "rx", "ry", "x", "y", "x1", "y1", "x2", "y2", "width", "height", "points", "fill", "stroke", "opacity", "transform"]);
export const NAME = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;

/** Lucide's PascalCase of a kebab name (`file-json-2` → `FileJson2`). @param {string} name */
export function pascal(name) {
  return name.split("-").map((w) => w.charAt(0).toUpperCase() + w.slice(1)).join("");
}

/**
 * Lucide's icon nodes, each checked and made compact. @param {string} name @param {unknown} nodes
 * @returns {DrawNode[]}
 */
export function compactNodes(name, nodes) {
  if (!Array.isArray(nodes) || nodes.length === 0) throw new Error(`${name}: no drawing`);
  return nodes.map((node) => {
    if (!Array.isArray(node) || typeof node[0] !== "string" || typeof node[1] !== "object" || node[1] === null) throw new Error(`${name}: a node is not [tag, attrs]`);
    const [tag, attrs] = /** @type {[string, Record<string, unknown>]} */ (node);
    if (!SHAPES.has(tag)) throw new Error(`${name}: <${tag}> is not a shape`);
    /** @type {Record<string, string>} */
    const kept = {};
    for (const [k, v] of Object.entries(attrs)) {
      if (k === "key") continue;
      if (!ATTRIBUTES.has(k) || (typeof v !== "string" && typeof v !== "number")) throw new Error(`${name}: attribute ${k} is not accepted`);
      kept[k] = String(v);
    }
    const keys = Object.keys(kept);
    return tag === "path" && keys.length === 1 && keys[0] === "d" ? String(kept.d) : [tag, kept];
  });
}

/**
 * The older names Lucide still exports, each to its current name: lucide-static's ESM entry
 * exports every name of one drawing on one line (`export { default as Home, default as House }
 * from './icons/house.mjs';`), and its `icons/` folder holds an SVG named after each kebab name.
 * @param {string} entry the ESM entry's text @param {readonly string[]} svgNames kebab names of icons/*.svg
 * @param {ReadonlySet<string>} current @returns {Record<string, string>}
 */
export function aliasesOf(entry, svgNames, current) {
  /** @type {Map<string, string>} */
  const byPascal = new Map();
  for (const m of entry.matchAll(/export\s*\{([^}]*)\}\s*from\s*'\.\/icons\/([a-z0-9-]+)\.mjs'/g)) {
    const [, list = "", file = ""] = m;
    for (const part of list.split(",")) {
      const as = /default\s+as\s+(\w+)/.exec(part)?.[1];
      if (as !== undefined) byPascal.set(as, file);
    }
  }
  /** @type {Record<string, string>} */
  const out = {};
  for (const name of [...svgNames].sort()) {
    if (current.has(name) || !NAME.test(name)) continue;
    const to = byPascal.get(pascal(name));
    if (to !== undefined && current.has(to)) out[name] = to;
  }
  return out;
}

/** One icon's search words: lowercase, each once, joined by commas. @param {unknown} tags */
export function tagLine(tags) {
  if (!Array.isArray(tags)) return "";
  const words = tags.filter((t) => typeof t === "string").map((t) => t.trim().toLowerCase().replaceAll(",", " ")).filter((t) => t !== "");
  return [...new Set(words)].join(",");
}

/** The SDK's file of names: a TypeScript tuple, a few names a line. @param {string} version @param {readonly string[]} names */
export function namesModule(version, names) {
  /** @type {string[]} */
  const lines = [];
  let line = "";
  for (const name of names) {
    const item = `${JSON.stringify(name)},`;
    if (line !== "" && line.length + item.length + 1 > 116) { lines.push(line); line = ""; }
    line = line === "" ? item : `${line} ${item}`;
  }
  if (line !== "") lines.push(line);
  return [
    `// Generated by shell/scripts/lucide-icons.mjs from lucide-static ${version}: do not edit.`,
    "// Every current Lucide icon name, in alphabetical order (forms.ts builds ICON_CATALOGUE from it).",
    "",
    "export const LUCIDE_ICON_NAMES = [",
    ...lines.map((l) => `  ${l}`),
    "] as const;",
    "",
  ].join("\n");
}

/** Reads the package at `pkg` and writes the four files. @param {string} pkg @param {string} shell */
export function generate(pkg, shell) {
  const version = String(JSON.parse(readFileSync(join(pkg, "package.json"), "utf8")).version);
  const nodes = /** @type {Record<string, unknown>} */ (JSON.parse(readFileSync(join(pkg, "icon-nodes.json"), "utf8")));
  const tags = /** @type {Record<string, unknown>} */ (JSON.parse(readFileSync(join(pkg, "tags.json"), "utf8")));
  const names = Object.keys(nodes).filter((n) => NAME.test(n)).sort();
  /** @type {Record<string, DrawNode[]>} */
  const icons = {};
  for (const name of names) icons[name] = compactNodes(name, nodes[name]);
  const svgNames = readdirSync(join(pkg, "icons")).filter((f) => f.endsWith(".svg")).map((f) => f.slice(0, -4));
  const aliases = aliasesOf(readFileSync(join(pkg, "dist", "esm", "lucide-static.mjs"), "utf8"), svgNames, new Set(names));
  /** @type {Record<string, string>} */
  const words = {};
  for (const name of names) {
    const line = tagLine(tags[name]);
    if (line !== "") words[name] = line;
  }
  const lucide = join(shell, "src", "ui", "lib", "lucide");
  writeFileSync(join(lucide, "drawings.json"), `${JSON.stringify({ version, icons, aliases })}\n`);
  writeFileSync(join(lucide, "tags.json"), `${JSON.stringify({ version, tags: words })}\n`);
  writeFileSync(join(shell, "..", "packages", "plugin", "src", "lucideNames.ts"), namesModule(version, names));
  writeFileSync(join(shell, "..", "tools", "notices", "vendored", "lucide-LICENSE.txt"), readFileSync(join(pkg, "LICENSE"), "utf8"));
  return { version, icons: names.length, aliases: Object.keys(aliases).length, tagged: Object.keys(words).length };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const shell = join(dirname(fileURLToPath(import.meta.url)), "..");
  const done = generate(join(shell, "node_modules", "lucide-static"), shell);
  console.log(`lucide-icons: lucide-static ${done.version}: ${String(done.icons)} icons, ${String(done.aliases)} older names, ${String(done.tagged)} with tags`);
}
