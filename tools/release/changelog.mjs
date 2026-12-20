// The text edits `prepare.mjs` makes for a release: a version in package.json, plugin.json and a
// Cargo.toml's [package], the store notes "Rebuilt for Papote <v>.", and a new version section in
// a Keep a Changelog file. Pure functions of their text, so they are tested on strings.

import { fail } from "../release-common/common.mjs";

/** `x.y.z` with z raised by one. @param {string} v */
export function bumpPatch(v) {
  const m = v.match(/^(\d+)\.(\d+)\.(\d+)$/);
  if (!m) fail(`${v} is not x.y.z (a plugin's version is a plain one)`);
  return `${m[1]}.${m[2]}.${Number(m[3]) + 1}`;
}

/** @param {string} s */
const escape = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/**
 * A JSON file's top-level `"version"` set from `from` to `to`, the rest of the text kept as is.
 * @param {string} text @param {string} from @param {string} to @param {string} file For errors.
 */
export function setJsonVersion(text, from, to, file) {
  /** @type {{ version?: unknown }} */
  const doc = JSON.parse(text);
  if (doc.version !== from) fail(`${file}: version is ${String(doc.version)}, not ${from}`);
  const out = text.replace(new RegExp(`^(\\s*"version"\\s*:\\s*")${escape(from)}(")`, "m"), `$1${to}$2`);
  if (JSON.parse(out).version !== to) fail(`${file}: could not set its version (the first "version" is not the top-level one)`);
  return out;
}

/**
 * A Cargo.toml's `[package] version` set from `from` to `to`.
 * @param {string} text @param {string} from @param {string} to @param {string} file
 */
export function setCargoVersion(text, from, to, file) {
  const start = text.search(/^\[package\]\s*$/m);
  if (start === -1) fail(`${file}: no [package]`);
  const next = text.slice(start + 1).search(/^\[/m);
  const end = next === -1 ? text.length : start + 1 + next;
  const section = text.slice(start, end);
  const re = new RegExp(`^version\\s*=\\s*"${escape(from)}"`, "m");
  if (!re.test(section)) fail(`${file}: [package] version is not "${from}"`);
  return text.slice(0, start) + section.replace(re, `version = "${to}"`) + text.slice(end);
}

/** The store notes a rebuild-only plugin carries. @param {string} papote */
export const rebuiltLine = (papote) => `Rebuilt for Papote ${papote}.`;

/**
 * A plugin.json whose `releaseNotes` is a plain "Rebuilt for Papote <old>." gets the new version;
 * any other notes are left (they describe the plugin's own change, written by hand).
 * @param {string} text @param {string} papote
 * @returns {{ text: string, changed: boolean }}
 */
export function setRebuiltNotes(text, papote) {
  /** @type {{ releaseNotes?: unknown }} */
  const doc = JSON.parse(text);
  const notes = doc.releaseNotes;
  if (typeof notes !== "string" || !/^Rebuilt for Papote \d+\.\d+\.\d+\.$/.test(notes) || notes === rebuiltLine(papote)) {
    return { text, changed: false };
  }
  return { text: text.replace(JSON.stringify(notes), JSON.stringify(rebuiltLine(papote))), changed: true };
}

/** Keep a Changelog's section order. */
const ORDER = ["Added", "Changed", "Deprecated", "Removed", "Fixed", "Security"];

/**
 * The [Unreleased] entries moved under a new `## [<version>] - <date>` heading, with `bullet`
 * added at the end of its `### Changed` (made, in Keep a Changelog's order, when missing).
 * [Unreleased] stays, empty, above it.
 * @param {string} text @param {string} version @param {string} date YYYY-MM-DD @param {string} bullet @param {string} file
 * @returns {{ text: string, hadEntries: boolean }}
 */
export function releaseSection(text, version, date, bullet, file) {
  const crlf = text.includes("\r\n");
  const r = releaseSectionLf(text.replace(/\r\n/g, "\n"), version, date, bullet, file);
  return crlf ? { ...r, text: r.text.replace(/\n/g, "\r\n") } : r;
}

/** releaseSection on text with LF line ends. @param {string} text @param {string} version @param {string} date @param {string} bullet @param {string} file */
function releaseSectionLf(text, version, date, bullet, file) {
  const head = text.match(/^## \[Unreleased\][^\n]*\n/m);
  if (!head || head.index === undefined) fail(`${file}: no "## [Unreleased]" heading`);
  if (new RegExp(`^## \\[${escape(version)}\\]`, "m").test(text)) fail(`${file} already has a ${version} section`);
  const bodyStart = head.index + head[0].length;
  const nextAt = text.slice(bodyStart).search(/^## \[/m);
  const bodyEnd = nextAt === -1 ? text.length : bodyStart + nextAt;
  const body = text.slice(bodyStart, bodyEnd).trim();
  const rest = text.slice(bodyEnd);

  const lines = body === "" ? [] : body.split(/\r?\n/);
  /** @type {string[]} */
  const preamble = [];
  /** @type {{ title: string, lines: string[] }[]} */
  const sections = [];
  for (const line of lines) {
    const m = line.match(/^### (.+?)\s*$/);
    if (m) sections.push({ title: m[1], lines: [] });
    else if (sections.length === 0) preamble.push(line);
    else sections[sections.length - 1].lines.push(line);
  }
  const changed = sections.find((s) => s.title === "Changed");
  if (changed) changed.lines = [...trimLines(changed.lines), `- ${bullet}`];
  else {
    const rank = (/** @type {string} */ t) => (ORDER.includes(t) ? ORDER.indexOf(t) : ORDER.length);
    const at = sections.findIndex((s) => rank(s.title) > rank("Changed"));
    sections.splice(at === -1 ? sections.length : at, 0, { title: "Changed", lines: [`- ${bullet}`] });
  }
  const parts = [trimLines(preamble).join("\n"), ...sections.map((s) => `### ${s.title}\n\n${trimLines(s.lines).join("\n")}`)].filter((p) => p !== "");
  const section = `## [${version}] - ${date}\n\n${parts.join("\n\n")}\n`;
  const out = `${text.slice(0, bodyStart)}\n${section}${rest === "" ? "" : `\n${rest}`}`;
  return { text: out, hadEntries: body !== "" };
}

/** `lines` without the blank lines at either end. @param {string[]} lines */
function trimLines(lines) {
  let a = 0;
  let b = lines.length;
  while (a < b && lines[a].trim() === "") a++;
  while (b > a && lines[b - 1].trim() === "") b--;
  return lines.slice(a, b);
}

/**
 * The CHANGELOG.md bullet naming the rebuilt plugins, by name, alphabetically.
 * @param {string} papote @param {{ name: string, version: string }[]} plugins
 */
export function pluginsBullet(papote, plugins) {
  const list = [...plugins].sort((a, b) => a.name.localeCompare(b.name, "en")).map((p) => `${p.name} ${p.version}`);
  const named = list.length > 1 ? `${list.slice(0, -1).join(", ")} and ${list.at(-1)}` : list.join("");
  return `The ${plugins.length} bundled plugins are rebuilt for Papote ${papote}: ${named}.`;
}
