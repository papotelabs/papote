// Rust files no crate includes: cargo skips a `.rs` file that no `mod` line (or Cargo.toml target)
// leads to, without a word, so its tests never run. This follows cargo's targets and the compiler's
// module paths from the text alone; what a macro generates is not seen.
import { posix } from "node:path";

/**
 * @typedef {{ name: string, paths: string[], inside: string[] }} ModLine a `mod name;`: its `#[path]`s and the inline modules around it
 * @typedef {{ mods: ModLine[], includes: string[] }} Links
 */

/** Blanks, comments, raw strings, strings, character literals, names, any other character. */
const TOKEN = /\s+|\/\/[^\n]*|\/\*[\s\S]*?\*\/|b?r(#*)"[\s\S]*?"\1|[bc]?"(?:\\[\s\S]|[^"\\])*"|b?'(?:\\(?:u\{[^}]*\}|x..|.)|[^\\'\n])'|(?:r#)?[A-Za-z_]\w*|[\s\S]/gy;

/** @param {string} text @returns {string[]} */
function tokensOf(text) {
  return (text.match(TOKEN) ?? []).filter((t) => !/^(?:\s|\/\/|\/\*)/u.test(t));
}

/** The index of the bracket that closes the one at `open`. @param {string[]} t @param {number} open */
function closing(t, open) {
  let depth = 0;
  for (let i = open; i < t.length; i++) {
    if (t[i] === "[") depth++;
    else if (t[i] === "]" && --depth === 0) return i;
  }
  return t.length;
}

/**
 * The files a Rust source leads to: its `mod name;` lines and its `include!("file.rs")`.
 * @param {string} text
 * @returns {Links}
 */
export function linksOf(text) {
  const t = tokensOf(text);
  /** @type {Links} */
  const links = { mods: [], includes: [] };
  /** The open braces: an inline module's name, or null for any other block. @type {(string | null)[]} */
  const open = [];
  /** @type {string[]} */
  let paths = [];
  for (let i = 0; i < t.length; i++) {
    if (t[i] === "#" && t[i + 1] === "[") {
      const end = closing(t, i + 1);
      for (let k = i; k < end; k++) if (t[k] === "path" && t[k + 1] === "=" && t[k + 2]?.startsWith('"')) paths.push(t[k + 2].slice(1, -1));
      i = end;
    } else if (t[i] === "mod" && t[i + 2] === ";") {
      links.mods.push({ name: t[i + 1].replace(/^r#/u, ""), paths, inside: open.filter((n) => n !== null) });
      paths = [];
      i += 2;
    } else if (t[i] === "mod" && t[i + 2] === "{") {
      open.push(paths[0] ?? t[i + 1]);
      paths = [];
      i += 2;
    } else if (t[i] === "include" && t[i + 1] === "!" && t[i + 3]?.startsWith('"')) links.includes.push(t[i + 3].slice(1, -1));
    else if (t[i] === "{") open.push(null);
    else if (t[i] === "}") open.pop();
    else if (t[i] === ";") paths = [];
  }
  return links;
}

/** The kinds of target cargo also finds by itself: its folder and the key that turns that off. */
const KINDS = { bin: ["src/bin", "autobins"], test: ["tests", "autotests"], bench: ["benches", "autobenches"], example: ["examples", "autoexamples"] };

/**
 * The root files of a crate's targets, those that exist among `files`.
 * @param {string} dir the crate's folder
 * @param {string} manifest its Cargo.toml's text
 * @param {Iterable<string>} files the crate's `.rs` files
 * @returns {string[]} [] for a manifest with no package (a workspace)
 */
export function crateRoots(dir, manifest, files) {
  /** @type {{ section: string, keys: Record<string, string> }[]} */
  const tables = [];
  for (const line of manifest.split(/\r?\n/u)) {
    const head = /^\s*\[+([^\]]+)\]/u.exec(line);
    if (head) tables.push({ section: head[1].trim(), keys: {} });
    const pair = /^\s*([\w-]+)\s*=\s*(?:"([^"]*)"|(\w+))/u.exec(line);
    if (!head && pair && tables.length > 0) tables[tables.length - 1].keys[pair[1]] = pair[2] ?? pair[3];
  }
  const pkg = tables.find((x) => x.section === "package")?.keys;
  if (pkg === undefined) return [];
  const all = new Set([...files].map((f) => posix.relative(dir, f)));
  const wanted = new Set(["src/lib.rs", pkg.build ?? "build.rs"]);
  if (pkg.autobins !== "false") wanted.add("src/main.rs");
  for (const { section, keys } of tables) {
    if (section !== "lib" && !(section in KINDS)) continue;
    if (keys.path !== undefined) wanted.add(posix.normalize(keys.path));
    else if (section !== "lib") for (const end of [".rs", "/main.rs"]) wanted.add(`${KINDS[section][0]}/${keys.name}${end}`);
    if (section === "bin" && keys.path === undefined) wanted.add("src/main.rs");
  }
  for (const [folder, auto] of Object.values(KINDS)) {
    if (pkg[auto] === "false") continue;
    for (const f of all) if (f.startsWith(`${folder}/`) && /^[^/]+(?:\/main)?\.rs$/u.test(f.slice(folder.length + 1))) wanted.add(f);
  }
  return [...wanted].filter((f) => all.has(f)).map((f) => posix.join(dir, f));
}

/**
 * The `.rs` files that belong to a crate's folder and that none of the crates' targets lead to.
 * @param {Map<string, string>} files the `.rs` and Cargo.toml files of the repository: posix path to text
 * @returns {string[]} sorted
 */
export function orphanRust(files) {
  const sources = [...files.keys()].filter((f) => f.endsWith(".rs"));
  const crates = new Set([...files.keys()].filter((f) => posix.basename(f) === "Cargo.toml").map((f) => posix.dirname(f)));
  /** @type {Map<string, string[]>} */
  const owned = new Map();
  for (const f of sources) {
    let dir = posix.dirname(f);
    while (!crates.has(dir) && dir !== ".") dir = posix.dirname(dir);
    if (crates.has(dir)) owned.set(dir, [...(owned.get(dir) ?? []), f]);
  }
  /** @type {Set<string>} */
  const seen = new Set();
  /** @type {Set<string>} */
  const reached = new Set();
  /** Follows `file`, whose `mod x;` lines look in `base`. @param {string} file @param {string} base */
  const follow = (file, base) => {
    const text = files.get(file);
    if (text === undefined || seen.has(`${file}\0${base}`)) return;
    seen.add(`${file}\0${base}`);
    reached.add(file);
    const dir = posix.dirname(file);
    const links = linksOf(text);
    for (const i of links.includes) follow(posix.join(dir, i), base);
    for (const m of links.mods) {
      const near = posix.join(base, ...m.inside);
      for (const p of m.paths) {
        const target = posix.join(m.inside.length > 0 ? near : dir, p);
        follow(target, posix.dirname(target));
      }
      follow(posix.join(near, `${m.name}.rs`), posix.join(near, m.name));
      follow(posix.join(near, m.name, "mod.rs"), posix.join(near, m.name));
    }
  };
  /** @type {string[]} */
  const orphans = [];
  const packages = [...owned].map(([dir, own]) => ({ own, roots: crateRoots(dir, files.get(posix.join(dir, "Cargo.toml")) ?? "", own) }));
  for (const { roots } of packages) for (const r of roots) follow(r, posix.dirname(r));
  for (const { own } of packages) orphans.push(...own.filter((f) => !reached.has(f)));
  return orphans.sort((a, b) => a.localeCompare(b));
}
