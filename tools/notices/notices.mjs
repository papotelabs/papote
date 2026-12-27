// Third-party notices: the licence of every piece of someone else's software a Papote artifact
// carries, with the licence texts, as one plain-text file. The app's file is made by build.mjs
// (`node tools/notices/build.mjs app`), each built-in plugin's by plugin.mjs from its own sources.
//
// Three sources, each turned into the same `Notices` shape, then merged and rendered:
// - Rust crates: `cargo about generate --format json` (cargo-about, pinned to CARGO_ABOUT_VERSION),
//   per binary's manifest, with the root about.toml (accepted licences, target, build and dev
//   dependencies left out). A crate published without its licence file gets cargo-about's standard
//   text of that licence (`standard` on the text).
// - npm packages: `pnpm licenses list --json` for a filter, then each package's LICENSE/COPYING,
//   NOTICE and third-party notices files (THIRD_PARTY_NOTICES: the licences of code the package
//   copied or ported) read from its folder. A package without a licence file is refused.
// - Files: components copied into the source tree (a vendored script, icon drawings) or fetched
//   by the build, each with the licence files that came with it.
//
// A component under the EPL (EPL-2.0 §3.1) must come with a statement of where its Source Code
// is: `sources`, keyed by `name@version`, puts one on an indented line under its entry. A pnpm
// package whose licence expression includes EPL and has no entry for its exact version throws,
// so a version bump cannot drop the statement.
//
// Nothing here is silent: a crate or package without a licence text, or with no licence at all,
// throws, so a build that runs this cannot ship without notices.

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { launch } from "../release-common/launch.mjs";
import { tool } from "../release-common/which.mjs";

/** The notices file's name, in the app's install folder and at a plugin package's root. */
export const NOTICES_FILE = "THIRD-PARTY-NOTICES.txt";

/** The cargo-about the notices are made with; another version is refused (its output may differ). */
export const CARGO_ABOUT_VERSION = "0.9.3";
export const CARGO_ABOUT_INSTALL = `cargo install cargo-about --locked --version ${CARGO_ABOUT_VERSION} --features cli`;

/**
 * @typedef {"rust" | "npm" | "file"} Kind
 * @typedef {{ kind: Kind, name: string, version: string, license: string, url?: string, source?: string }} Component
 *   `source`: a statement of where the Source Code is, shown under the component's line.
 * @typedef {{ title: string, text: string, usedBy: string[], standard?: boolean }} LicenceText
 *   `usedBy` holds componentKey()s; `standard`: the licence's standard text, the component having
 *   shipped none of its own.
 * @typedef {{ components: Component[], texts: LicenceText[] }} Notices
 * @typedef {(command: string, args: string[], cwd: string) => string} Run
 *   Runs a program, returning its stdout; throws when it fails.
 */

/** A component's identity across sources. @param {{ kind: Kind, name: string, version: string }} c */
export function componentKey(c) {
  return `${c.kind}:${c.name}@${c.version}`;
}

/** A licence expression that names no licence: refused. @param {string | undefined} expr */
export function isUnknownLicence(expr) {
  return !expr || /^(unknown|unlicensed|none|noassertion)$/i.test(expr.trim()) || /^see licen[cs]e in/i.test(expr.trim());
}

/** Licences that are not plain permissive ones, named in the CLI's summary. @param {string} expr */
export function isCopyleft(expr) {
  return /\b(A?GPL|LGPL|MPL|EPL|CDDL|SSPL|OSL|EUPL|CC-BY-SA|BUSL)\b/i.test(expr);
}

/** A licence expression that includes the EPL, whose source must be pointed to. @param {string} expr */
export function needsSource(expr) {
  return /\bEPL-/i.test(expr);
}

/**
 * The Notices of cargo-about's JSON output (`--format json`).
 * @param {{ crates: { package: { name: string, version: string, repository?: string | null, homepage?: string | null }, license: string }[],
 *   licenses: { name: string, id: string, text: string, source_path?: string | null, used_by: { crate: { name: string, version: string } }[] }[] }} json
 * @returns {Notices}
 */
