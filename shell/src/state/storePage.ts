// A plugin's store page (`/settings/marketplace/<plugin>`): what `plugin.details` answers, turned
// into the rows the page draws (wiki: Plugin anatomy › Store page). Pure, so the rules are tested
// without a page: which links are safe, which images may show, how a dependency reads, what each
// slot is called.

import type { Adds } from "@bindings/Adds";
import type { PluginAssetResult } from "@bindings/PluginAssetResult";
import type { HostCapability } from "@bindings/HostCapability";
import type { PluginPermissions } from "@bindings/PluginPermissions";
import type { Requirement } from "@bindings/Requirement";
import { codes } from "../api/rpc";
import { HOST_TITLE, HOST_WORDS, isHostCapability } from "./hostLines";
import { pcs, toolsTile } from "./pluginCountStrings";

/** Why the page could not show a plugin, from `plugin.details`'s error code. */
export type DetailsFailure = "not-found" | "refused" | "other";

export function failureOf(code: number | null): DetailsFailure {
  if (code === codes.notFound) return "not-found";
  if (code === codes.pluginUnavailable) return "refused";
  return "other";
}

/**
 * A link a plugin gave (homepage, publisher, a Markdown link), as an address the page may open:
 * `https:` only, parsed (so entities, tabs and case tricks are already undone), without user or
 * password. Anything else is null, and the page shows the text without a link.
 */
export function safeHttpsUrl(text: string | null | undefined): string | null {
  if (typeof text !== "string" || text.length > 2048) return null;
  let url: URL;
  try {
    url = new URL(text.trim());
  } catch {
    return null;
  }
  if (url.protocol !== "https:" || url.username !== "" || url.password !== "" || url.hostname === "") return null;
  return url.href;
}

/** The host of a safe link, for its label ("papote.dev"). */
export function hostOf(href: string): string {
  try {
    return new URL(href).host;
  } catch {
    return href;
  }
}

/** The image types an `<img>` may show from a plugin. SVG only ever as an image, never inline. */
const IMAGE_MIME = new Set(["image/png", "image/jpeg", "image/webp", "image/gif", "image/svg+xml"]);
/** Largest asset shown, in base64 characters (about 6 MB of image). */
export const MAX_ASSET_BASE64 = 8 * 1024 * 1024;
const BASE64 = /^[A-Za-z0-9+/]*={0,2}$/;

/**
 * A `data:` URL for `<img src>` from `plugin.asset`'s answer; null for a type that is not an image
 * or a body that is not plain base64 (which could otherwise break out of the URL). The page's CSP
 * allows `data:` images and not `blob:`, so data URLs it is, and there is nothing to revoke.
 */
export function imageDataUrl(asset: Pick<PluginAssetResult, "mime" | "data">): string | null {
  const mime = asset.mime.trim().toLowerCase();
  if (!IMAGE_MIME.has(mime)) return null;
  if (asset.data.length === 0 || asset.data.length > MAX_ASSET_BASE64 || !BASE64.test(asset.data)) return null;
  return `data:${mime};base64,${asset.data}`;
}

/** `./a/b.png` and `a/b.png` name the same image of the plugin folder. */
export function normaliseAssetPath(path: string): string {
  return path.trim().replace(/^(\.\/)+/, "");
}

/**
 * The image a Markdown reference may show: a relative path the manifest lists in `aboutImages`
 * (as `plugin.asset` serves only those), else null and the image is not loaded.
 */
export function aboutImagePath(url: string, aboutImages: readonly string[]): string | null {
  const wanted = normaliseAssetPath(url);
  if (wanted === "") return null;
  return aboutImages.find((p) => normaliseAssetPath(p) === wanted) ?? null;
}

/**
 * How one `requires` entry stands for the workspace the page is opened in: `added` there and
 * fitting; `would-add` (found and fitting, not added yet: Add adds it too); `mismatch` (found at a
 * version outside the range); `missing` (not found: adding this plugin is refused).
 */
export type RequirementState = "added" | "would-add" | "mismatch" | "missing";

export function requirementState(r: Pick<Requirement, "installed" | "satisfied">, added: boolean): RequirementState {
  if (!r.installed) return "missing";
  if (r.satisfied === false) return "mismatch";
  return added ? "added" : "would-add";
}

/** The sentence under a requirement; `workspace` is the workspace's display name. */
export function requirementNote(r: Requirement, added: boolean, workspace: string): string {
  const name = r.name ?? r.plugin;
  const found = r.version ? `${name} ${r.version}` : name;
  switch (requirementState(r, added)) {
    case "added":
      return r.version ? `${found} is added to ${workspace}, which fits.` : `${name} is added to ${workspace}.`;
    case "would-add":
      return `${found} is found but not added to ${workspace}: adding this plugin adds it too.`;
    case "mismatch":
      return `${found} is found, but this plugin needs ${r.range}.`;
    case "missing":
      return `${name} is not found in this Papote, so this plugin cannot be added.`;
  }
}

/** Each core slot as the page names what a plugin lends it: one and many. */
export const SLOT_WORDS: Record<string, { one: string; many: string; icon: string }> = {
  "shell.tab": { one: "tab", many: "tabs", icon: "kanban" },
  "shell.pane": { one: "pane", many: "panes", icon: "folder" },
  "shell.status": { one: "status item", many: "status items", icon: "circle-play" },
  "conversation.card": { one: "card", many: "cards", icon: "square" },
  "shell.widget": { one: "widget", many: "widgets", icon: "square" },
  "shell.command": { one: "command", many: "commands", icon: "square-terminal" },
  "shell.link": { one: "link scheme", many: "link schemes", icon: "share-2" },
  "conversation.workingFolder": { one: "working-folder handler", many: "working-folder handlers", icon: "folder" },
};

