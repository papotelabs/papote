// What the file selector (FileDialog, PathField) knows of paths and entries, without a DOM or a
// connection: the browser object it is given, the order it shows, which entries can be entered or
// chosen, the breadcrumbs, and a path made relative to a folder. Paths stay in the server's own
// form (backslashes on Windows); these only split and join them (wiki: File selector).

import type { FsAccess } from "@bindings/FsAccess";
import type { FsEntry } from "@bindings/FsEntry";
import type { FsErrorReason } from "@bindings/FsErrorReason";
import type { FsKind } from "@bindings/FsKind";
import type { FsListResult } from "@bindings/FsListResult";
import type { FsStatResult } from "@bindings/FsStatResult";
import { sizeText } from "@papote/plugin";

/** What is picked: a file, a folder, or either. */
export type PickMode = "file" | "folder" | "any";

/** Why the browser could not list or check a path: a reason of `-32007`, or none (another failure). */
export class BrowseError extends Error {
  override name = "BrowseError";
  readonly reason: FsErrorReason | null;
  constructor(reason: FsErrorReason | null, message: string) {
    super(message);
    this.reason = reason;
  }
}

/**
 * What the selector lists and checks paths through. The library never sees the connection: the
 * shell makes one for its own use (the whole machine) and one per plugin (its granted folders),
 * in state/fs.ts. Each rejects with a {@link BrowseError}.
 */
export interface FileBrowser {
  /** True when limited to a plugin's granted folders: no drives, links refused. */
  readonly scoped: boolean;
  /** A folder's entries; `""` lists the top (the drives, or the granted folders). */
  list(path: string, options: { hidden: boolean }): Promise<FsListResult>;
  /** What one path is. */
  stat(path: string): Promise<FsStatResult>;
}

/** A path written the Windows way: a drive, a UNC share, or a backslash in it. */
export function isWindowsPath(path: string): boolean {
  return /^[A-Za-z]:/.test(path) || path.startsWith("\\\\") || path.includes("\\");
}

function sepOf(path: string): "\\" | "/" {
  return isWindowsPath(path) ? "\\" : "/";
}

/** A path's root (`C:\`, `\\server\share`, `/`, or `""` for a relative one) and its names. */
export function splitPath(path: string): { root: string; parts: string[] } {
  const names = (rest: string) => rest.split(/[\\/]+/).filter((p) => p !== "");
  const drive = /^([A-Za-z]:)[\\/]*/.exec(path);
  if (drive?.[1] !== undefined) return { root: `${drive[1]}\\`, parts: names(path.slice(drive[0].length)) };
  const unc = /^[\\/]{2}([^\\/]+)[\\/]+([^\\/]+)[\\/]*/.exec(path);
  if (unc?.[1] !== undefined && unc[2] !== undefined) return { root: `\\\\${unc[1]}\\${unc[2]}`, parts: names(path.slice(unc[0].length)) };
  if (path.startsWith("/")) return { root: "/", parts: names(path) };
  return { root: "", parts: names(path) };
}

/** A root and names put back together with the root's separator. */
function compose(root: string, parts: readonly string[], sep: string): string {
  if (parts.length === 0) return root;
  if (root === "" || root.endsWith(sep)) return root + parts.join(sep);
  return root + sep + parts.join(sep);
}

/** `name` inside `folder`; at the top (`""`) an entry's name is already its whole path. */
export function joinPath(folder: string, name: string): string {
  if (folder === "") return name;
  if (folder.endsWith("/") || folder.endsWith("\\")) return folder + name;
  return folder + sepOf(folder) + name;
}

/** The folder holding `path`, or null for a root (or nothing). */
export function dirName(path: string): string | null {
  const { root, parts } = splitPath(path);
  if (parts.length === 0) return null;
  const sep = root === "/" || (root === "" && !path.includes("\\")) ? "/" : sepOf(path);
  return compose(root, parts.slice(0, -1), sep);
}

/** The last name of `path`, or the path itself for a root. */
export function baseName(path: string): string {
  return splitPath(path).parts.at(-1) ?? path;
}

/** Two names equal as Windows compares them: ignoring case. */
function sameNameFolded(a: string, b: string): boolean {
  return a.toLowerCase() === b.toLowerCase();
}

/** Two names equal as other systems compare them: exactly. */
function sameNameExact(a: string, b: string): boolean {
  return a === b;
}