export function fromCargoAbout(json) {
  const components = json.crates.map(({ package: p, license }) => {
    if (isUnknownLicence(license)) throw new Error(`crate ${p.name} ${p.version} has no licence`);
    /** @type {Component} */
    const c = { kind: "rust", name: p.name, version: p.version, license };
    const url = p.repository || p.homepage;
    if (url) c.url = url;
    return c;
  });
  const texts = json.licenses.map((l) => {
    /** @type {LicenceText} */
    const t = { title: `${l.name} (${l.id})`, text: l.text, usedBy: l.used_by.map((u) => componentKey({ kind: "rust", ...u.crate })) };
    if (!l.source_path) t.standard = true;
    return t;
  });
  return checked({ components, texts });
}

/**
 * A package's own third-party notices file, under its usual names: THIRD_PARTY_NOTICES,
 * THIRD-PARTY-NOTICES.txt, ThirdPartyNotices.md, ThirdPartyNoticeText.txt, THIRD-PARTY-LICENSES,
 * 3rd-party-licenses.txt.
 */
const THIRD_PARTY_FILE = /^(third|3rd)[-_.]?party[-_.]?(notices?|licen[cs]es?)(text)?([-._].*)?$/i;

/**
 * Licence, notice and third-party notices files among a folder's file names, sorted (by code
 * unit, the same on every machine). A name falls in one group at most.
 * @param {string[]} names
 */
export function licenceFileNames(names) {
  const sorted = [...names].sort();
  return {
    licences: sorted.filter((n) => /^(licen[cs]e|copying|unlicense)([-._].*)?$/i.test(n)),
    notices: sorted.filter((n) => /^notice([-._].*)?$/i.test(n)),
    thirdParty: sorted.filter((n) => THIRD_PARTY_FILE.test(n)),
  };
}

/**
 * The licence, notice and third-party notices files a package or component folder holds, in that
 * order, read as text.
 * @param {string} dir @returns {{ name: string, text: string }[]}
 */
export function readLicenceFiles(dir) {
  const names = fs.readdirSync(dir, { withFileTypes: true }).filter((e) => e.isFile()).map((e) => e.name);
  const { licences, notices, thirdParty } = licenceFileNames(names);
  return [...licences, ...notices, ...thirdParty].map((name) => ({ name, text: fs.readFileSync(path.join(dir, name), "utf8") }));
}

/**
 * The Notices of `pnpm licenses list --json`'s output: each package and version, with the
 * licence, NOTICE and third-party notices files its folder holds, each text used by that version.
 * @param {Record<string, { name: string, versions: string[], paths: string[], license: string, homepage?: string }[]>} json
 * @param {{ only?: string[], exclude?: RegExp[], licences?: Record<string, string>, sources?: Record<string, string>, read?: (dir: string) => { name: string, text: string }[] }} [o]
 *   `only`: keep these package names alone; `exclude`: drop names matching any; `licences`: the
 *   licence of a package version whose package.json names none (`"name@2.1.0": "MIT"`), read
 *   from its licence file by a person; it replaces what pnpm reports for that version only.
 *   `sources`: the source statement of a package version (`"name@0.12.1"`); a version whose
 *   licence includes the EPL (needsSource) and has none is refused.
 * @returns {Notices}
 */
export function fromPnpmLicenses(json, { only, exclude = [], licences = {}, sources = {}, read = readLicenceFiles } = {}) {
  /** @type {Notices} */
  const out = { components: [], texts: [] };
  for (const pkg of Object.values(json).flat()) {
    if (only && !only.includes(pkg.name)) continue;
    if (exclude.some((re) => re.test(pkg.name))) continue;
    pkg.versions.forEach((version, i) => {
      const license = licences[`${pkg.name}@${version}`] ?? pkg.license;
      if (isUnknownLicence(license)) throw new Error(`npm package ${pkg.name} ${version} has no licence`);
      /** @type {Component} */
      const c = { kind: "npm", name: pkg.name, version, license };
      if (pkg.homepage) c.url = pkg.homepage;
      const source = sources[`${pkg.name}@${version}`];
      if (source) c.source = source;
      else if (needsSource(license)) throw new Error(`npm package ${pkg.name} ${version} is under the EPL (${license}) and names no source: add it to the sources`);
      out.components.push(c);
      const files = read(pkg.paths[i]);
      if (!files.some((f) => licenceFileNames([f.name]).licences.length > 0)) {
        throw new Error(`npm package ${pkg.name} ${version} has no licence file in ${pkg.paths[i]}`);
      }
      for (const f of files) out.texts.push({ title: fileTitle(f.name, license), text: f.text, usedBy: [componentKey(c)] });
    });
  }
  if (only) {
    const missing = only.filter((n) => !out.components.some((c) => c.name === n));
    if (missing.length > 0) throw new Error(`not among the packages pnpm lists: ${missing.join(", ")}`);
  }
  return checked(out);
}

