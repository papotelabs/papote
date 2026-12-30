// The words of installing a plugin from a folder or a zip (wiki: Updates and distribution ›
// Installing from a folder or a zip): each refusal and blocking problem as a plain sentence, the
// install view's button, and the toast after an install or an Undo. Pure, so tested without a page.

import type { FsKind } from "@bindings/FsKind";
import type { InstallKind } from "@bindings/InstallKind";
import type { InstallOrigin } from "@bindings/InstallOrigin";
import type { InstallProblem } from "@bindings/InstallProblem";
import type { InstallRefusalData } from "@bindings/InstallRefusalData";
import type { PluginRef } from "@bindings/PluginRef";
import type { UnsafeEntry } from "@bindings/UnsafeEntry";
import { formats } from "@papote/plugin";
import { CATALOGUE_LOCALE } from "./catalog";
import { listWords } from "./pluginAdmin";

/** What the person picked: a zip is always installed as a copy; a folder asks first. */
export type Picked = "zip" | "folder";

/** Whether a picked path names a zip, by its extension (the server checks the content). */
export function isZipPath(path: string): boolean {
  return /\.zip$/i.test(path.trim());
}

/** What the browser's file dialog may choose: a folder, or a file ending in `.zip`; else why not. */
export function installPickRule(path: string, kind: FsKind): string | null {
  return kind === "folder" || (kind === "file" && isZipPath(path)) ? null : "Choose a plugin folder or a .zip file.";
}

/** The name a sentence uses for a plugin a problem names: its name, else its id. */
function refName(ref: PluginRef): string {
  return ref.name ?? ref.id;
}

/** One blocking problem of a plan, as a sentence. */
export function problemText(problem: InstallProblem): string {
  switch (problem.kind) {
    case "incompatible":
      return `It needs Papote ${problem.range}; this is Papote ${problem.papote}.`;
    case "unreadable-papote-range":
      return `The Papote versions it names, “${problem.range}”, cannot be read.`;
    case "requirement": {
      const name = refName(problem.requires);
      switch (problem.cause.kind) {
        case "missing":
          return `It requires ${name} ${problem.range}, which this Papote does not have.`;
        case "wrong-version":
          return `It requires ${name} ${problem.range}; this Papote has ${problem.cause.found}.`;
        case "unreadable-range":
          return `Its requirement on ${name}, “${problem.range}”, cannot be read.`;
      }
      break;
    }
    case "breaks-dependent":
      return `${refName(problem.plugin)} requires it at ${problem.range}, which this version does not meet.`;
    case "local-copy":
      // "Try again", not "install it": the same words refuse an Undo.
      return `The local folder ${problem.folder} already provides it. Turn off or remove that local folder source, then try again.`;
  }
  return "It cannot be installed.";
}

/**
 * An Undo refused: "would break other plugins" leads only the problems that do; a local folder
 * holding the id follows them, or has its own lead when it is the only reason.
 */
function undoRefusalText(name: string, version: string, problems: readonly InstallProblem[]): string {
  const breaks = problems.filter((p) => p.kind !== "local-copy");
  const local = problems.filter((p) => p.kind === "local-copy");
  const lead = breaks.length > 0 || local.length === 0 ? `Going back to ${name} ${version} would break other plugins:` : `${name} cannot go back to ${version}:`;
  return [lead, ...breaks.map(problemText), ...local.map(problemText)].join(" ").trim();
}

const UNSAFE_WORDS: Record<UnsafeEntry, string> = {
  outside: "would be written outside the plugin's folder",
  link: "is a link",
  device: "is a device, a pipe or a socket",
  "bad-name": String.raw`has a name Papote does not unpack: it holds a \ or a :, ends in a dot or a space, or is a Windows device name (a zip made by Windows PowerShell 5's Compress-Archive writes \ in its names)`,
  duplicate: "is in the zip twice",
};

/** Bytes as the person reads a cap, as every size is written (1 KB = 1024 bytes): "512 MB". */
export function sizeWords(bytes: number): string {
  return formats(CATALOGUE_LOCALE).bytes(bytes);
}

export interface RefusalContext {
  /** What was picked, for the words of a package that holds no plugin. */
  picked: Picked | null;
  /** The plugin's name, by its id. */
  nameOf: (id: string) => string;
  /** A workspace's name, by its slug. */
  workspaceName: (slug: string) => string;
  /** A source’s name, by its id; the id itself when left out. */
  sourceName?: (id: string) => string;
}