/**
 * `path` relative to `folder`, folder by folder, `/`-separated whatever the OS, ignoring case on
 * Windows (as the server's `root_paths::within`); `""` for the folder itself, null outside it.
 * `.` and `..` are resolved first, so `C:\ws\..\x` is outside `C:\ws`.
 */
export function relativeTo(folder: string, path: string): string | null {
  const sameName = isWindowsPath(folder) || isWindowsPath(path) ? sameNameFolded : sameNameExact;
  const a = splitPath(folder);
  const b = splitPath(path);
  if (a.root === "" || !sameName(a.root.replaceAll("/", "\\"), b.root.replaceAll("/", "\\"))) return null;
  const inside = resolvedParts(a.parts);
  const parts = resolvedParts(b.parts);
  if (inside === null || parts === null || parts.length < inside.length) return null;
  for (let i = 0; i < inside.length; i += 1) {
    if (!sameName(inside[i] ?? "", parts[i] ?? "")) return null;
  }
  return parts.slice(inside.length).join("/");
}

/** `parts` with each `.` left out and each `..` taking the name before it away; null when a `..` climbs above the root. */
function resolvedParts(parts: readonly string[]): string[] | null {
  const out: string[] = [];
  for (const part of parts) {
    if (part === ".") continue;
    if (part !== "..") out.push(part);
    else if (out.pop() === undefined) return null;
  }
  return out;
}

/** A path relative to `folder` (`/`-separated, from a setting) as a whole path in the server's form. */
export function resolveIn(folder: string, relative: string): string {
  if (splitPath(relative).root !== "") return relative;
  let at = folder;
  for (const name of relative.split(/[\\/]+/)) {
    if (name !== "" && name !== ".") at = joinPath(at, name);
  }
  return at;
}

/** Folders first, then by name in the locale's order. */
export function sortEntries(entries: readonly FsEntry[], compare: (a: string, b: string) => number): FsEntry[] {
  const rank = (e: FsEntry) => (e.kind === "folder" ? 0 : 1);
  return [...entries].sort((a, b) => rank(a) - rank(b) || compare(a.name, b.name));
}

/** The locale's order for names: numbers by value (`file2` before `file10`), case aside. */
export function nameCompare(): (a: string, b: string) => number {
  return new Intl.Collator(undefined, { numeric: true, sensitivity: "base" }).compare;
}

/** A name that was not valid Unicode: shown, never entered or chosen. */
function garbled(name: string): boolean {
  return name.includes("\uFFFD");
}

/** Whether a file's extension is among `extensions` (lowercase, no dot); any when none are given. */
export function extensionOk(name: string, extensions: readonly string[]): boolean {
  if (extensions.length === 0) return true;
  const dot = name.lastIndexOf(".");
  return dot > 0 && extensions.includes(name.slice(dot + 1).toLowerCase());
}

/** Whether opening the entry lists it: a folder (a plugin's links come as `other`, never entered). */
export function enterable(entry: FsEntry): boolean {
  return entry.kind === "folder" && !garbled(entry.name);
}

/** Whether the entry itself may be chosen in `mode`. */
export function choosable(entry: FsEntry, mode: PickMode, extensions: readonly string[]): boolean {
  if (garbled(entry.name) || entry.kind === "other") return false;
  if (mode === "folder") return entry.kind === "folder";
  if (mode === "file") return entry.kind === "file" && extensionOk(entry.name, extensions);
  return true;
}

/** Why Choose is off: nothing to choose yet (no words), or a reason shown in the status line. */
export type ChooseWhy = "none" | "need-file" | "need-entry" | "cannot" | "read-only" | { custom: string };

export type Pick = { ok: true; path: string; kind: FsKind } | { ok: false; why: ChooseWhy };

/** What a pick is before `writable` and `accept` have their say: the entry, or why there is none. */
function entryPick(
  at: { folder: string; highlighted: FsEntry | null },
  rules: { mode: PickMode; extensions: readonly string[] },
): { path: string; kind: FsKind } | { why: ChooseWhy } {
  const h = at.highlighted;
  if (rules.mode === "folder") {
    if (h?.kind === "folder" && choosable(h, "folder", [])) return { path: joinPath(at.folder, h.name), kind: "folder" };
    return at.folder === "" ? { why: "none" } : { path: at.folder, kind: "folder" };
  }
  if (!h) return { why: rules.mode === "file" ? "need-file" : "need-entry" };
  if (choosable(h, rules.mode, rules.extensions)) return { path: joinPath(at.folder, h.name), kind: h.kind };
  return { why: rules.mode === "file" && h.kind === "folder" ? "need-file" : "cannot" };
}