/** What `pnpm licenses list --json` prints for a package that depends on no npm package. */
const PNPM_NO_PACKAGES = "No licenses in packages found";

/**
 * `pnpm licenses list --json`'s output, parsed. Its plain-text answer for a project with no npm
 * dependency is no package; nothing at all means the filter matched no project, refused.
 * @param {string} stdout @param {string} filter
 * @returns {Record<string, { name: string, versions: string[], paths: string[], license: string, homepage?: string }[]>}
 */
export function parsePnpmLicenses(stdout, filter) {
  const out = stdout.trim();
  if (out === PNPM_NO_PACKAGES) return {};
  if (out === "") throw new Error(`pnpm lists nothing for --filter ${filter}: no such project?`);
  return JSON.parse(out);
}

/**
 * A text's heading: the licence and the file it came from, "NOTICE" for a notice file, or
 * "Third-party notices" for a package's own third-party notices, which hold other licences than
 * the package's.
 * @param {string} file @param {string} licence
 */
export function fileTitle(file, licence) {
  const { notices, thirdParty } = licenceFileNames([file]);
  if (thirdParty.length > 0) return `Third-party notices (${file})`;
  return notices.length > 0 ? `NOTICE (${file})` : `${licence} (${file})`;
}

/**
 * The Notices of components shipped as files (vendored, or fetched by the build), each with the
 * licence files that came with it. A missing file throws.
 * @param {{ name: string, version: string, license: string, url?: string, files: string[] }[]} entries
 * @returns {Notices}
 */
export function fileNotices(entries) {
  /** @type {Notices} */
  const out = { components: [], texts: [] };
  for (const e of entries) {
    /** @type {Component} */
    const c = { kind: "file", name: e.name, version: e.version, license: e.license };
    if (e.url) c.url = e.url;
    out.components.push(c);
    if (e.files.length === 0) throw new Error(`${e.name} names no licence file`);
    for (const f of e.files) {
      if (!fs.existsSync(f)) throw new Error(`${e.name}: ${f} is missing`);
      out.texts.push({ title: fileTitle(path.basename(f), e.license), text: fs.readFileSync(f, "utf8"), usedBy: [componentKey(c)] });
    }
  }
  return checked(out);
}

/** A text compared to others: line endings, trailing spaces and blank edges ignored. @param {string} text */
export function normaliseText(text) {
  return text.replace(/^﻿/, "").replace(/\r\n?/g, "\n").split("\n").map((l) => l.trimEnd()).join("\n").trim();
}

/**
 * One Notices of several: a component once (by componentKey), a text once (by its normalised
 * text, under the first title met), its users merged.
 * @param {Notices[]} list @returns {Notices}
 */
export function mergeNotices(list) {
  /** @type {Map<string, Component>} */
  const components = new Map();
  /** @type {Map<string, LicenceText>} */
  const texts = new Map();
  for (const n of list) {
    for (const c of n.components) if (!components.has(componentKey(c))) components.set(componentKey(c), c);
    for (const t of n.texts) {
      const body = normaliseText(t.text);
      const seen = texts.get(body);
      if (seen) {
        seen.usedBy = [...new Set([...seen.usedBy, ...t.usedBy])];
        seen.standard = seen.standard && t.standard;
      } else {
        texts.set(body, { ...t, text: body, usedBy: [...t.usedBy] });
      }
    }
  }
  return checked({ components: [...components.values()], texts: [...texts.values()] });
}

