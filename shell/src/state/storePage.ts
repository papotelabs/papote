// A plugin's store page (`/settings/marketplace/<plugin>`): what `plugin.details` answers, turned
// into the rows the page draws (wiki: Plugin anatomy › Store page). Pure, so the rules are tested
// without a page: which links are safe, which images may show (the checks of an image itself are
// plugins/imageData.ts's), how a dependency reads, what each slot is called.

import type { Adds } from "@bindings/Adds";
import type { HostCapability } from "@bindings/HostCapability";
import type { PluginPermissions } from "@bindings/PluginPermissions";
import type { Publisher } from "@bindings/Publisher";
import type { Requirement } from "@bindings/Requirement";
import { codes } from "../api/rpc";
import { HOST_TITLE, HOST_WORDS, isHostCapability } from "./hostLines";
import { pcs, slotOfText, toolsTile } from "./pluginCountStrings";
import { splitProgram } from "./sandboxLines";
import { slotOwner, slotWords } from "./slotWords";
import { storePageWords as spw } from "./storePageStrings";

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
  return safeUrl(text, false);
}

/**
 * As {@link safeHttpsUrl}, with `http:` allowed too: for a link, never an image, of a document
 * whose view asked for it (`ui-markdown`'s `httpLinks`; wiki: Automated notes, "Links in a note").
 * The same checks: parsed, at most 2,048 characters, a host, no user or password.
 */
export function safeWebUrl(text: string | null | undefined): string | null {
  return safeUrl(text, true);
}

/**
 * The publisher a store page names: the signed one (RemoteFacts.signedPublisher) when there is
 * one, else the manifest's; the manifest's address is kept only beside the manifest's own name,
 * never under a signed name it did not give. Null when neither names one.
 */
export function shownPublisher(manifest: Publisher | undefined, signed: string | null): { name: string; url: string | null } | null {
  const name = signed ?? manifest?.name ?? null;
  if (name === null) return null;
  return { name, url: manifest !== undefined && manifest.name === name ? safeHttpsUrl(manifest.url) : null };
}

/** Whether `href`, an address one of the two checks above gave, is not encrypted (`http:`). */
export function notEncrypted(href: string): boolean {
  return href.startsWith("http:");
}

function safeUrl(text: string | null | undefined, http: boolean): string | null {
  if (typeof text !== "string" || text.length > 2048) return null;
  let url: URL;
  try {
    url = new URL(text.trim());
  } catch {
    return null;
  }
  if (url.protocol !== "https:" && !(http && url.protocol === "http:")) return null;
  if (url.username !== "" || url.password !== "" || url.hostname === "") return null;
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
  const found = r.version ? spw.t("req.found", { name, version: r.version }) : name;
  switch (requirementState(r, added)) {
    case "added":
      return r.version ? spw.t("req.addedFits", { found, workspace }) : spw.t("req.added", { name, workspace });
    case "would-add":
      return spw.t("req.wouldAdd", { found, workspace });
    case "mismatch":
      return spw.t("req.mismatch", { found, range: r.range });
    case "missing":
      return spw.t("req.missing", { name });
  }
}

/** One tile of "What it adds". */
export interface AddRow {
  key: string;
  /** "A tab", "3 cards", "2 tools for agents". */
  title: string;
  /** The names it lends, as given (tab titles, card kinds, tool names…). */
  names: string[];
  /** A Lucide icon name (Glyph). */
  icon: string;
  /** Spans the grid's width (a long list of names). */
  wide: boolean;
}

/** The tile's title of `count` entries of `slot`: "A tab", "5 Dashboard panels", "2 entries for Demo". */
export function slotTitle(slot: string, count: number, nameOf?: (plugin: string) => string | null): string {
  const words = slotWords(slot);
  return words ? counted(count, words.one, words.many) : slotOfText(count, nameOf?.(slotOwner(slot)) ?? null);
}

function counted(count: number, one: string, many: string): string {
  if (count !== 1) return pcs("tile.many", { count, word: many });
  return pcs(/^[aeiou]/i.test(one) ? "tile.an" : "tile.a", { word: one });
}

/** Most names listed on a tile; the rest are counted. */
export const MAX_NAMES = 6;

/**
 * "What it adds", in the manifest's order of slots, then tools, agents, settings and offers.
 * `nameOf`: a plugin's name (null when not known), for a slot another plugin offers.
 */
export function addRows(adds: Adds, nameOf?: (plugin: string) => string | null): AddRow[] {
  const rows: AddRow[] = [];
  for (const s of adds.slots) {
    if (s.count <= 0) continue;
    const words = slotWords(s.slot);
    rows.push({
      key: `slot:${s.slot}`,
      title: slotTitle(s.slot, s.count, nameOf),
      names: s.names,
      icon: words?.icon ?? "plug",
      wide: false,
    });
  }
  if (adds.tools.length > 0) {
    rows.push({
      key: "tools",
      title: toolsTile(adds.tools.length),
      names: adds.tools,
      icon: "wrench",
      wide: adds.tools.length > 3,
    });
  }
  if (adds.agents.length > 0) {
    rows.push({ key: "agents", title: counted(adds.agents.length, "agent", "agents"), names: adds.agents, icon: "bot", wide: false });
  }
  if (adds.settings > 0) {
    rows.push({ key: "settings", title: counted(adds.settings, "setting", "settings"), names: [], icon: "settings", wide: false });
  }
  for (const o of adds.offers) {
    rows.push({
      key: `offer:${o.id}`,
      title: `A slot for other plugins: ${o.id}`,
      names: [o.kind, o.accepts ? `accepts ${o.accepts}` : undefined].filter((x): x is string => typeof x === "string" && x !== ""),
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

export function programRows(p: PluginPermissions["programs"]): ProgramRow[] {
  const split = (entry: string, always: boolean): ProgramRow => {
    const { program, range } = splitProgram(entry);
    return { program, range: range === "" ? null : range, always };
  };
  return [...p.always.map((e) => split(e, true)), ...p.detect.map((e) => split(e, false))];
}