/**
 * What Choose would choose: in `folder` mode the highlighted folder, else the folder shown; in
 * `file` mode the highlighted file; in `any` mode the highlighted entry. Then `writable` (the
 * folder shown must be writable) and the caller's own `accept` (a reason, or null to allow).
 */
export function pickOf(
  at: { folder: string; access: FsAccess; highlighted: FsEntry | null },
  rules: { mode: PickMode; extensions: readonly string[]; writable: boolean; accept?: ((path: string, kind: FsKind) => string | null) },
): Pick {
  const pick = entryPick(at, rules);
  if ("why" in pick) return { ok: false, why: pick.why };
  if (rules.writable && at.access === "read") return { ok: false, why: "read-only" };
  const refused = rules.accept?.(pick.path, pick.kind) ?? null;
  return refused === null ? { ok: true, ...pick } : { ok: false, why: { custom: refused } };
}

/** What the top of the browser is: the machine's drives, or a plugin's granted folders. */
export type Top = { kind: "machine" } | { kind: "roots"; roots: readonly string[] };

/** One breadcrumb: a folder to go to, or `path` null for the collapsed middle (`…`). */
export interface Crumb {
  label: string;
  path: string | null;
}

/** The breadcrumbs of `path`, the top's first (`This computer`, or the granted folder's own name). */
export function crumbsOf(path: string, top: Top, labels: { computer: string; granted: string }): Crumb[] {
  const steps = (root: string, rootLabel: string, parts: readonly string[]): Crumb[] => {
    const sep = sepOf(root);
    const out: Crumb[] = [{ label: rootLabel, path: root }];
    parts.forEach((_, i) => out.push({ label: parts[i] ?? "", path: compose(root, parts.slice(0, i + 1), sep) }));
    return out;
  };
  if (top.kind === "machine") {
    const head: Crumb = { label: labels.computer, path: "" };
    if (path === "") return [head];
    const { root, parts } = splitPath(path);
    return [head, ...steps(root, root, parts)];
  }
  const head: Crumb[] = top.roots.length > 1 ? [{ label: labels.granted, path: "" }] : [];
  // The innermost granted folder holding the path, as the server picks it.
  let best: { root: string; rest: string } | null = null;
  for (const root of top.roots) {
    const rest = relativeTo(root, path);
    if (rest !== null && (best === null || root.length > best.root.length)) best = { root, rest };
  }
  if (best === null) return head.length > 0 ? head : [{ label: labels.granted, path: "" }];
  const rest = best.rest === "" ? [] : best.rest.split("/");
  const out = steps(best.root, baseName(best.root), []);
  const sep = sepOf(best.root);
  rest.forEach((name, i) => out.push({ label: name, path: compose(best.root, rest.slice(0, i + 1), sep) }));
  return [...head, ...out];
}

/** At most `max` breadcrumbs: the first, `…`, and the last ones. */
export function collapseCrumbs(crumbs: readonly Crumb[], max = 5): Crumb[] {
  if (crumbs.length <= max) return [...crumbs];
  const first = crumbs[0];
  return [...(first ? [first] : []), { label: "…", path: null }, ...crumbs.slice(crumbs.length - (max - 2))];
}

const SIZE_UNITS = ["byte", "kilobyte", "megabyte", "gigabyte", "terabyte"] as const;

/** A size in bytes in the locale (`1.2 KB`), by powers of 1,024. */
export function formatSize(bytes: number): string {
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < SIZE_UNITS.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return sizeText(new Intl.NumberFormat(undefined, {
    style: "unit",
    unit: SIZE_UNITS[unit],
    unitDisplay: "short",
    maximumFractionDigits: unit === 0 ? 0 : 1,
  }), value);
}

/** A modification date in the locale (`18 Nov 2026`). */
export function formatDate(ms: number): string {
  return new Intl.DateTimeFormat(undefined, { dateStyle: "medium" }).format(new Date(ms));
}