/** `n`, after checking each component has a text and each text a known user. @param {Notices} n */
function checked(n) {
  const keys = new Set(n.components.map(componentKey));
  const covered = new Set(n.texts.flatMap((t) => t.usedBy));
  const bare = n.components.filter((c) => !covered.has(componentKey(c)));
  if (bare.length > 0) throw new Error(`no licence text for ${bare.map(label).join(", ")}`);
  const strays = [...covered].filter((k) => !keys.has(k));
  if (strays.length > 0) throw new Error(`licence texts name components not listed: ${strays.join(", ")}`);
  return n;
}

/** How a component is shown. @param {Component} c */
function label(c) {
  return `${c.name} ${c.version}`;
}

const KIND_ORDER = /** @type {const} */ (["rust", "npm", "file"]);
const KIND_HEADING = { rust: "Rust crates", npm: "JavaScript packages", file: "Other components" };
const RULE = "-".repeat(79);

/** Components in the file's order: by kind, then name, then version. @param {Component[]} cs */
function sortComponents(cs) {
  return [...cs].sort((a, b) => KIND_ORDER.indexOf(a.kind) - KIND_ORDER.indexOf(b.kind) || a.name.localeCompare(b.name) || a.version.localeCompare(b.version, undefined, { numeric: true }));
}

/** How many components each licence expression covers, most first. @param {Notices} n @returns {[string, number][]} */
export function licenceCounts(n) {
  /** @type {Map<string, number>} */
  const counts = new Map();
  for (const c of n.components) counts.set(c.license, (counts.get(c.license) ?? 0) + 1);
  return [...counts].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
}

/**
 * What a build prints of the notices it wrote to `out`: the counts, each licence expression
 * with its count, and the components under one that is not plain permissive (isCopyleft).
 * @param {Notices} n @param {string} out @returns {string[]}
 */
export function summaryLines(n, out) {
  const kinds = KIND_ORDER.map((k) => `${n.components.filter((c) => c.kind === k).length} ${k}`).join(", ");
  const lines = [`${n.components.length} components (${kinds}), ${n.texts.length} licence texts: ${out}`];
  for (const [licence, count] of licenceCounts(n)) lines.push(`  ${String(count).padStart(4)}  ${licence}`);
  const copyleft = sortComponents(n.components.filter((c) => isCopyleft(c.license)));
  if (copyleft.length > 0) lines.push(`not plain permissive: ${copyleft.map((c) => `${label(c)} (${c.license})`).join(", ")}`);
  return lines;
}

/**
 * The notices file: a heading, the list of components by kind, then each distinct licence text
 * with the components it covers. With no component, a heading and a line saying so.
 * @param {Notices} n @param {{ product: string, intro?: string }} o
 */
export function renderNotices(n, { product, intro }) {
  if (n.components.length === 0) {
    return `THIRD-PARTY NOTICES: ${product}\n\n${product} includes no third-party software: everything in it is Papote's own.\n`;
  }
  const byKey = new Map(n.components.map((c) => [componentKey(c), c]));
  const lines = [
    `THIRD-PARTY NOTICES: ${product}`,
    "",
    intro ?? `${product} includes the third-party software listed below. Each part is distributed under its own licence, whose full text follows the list.`,
    "",
  ];
  for (const kind of KIND_ORDER) {
    const cs = sortComponents(n.components.filter((c) => c.kind === kind));
    if (cs.length === 0) continue;
    lines.push(`${KIND_HEADING[kind]} (${cs.length})`, "=".repeat(KIND_HEADING[kind].length + String(cs.length).length + 3));
    for (const c of cs) {
      lines.push(`${label(c)}  [${c.license}]${c.url ? `  ${c.url}` : ""}`);
      if (c.source) lines.push(`    ${c.source}`);
    }
    lines.push("");
  }
  lines.push("Licence texts", "=============", "");
  const texts = n.texts
    .map((t) => ({ ...t, users: sortComponents(t.usedBy.map((k) => /** @type {Component} */ (byKey.get(k)))) }))
    .sort((a, b) => a.title.localeCompare(b.title) || label(a.users[0]).localeCompare(label(b.users[0])));
  for (const t of texts) {
    lines.push(RULE, t.title, `Used by: ${t.users.map(label).join(", ")}`);
    if (t.standard) lines.push("(The standard text of this licence: these components were published without their own copy.)");
    lines.push(RULE, "", normaliseText(t.text), "");
  }
  return `${lines.join("\n").trimEnd()}\n`;
}

