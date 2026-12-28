// The crates of the Cargo workspace a pull request's changes can break, for CI's Rust job: the
// crates whose folder holds a changed file, every crate that depends on one of them (directly
// or not), and papote-guards, which reads every crate's sources. A file outside the crates that
// one is compiled from (COMPILED_IN) counts as a file of that crate. A change outside the crates
// that only some crates' tests read (a plugin's files, the pinned rtk) adds those crates; any
// other change, or none, means the whole workspace.
//
// Usage: node tools/ci/affected-crates.mjs <changed-files.txt> [--doc]
// Prints `all`, or the `-p <crate>` arguments for cargo, on one line. With --doc, only the
// crates that have a library (`cargo test --doc` refuses the others), or `none`.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

/**
 * Folders outside the crates that a crate is compiled from (`include_str!`), with that crate: a
 * change there is a change of the crate, so its dependents come too. docs/use-cases/: the pages
 * of the `workspaces` guide (crates/papote-core/src/housekeeping.rs).
 */
export const COMPILED_IN = { "docs/use-cases/": "papote-core" };
/** Crates whose tests read the plugins' folders (manifests, agents, the demo's build). */
export const READ_PLUGINS = ["papote-core", "papote-plugin-host", "papote-server", "papote-guards"];
/** Crates whose tests read tools/rtk/pin.json. */
export const READ_RTK = ["papote-server"];
/**
 * Crates whose tests start another crate's binary from beside their own executable: cargo
 * builds that binary only when its crate is selected too.
 */
export const NEEDS_BINARY = { "papote-server": ["papote-plugin-runner"], "papote-plugin-host": ["papote-plugin-runner"] };

/**
 * @typedef {{ name: string, dir: string, deps: string[], lib?: boolean }} Crate
 *   dir: its folder from the repository's root, `/`-separated, no trailing `/`;
 *   deps: the names of the workspace crates it depends on (normal, dev or build);
 *   lib: whether it has a library target.
 */

/**
 * The workspace crates from `cargo metadata --no-deps`, relative to `root`.
 * @param {{ packages: { name: string, manifest_path: string, dependencies: { name: string, path?: string }[], targets?: { kind: string[] }[] }[] }} metadata
 * @param {string} root
 * @returns {Crate[]}
 */
export function cratesOf(metadata, root) {
  const norm = (p) => p.replace(/\\/g, "/");
  const top = norm(root).replace(/\/$/, "") + "/";
  const names = new Set(metadata.packages.map((p) => p.name));
  return metadata.packages.map((p) => {
    const manifest = norm(p.manifest_path);
    const dir = (manifest.startsWith(top) ? manifest.slice(top.length) : manifest).replace(/\/Cargo\.toml$/, "");
    const deps = [...new Set(p.dependencies.filter((d) => d.path !== undefined && names.has(d.name)).map((d) => d.name))];
    const lib = (p.targets ?? []).some((t) => t.kind.some((k) => k === "lib" || k.endsWith("lib")));
    return { name: p.name, dir, deps, lib };
  });
}

/**
 * The crates of `affected` that have a library, for `cargo test --doc`.
 * @param {"all" | string[]} affected
 * @param {Crate[]} crates
 * @returns {"all" | string[]}
 */
export function withLibrary(affected, crates) {
  if (affected === "all") return "all";
  const libs = new Set(crates.filter((c) => c.lib).map((c) => c.name));
  return affected.filter((n) => libs.has(n));
}

/**
 * The crates to test for `changed`, or `"all"`.
 * @param {string[]} changed paths from the repository's root, `/`-separated
 * @param {Crate[]} crates
 * @returns {"all" | string[]} crate names, sorted
 */
export function affectedCrates(changed, crates) {
  const files = changed.map((f) => f.trim()).filter((f) => f !== "");
  if (files.length === 0) return "all";
  const direct = new Set();
  const extra = new Set();
  for (const file of files) {
    const owner = crates.filter((c) => file.startsWith(`${c.dir}/`)).sort((a, b) => b.dir.length - a.dir.length)[0];
    const compiledIn = Object.keys(COMPILED_IN).find((dir) => file.startsWith(dir));
    if (owner !== undefined) direct.add(owner.name);
    else if (compiledIn !== undefined) direct.add(COMPILED_IN[compiledIn]);
    else if (file.startsWith("plugins/") || file.startsWith("packages/plugin/")) READ_PLUGINS.forEach((c) => extra.add(c));
    else if (file.startsWith("tools/rtk/")) READ_RTK.forEach((c) => extra.add(c));
    else if (file === ".config/nextest.toml") extra.add("papote-guards");
    else return "all";
  }
  // Every crate that depends on a changed one, to a fixed point.
  const dependents = new Map(crates.map((c) => [c.name, /** @type {string[]} */ ([])]));
  for (const c of crates) for (const d of c.deps) dependents.get(d)?.push(c.name);
  const out = new Set(direct);
  const todo = [...direct];
  while (todo.length > 0) {
    for (const up of dependents.get(todo.pop()) ?? []) if (!out.has(up)) { out.add(up); todo.push(up); }
  }
  for (const c of extra) out.add(c);
  for (const c of [...out]) for (const bin of NEEDS_BINARY[c] ?? []) out.add(bin);
  const known = new Set(crates.map((c) => c.name));
  const names = [...out, "papote-guards"].filter((n) => known.has(n));
  return names.length >= crates.length ? "all" : [...new Set(names)].sort();
}

/** @param {"all" | string[]} affected */
export function cargoArgs(affected) {
  if (affected === "all") return "all";
  return affected.length === 0 ? "none" : affected.map((n) => `-p ${n}`).join(" ");
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const changed = readFileSync(process.argv[2], "utf8").split(/\r?\n/);
  const metadata = JSON.parse(execFileSync("cargo", ["metadata", "--format-version", "1", "--no-deps", "--locked"], { maxBuffer: 1 << 26 }).toString());
  const crates = cratesOf(metadata, metadata.workspace_root);
  const affected = affectedCrates(changed, crates);
  console.log(cargoArgs(process.argv.includes("--doc") ? withLibrary(affected, crates) : affected));
}