/** A refusal of `plugin.installPlan`, `install`, `undoInstall` or `uninstall`, as a sentence. */
export function refusalText(refusal: InstallRefusalData, ctx: RefusalContext): string {
  const thing = ctx.picked === "folder" || ctx.picked === "zip" ? ctx.picked : "folder or zip";
  const source = (id: string): string => ctx.sourceName?.(id) ?? id;
  switch (refusal.reason) {
    case "no-manifest":
      return ctx.picked === "folder"
        ? "This folder holds no plugin: plugin.json was not found at its root."
        : "This zip holds no plugin: plugin.json was not found.";
    case "bad-zip":
      return `This file is not a zip Papote can read: ${refusal.message}`;
    case "not-a-package":
      return "This is neither a folder nor a .zip file.";
    case "not-found":
      return `Nothing was found at ${refusal.path}: it may have been moved or deleted.`;
    case "unsafe-entry":
      return `This ${thing} was refused: its entry “${refusal.entry}” ${UNSAFE_WORDS[refusal.kind]}.`;
    case "too-large":
      return `This plugin is too large: over ${sizeWords(refusal.limit)} once unpacked.`;
    case "too-many-entries":
      return `This plugin holds too many files: over ${refusal.limit.toLocaleString()}.`;
    case "manifest":
      return `Its plugin.json was refused: ${refusal.message}`;
    case "missing-file":
      return `Its plugin.json names ${refusal.path}, which is not in the ${thing}.`;
    case "unreadable":
      return `The ${thing} could not be read: ${refusal.message}`;
    case "not-built":
      return "Using a folder while you develop it is not built yet: it comes with saved sources.";
    case "plan-expired":
      return `What was read from the ${thing} has expired: it is kept for 10 minutes. Pick it again.`;
    case "problems":
      return `${ctx.nameOf(refusal.plugin)} cannot be installed: ${refusal.problems.map(problemText).join(" ")}`.trim();
    case "changed":
      return `What is installed changed since the ${thing} was read. Pick it again to see what installing it would do now.`;
    case "not-installed":
      return `${ctx.nameOf(refusal.plugin)} is not installed.`;
    case "no-previous":
      return `There is no earlier version of ${ctx.nameOf(refusal.plugin)} to go back to.`;
    case "undo-breaks":
      return undoRefusalText(ctx.nameOf(refusal.plugin), refusal.version, refusal.problems);
    case "in-use":
      return `${ctx.nameOf(refusal.plugin)} is still added to ${listWords(refusal.workspaces.map(ctx.workspaceName))}. Remove it there first.`;
    case "source-off":
      return `The source ${source(refusal.source)} is turned off. Turn it on in the sources settings to install from it.`;
    case "source-not-configured":
      return `The source ${source(refusal.source)} is not set up in this Papote.`;
    case "source-unreachable":
      return `The source ${source(refusal.source)} could not be reached: ${refusal.message}`;
    case "source-expired":
      return `The listing of the source ${source(refusal.source)} has expired: ${refusal.message}`;
    case "source-untrusted":
      return `The source ${source(refusal.source)} could not be verified, so nothing was installed from it: ${refusal.message}`;
    case "not-offered":
      return `${source(refusal.source)} does not offer ${refusal.plugin}${versionSuffix(refusal.version)}.`;
    case "yanked":
      return `${refusal.plugin} ${refusal.version} was withdrawn by ${source(refusal.source)} and cannot be installed.`;
    case "package-mismatch":
      return `The package is not the one asked for: expected ${refusal.expected}, but it holds ${refusal.found}.`;
  }
}

/** The install view's button, by what installing would do. */
export function installActionLabel(kind: InstallKind, version: string): string {
  switch (kind) {
    case "new":
      return "Install";
    case "update":
      return `Update to ${version}`;
    case "reinstall":
      return "Reinstall";
    case "downgrade":
      return `Downgrade to ${version}`;
  }
}

/** Whether a toast after this install offers Undo: it replaced a version, which was kept. */
export function undoable(kind: InstallKind | null): boolean {
  return kind === "update" || kind === "reinstall" || kind === "downgrade";
}

/** " 1.2.0" for a version, nothing for none. */
function versionSuffix(version: string | null): string {
  return version === null ? "" : ` ${version}`;
}