/** One tile of "What it adds". */
export interface AddRow {
  key: string;
  /** "A tab", "3 cards", "2 tools for agents". */
  title: string;
  /** The names it lends, as given (tab titles, card kinds, tool names…). */
  names: string[];
  /** Where it comes from in plugin.json: the slot id, `tools`, `agents`, `settings`, `offer`. */
  from: string;
  /** A Lucide icon name (Glyph). */
  icon: string;
  /** Spans the grid's width (a long list of names). */
  wide: boolean;
}

function counted(count: number, one: string, many: string): string {
  if (count !== 1) return pcs("tile.many", { count, word: many });
  return pcs(/^[aeiou]/i.test(one) ? "tile.an" : "tile.a", { word: one });
}

/** Most names listed on a tile; the rest are counted. */
export const MAX_NAMES = 6;

/** "What it adds", in the manifest's order of slots, then tools, agents, settings and offers. */
export function addRows(adds: Adds): AddRow[] {
  const rows: AddRow[] = [];
  for (const s of adds.slots) {
    if (s.count <= 0) continue;
    const words = SLOT_WORDS[s.slot];
    rows.push({
      key: `slot:${s.slot}`,
      title: words ? counted(s.count, words.one, words.many) : pcs("slotUnknown", { count: s.count, slot: s.slot }),
      names: s.names,
      from: s.slot,
      icon: words?.icon ?? "plug",
      wide: false,
    });
  }
  if (adds.tools.length > 0) {
    rows.push({
      key: "tools",
      title: toolsTile(adds.tools.length),
      names: adds.tools,
      from: "tools",
      icon: "wrench",
      wide: adds.tools.length > 3,
    });
  }
  if (adds.agents.length > 0) {
    rows.push({ key: "agents", title: counted(adds.agents.length, "agent", "agents"), names: adds.agents, from: "agents", icon: "bot", wide: false });
  }
  if (adds.settings > 0) {
    rows.push({ key: "settings", title: counted(adds.settings, "setting", "settings"), names: [], from: "settings", icon: "settings", wide: false });
  }
  for (const o of adds.offers) {
    rows.push({
      key: `offer:${o.id}`,
      title: `A slot for other plugins: ${o.id}`,
      names: [o.kind, o.accepts ? `accepts ${o.accepts}` : undefined].filter((x): x is string => typeof x === "string" && x !== ""),
      from: "offer",
      icon: "plug",
      wide: false,
    });
  }
  return rows;
}

/** One line of Permissions. */
export interface PermissionRow {
  key: string;
  icon: string;
  title: string;
  /** The values, shown in mono. */
  values: string[];
  /** A secret's description, or a word on what the line grants. */
  note: string | null;
  from: string;
}

/** Permissions, from the `permissions` block; all of it is granted when the plugin is added. */
export function permissionRows(p: PluginPermissions): PermissionRow[] {
  const rows: PermissionRow[] = [];
  const list = (key: string, icon: string, title: string, values: string[], note: string | null) => {
    if (values.length > 0) rows.push({ key, icon, title, values, note, from: `permissions.${key}` });
  };
  list("network", "globe", "Network", p.network, "Only these addresses.");
  list("files.read", "eye", "Reads files", p.files.read, null);
  list("files.write", "file", "Writes files", p.files.write, null);
  list("files.cache", "folder", "Cache and config folders", p.files.cache, null);
  list("programs.always", "square-terminal", "Runs programs", p.programs.always, "Needed in every workspace.");
  list("programs.detect", "square-terminal", "May run programs", p.programs.detect, "Used when the workspace uses them.");
  list("embed", "globe", "Embeds pages from", p.embed, null);
  list("host", "monitor", HOST_TITLE, ((p.host as HostCapability[] | undefined) ?? []).filter(isHostCapability).map((c) => HOST_WORDS[c]), null);
  for (const s of p.secrets) {
    rows.push({ key: `secret:${s.id}`, icon: "key", title: `Secret: ${s.label || s.id}`, values: [s.id], note: s.description || null, from: "permissions.secrets" });
  }
  return rows;
}

/** A program `permissions.programs` lists, split as `git>=2.40` → `git` and `>=2.40`. */
export interface ProgramRow {
  program: string;
  range: string | null;
  always: boolean;
}

/** A character that ends a program's name: a range operator or a space. */
const NAME_END = /[<>=~^\s]/;
/** A line break `.` does not cross. */
const LINE_BREAK = /[\n\r\u2028\u2029]/;

/**
 * An entry such as `node >=18` as its program and range (the trimmed text after the name and the
 * spaces). An entry with no name, or with a line break in the range, is the program as written. Linear:
 * the `^([^<>=~^\s]+)\s*(.*)$` it replaces backtracked quadratically on a long name before a line break.
 */
function splitProgram(entry: string): { program: string; range: string } {
  const text = entry.trim();
  let nameEnd = 0;
  while (nameEnd < text.length && !NAME_END.test(text.charAt(nameEnd))) nameEnd += 1;
  if (nameEnd === 0) return { program: entry, range: "" };
  const range = text.slice(nameEnd).trimStart();
  if (LINE_BREAK.test(range)) return { program: entry, range: "" };
  return { program: text.slice(0, nameEnd), range: range.trim() };
}

export function programRows(p: PluginPermissions["programs"]): ProgramRow[] {
  const split = (entry: string, always: boolean): ProgramRow => {
    const { program, range } = splitProgram(entry);
    return { program, range: range === "" ? null : range, always };
  };
  return [...p.always.map((e) => split(e, true)), ...p.detect.map((e) => split(e, false))];
}