/**
 * The default Run: the program's stdout, or an error with its stderr. A bare name (`cargo`,
 * `pnpm`) is resolved here, on `env`'s PATH only, so nothing is looked up when a fake Run stands in.
 * @param {string} command @param {string[]} args @param {string} cwd @param {NodeJS.ProcessEnv} [env]
 * @returns {string}
 */
export function runProgram(command, args, cwd, env = process.env) {
  const found = /[\\/]/.test(command) ? undefined : tool(command, env);
  const program = found ? found.command : command;
  const shell = found ? found.shell : process.platform === "win32" && /\.(cmd|bat)"?$/i.test(command);
  const l = launch(program, args, shell);
  const r = spawnSync(l.file, l.args, { cwd, encoding: "utf8", windowsHide: true, windowsVerbatimArguments: l.windowsVerbatimArguments, maxBuffer: 512 * 1024 * 1024 });
  if (r.error) throw new Error(`could not start ${command}: ${r.error.message}`);
  if (r.status !== 0) throw new Error(`${path.basename(command)} ${args.slice(0, 2).join(" ")} failed (exit ${r.status}):\n${(r.stderr ?? "").replace(/\x1b\[[0-9;]*m/g, "").trim()}`);
  return r.stdout;
}

/**
 * Refuses a cargo-about missing or of another version than CARGO_ABOUT_VERSION.
 * @param {{ cargo: string, cwd: string, run?: Run }} o
 */
export function checkCargoAbout({ cargo, cwd, run = runProgram }) {
  let out;
  try {
    out = run(cargo, ["about", "--version"], cwd);
  } catch {
    throw new Error(`cargo-about is not installed: ${CARGO_ABOUT_INSTALL}`);
  }
  const version = out.trim().split(/\s+/).pop();
  if (version !== CARGO_ABOUT_VERSION) throw new Error(`cargo-about ${version} is installed, the notices need ${CARGO_ABOUT_VERSION}: ${CARGO_ABOUT_INSTALL}`);
}

/**
 * The Notices of the crates each manifest's package depends on, for `target` (about.toml's
 * `targets` when omitted), with `config` (an about.toml).
 * @param {{ cargo: string, cwd: string, manifests: string[], config: string, target?: string, run?: Run }} o
 * @returns {Notices}
 */
export function cargoNotices({ cargo, cwd, manifests, config, target, run = runProgram }) {
  checkCargoAbout({ cargo, cwd, run });
  return mergeNotices(manifests.map((m) => {
    const args = ["about", "generate", "--format", "json", "--locked", "--fail", "-c", config, "-m", m, ...(target ? ["--target", target] : [])];
    return fromCargoAbout(JSON.parse(run(cargo, args, cwd)));
  }));
}

/**
 * The Notices of the npm packages `filter` (a pnpm `--filter`) depends on: production ones,
 * or with `dev`, all of them (narrowed with `only`). `licences`, `sources`: see fromPnpmLicenses.
 * @param {{ pnpm: string, cwd: string, filter: string, dev?: boolean, only?: string[], exclude?: RegExp[], licences?: Record<string, string>, sources?: Record<string, string>, run?: Run }} o
 * @returns {Notices}
 */
export function pnpmNotices({ pnpm, cwd, filter, dev = false, only, exclude, licences, sources, run = runProgram }) {
  const args = ["licenses", "list", "--json", "--filter", filter, ...(dev ? [] : ["--prod"])];
  return fromPnpmLicenses(parsePnpmLicenses(run(pnpm, args, cwd), filter), { only, exclude, licences, sources });
}