/** The note that the replaced version stays until the next update, when one was replaced. */
function keptNote(replaced: string | null): string {
  return replaced ? ` ${replaced} is kept until the next update.` : "";
}

/** The toast after `plugin.install` or `plugin.undoInstall` (`kind` null). */
export function installedText(name: string, version: string, kind: InstallKind | null, replaced: string | null): string {
  switch (kind) {
    case "new":
      return `${name} ${version} is installed. Add it to a workspace from its page.`;
    case "update":
      return `${name} was updated to ${version}.${keptNote(replaced)}`;
    case "reinstall":
      return `${name} ${version} was reinstalled.`;
    case "downgrade":
      return `${name} went back to ${version}.${keptNote(replaced)}`;
    case null:
      return `${name} is back to ${version}.`;
  }
}

/**
 * The workspaces an answer's `heldBack` names, each once: read as untrusted, since the shell does
 * not check answers at runtime and an older server leaves the field out.
 */
function heldBackSlugs(heldBack: unknown): string[] {
  if (!Array.isArray(heldBack)) return [];
  const slugs = heldBack.flatMap((h: unknown) => {
    const workspace: unknown = typeof h === "object" && h !== null ? (h as { workspace?: unknown }).workspace : undefined;
    return typeof workspace === "string" && workspace !== "" ? [workspace] : [];
  });
  return [...new Set(slugs)];
}

/**
 * The sentence after an install, an update, an Undo or a Reload that says where the plugin does
 * not run now (`heldBack`: its grant there went to another copy, or it gained a backend); "" when
 * it runs everywhere it is added. `plugins`: the names it is about, "It" when none.
 */
export function heldBackText(heldBack: unknown, workspaceName: (slug: string) => string, plugins: readonly string[] = []): string {
  const slugs = heldBackSlugs(heldBack);
  if (slugs.length === 0) return "";
  const where = listWords(slugs.map(workspaceName));
  return plugins.length > 1
    ? `${listWords(plugins)} do not run in ${where} until they are removed there and added again: their pages say why.`
    : `${plugins[0] ?? "It"} does not run in ${where} until it is removed there and added again: its page says why.`;
}

/** Several plugins' held-back sentences (Update all, a source's Reload): one a group held back in the same workspaces. */
export function heldBackOfMany(results: readonly { name: string; heldBack?: unknown }[], workspaceName: (slug: string) => string): string {
  const groups = new Map<string, { heldBack: string[]; names: string[] }>();
  for (const r of results) {
    const slugs = heldBackSlugs(r.heldBack);
    if (slugs.length === 0) continue;
    const key = slugs.join("\n");
    const group = groups.get(key) ?? { heldBack: slugs, names: [] };
    group.names.push(r.name);
    groups.set(key, group);
  }
  return [...groups.values()].map((g) => heldBackText(g.heldBack.map((workspace) => ({ workspace })), workspaceName, g.names)).join(" ");
}

/** `text` followed by `more` as its own sentence; `text` alone when `more` is empty. */
export function withSentence(text: string, more: string): string {
  if (more === "") return text;
  return /[.!?…]$/.test(text) ? `${text} ${more}` : `${text}. ${more}`;
}

/** The origin as a short line: "From a file", "Recovered", or the source. */
export function originLabel(origin: InstallOrigin): string {
  switch (origin.kind) {
    case "file":
      return "From a file";
    case "recovered":
      return "Recovered";
    case "source":
      return `From ${origin.id}`;
  }
}

/** The badge's hover text for an origin. */
export function originTitle(origin: InstallOrigin): string {
  switch (origin.kind) {
    case "file":
      return `Installed from a file, unsigned: no source or publisher vouches for it. ${origin.path}`;
    case "recovered":
      return "Its install record was rebuilt from the plugins folder: where it came from is not known.";
    case "source":
      return `Installed from the source ${origin.id}`;
  }
}

/** The notice of a local plugin that hides an installed one. */
export function shadowText(version: string): string {
  return `A local copy is running instead of the installed ${version}.`;
}

/** A permission line's value as a key, `<row key>\n<value>`, for marking what is new. */
export function permissionKey(row: string, value: string): string {
  return `${row}\n${value}`;
}

/** The permission values of `rows` (as `permissionRows` gives them), as keys. */
export function permissionKeys(rows: readonly { key: string; values: readonly string[] }[]): Set<string> {
  return new Set(rows.flatMap((r) => r.values.map((v) => permissionKey(r.key, v))));
}
