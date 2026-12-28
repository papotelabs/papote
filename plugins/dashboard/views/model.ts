// The view's pure decisions, apart from drawing: the size words, a panel's state from the
// `slot.list` answer (wiki: Dashboard plugin › Panel states), the chooser's groups (› Chooser), the
// counts a delete names, the dashboards' order, and new ids.

import type { EmptySlot, Height } from "../shared/layout.ts";
import { BY_TAG, NEEDS_YOU, NOTE, OWN, SPEND, TODOS, WORKING, entrySize, isConversationPanel, noteText, todoItems, type ConversationPanel, type DashboardData, type PanelData, type SlotList } from "../shared/types.ts";
import { automationOf } from "./automation.ts";
import type { Key, Words } from "./strings.ts";

const WIDTH_KEYS: Record<number, Key> = { 1: "widthQuarter", 2: "widthHalf", 3: "widthThree", 4: "widthFull" };
export const HEIGHTS: readonly Height[] = ["fit", 1, 2, 3, 4, 5, 6, 7, 8];

export function widthWord(w: Words, width: number): string {
  return w.t(WIDTH_KEYS[width] ?? "widthFull");
}

export function heightWord(w: Words, height: Height): string {
  return height === "fit" ? w.t("heightFit") : w.plural("rows", height);
}

/** "Half · 3 rows". */
export function sizeWords(w: Words, width: number, height: Height): string {
  return w.t("sizeLabel", { width: widthWord(w, width), height: heightWord(w, height) });
}

/** "2 columns free", or "2 columns · 3 rows free" for a slot taller than a row. */
export function slotWords(w: Words, slot: EmptySlot): string {
  if (slot.rows <= 1) return w.plural("free", slot.columns);
  return w.t("freeRows", { columns: w.plural("columns", slot.columns), rows: w.plural("rows", slot.rows) });
}

/** What a panel's frame holds. `name`: the lending plugin's display name. */
export type PanelState =
  | { kind: "note" }
  | { kind: "todos" }
  /** One of the built-in conversation panels (views/convBody.ts). */
  | { kind: "conversations"; panel: ConversationPanel }
  /** The list of lent panels is not known yet. */
  | { kind: "loading" }
  | { kind: "lent"; name: string }
  | { kind: "failed"; name: string; message: string }
  | { kind: "not-added"; name: string }
  | { kind: "switched-off"; name: string }
  /** Its entry is one the core cannot use: its author must fix it. */
  | { kind: "broken"; name: string; message: string }
  | { kind: "not-offered"; name: string }
  | { kind: "list-failed"; reason: string };

/** A plugin's display name from the list (added, then known but not added); its id when neither names it. */
export function pluginName(list: SlotList | null | { error: string }, id: string): string {
  if (list === null || "error" in list) return id;
  return (list.plugins.find((p) => p.id === id) ?? list.notAdded.find((p) => p.id === id))?.name ?? id;
}

/**
 * A saved panel's state, read off one `slot.list` answer in the spec's order (wiki: Dashboard
 * plugin › How the dashboard learns the list): not added, failed, drawn, switched off, broken,
 * else no longer offered. `list`: `null` while it loads, or why asking failed.
 */
export function panelState(p: PanelData, list: SlotList | null | { error: string }): PanelState {
  if (p.plugin === OWN && p.panel === NOTE) return { kind: "note" };
  if (p.plugin === OWN && p.panel === TODOS) return { kind: "todos" };
  if (p.plugin === OWN && isConversationPanel(p.panel)) return { kind: "conversations", panel: p.panel };
  if (list === null) return { kind: "loading" };
  if ("error" in list) return { kind: "list-failed", reason: list.error };
  const name = pluginName(list, p.plugin);
  if (!list.plugins.some((x) => x.id === p.plugin)) return { kind: "not-added", name };
  const down = list.unavailable.find((u) => u.plugin === p.plugin);
  if (down) return { kind: "failed", name, message: down.message };
  if (list.contributions.some((c) => c.plugin === p.plugin && c.id === p.panel)) return { kind: "lent", name };
  if (list.withheld.some((w) => w.plugin === p.plugin && w.id === p.panel)) return { kind: "switched-off", name };
  const error = list.errors.find((e) => e.plugin === p.plugin && e.contribution === p.panel);
  if (error) return { kind: "broken", name, message: error.message };
  return { kind: "not-offered", name };
}

/** Only Remove applies to a panel that is not offered: its size and place wait for it to come back. */
export function removeOnly(s: PanelState): boolean {
  return s.kind === "not-added" || s.kind === "switched-off" || s.kind === "broken" || s.kind === "not-offered";
}

export interface Choice {
  plugin: string;
  panel: string;
  title: string;
  description: string;
  icon?: string;
  width: number;
  height: Height;
}

export interface ChoiceGroup {
  plugin: string;
  title: string;
  choices: Choice[];
  /** The plugin failed: why, and no choices. */
  failure?: string;
}

/** The chooser's groups, each named by its plugin's display name: the Dashboard's own first, then each lending plugin by that name, A to Z whatever its case. */
export function chooserGroups(w: Words, list: SlotList): ChoiceGroup[] {
  const own: ChoiceGroup = {
    plugin: OWN,
    title: w.t("chooserOwn"),
    choices: [
      { plugin: OWN, panel: NOTE, title: w.t("noteTitle"), description: w.t("noteDescription"), icon: "file-text", width: 2, height: "fit" },
      { plugin: OWN, panel: TODOS, title: w.t("todosTitle"), description: w.t("todosDescription"), icon: "square-check", width: 1, height: 3 },
      // The conversation panels: sizes as backend/src/tools.rs `own_offer` gives them.
      { plugin: OWN, panel: NEEDS_YOU, title: w.t("needsYouTitle"), description: w.t("needsYouDescription"), icon: "bell", width: 2, height: "fit" },
      { plugin: OWN, panel: WORKING, title: w.t("workingTitle"), description: w.t("workingDescription"), icon: "bot", width: 2, height: "fit" },
      { plugin: OWN, panel: SPEND, title: w.t("spendTitle"), description: w.t("spendDescription"), icon: "coins", width: 2, height: "fit" },
      { plugin: OWN, panel: BY_TAG, title: w.t("byTagTitle"), description: w.t("byTagDescription"), icon: "tag", width: 1, height: "fit" },
    ],
  };
  const groups: ChoiceGroup[] = [own];
  const groupOf = (plugin: string) => {
    let g = groups.find((x) => x.plugin === plugin);
    if (!g) {
      g = { plugin, title: pluginName(list, plugin), choices: [] };
      groups.push(g);
    }
    return g;
  };
  for (const c of list.contributions) {
    if (c.plugin === OWN) continue;
    const size = entrySize(c.entry);
    const description = typeof c.entry.description === "string" ? c.entry.description : "";
    groupOf(c.plugin).choices.push({ plugin: c.plugin, panel: c.id, title: c.title ?? c.id, description, ...(c.icon ? { icon: c.icon } : {}), ...size });
  }
  for (const u of list.unavailable) groupOf(u.plugin).failure = u.message;
  const names = new Intl.Collator(w.locale, { sensitivity: "base" });
  return [own, ...groups.slice(1).sort((x, y) => names.compare(x.title, y.title))];
}

/** What deleting a dashboard takes with it. */
export function deleteCounts(d: DashboardData): { panels: number; todos: number } {
  const todos = d.panels.reduce((n, p) => n + (p.plugin === OWN && p.panel === TODOS ? (todoItems(p.config)?.length ?? 0) : 0), 0);
  return { panels: d.panels.length, todos };
}

/** What the delete dialog says of them: todos are named only when there are some. */
export function deleteWords(w: Words, n: { panels: number; todos: number }): string {
  if (n.panels === 0) return w.t("deleteEmpty");
  if (n.todos === 0) return w.plural("deletePanels", n.panels);
  return w.t("deleteBody", { panels: w.plural("panelsCount", n.panels), todos: w.plural("todosCount", n.todos) });
}

/** Whether removing the panel loses what the person wrote (an automated note: its prompt and its output here), and asks first. */
export function removeAsks(p: PanelData): { items: number } | { note: true } | { automated: true } | null {
  if (p.plugin !== OWN) return null;
  if (p.panel === TODOS) {
    const n = todoItems(p.config)?.length ?? 0;
    return n > 0 ? { items: n } : null;
  }
  if (p.panel !== NOTE) return null;
  if (automationOf(p.config) !== null) return { automated: true };
  return noteText(p.config).trim() !== "" ? { note: true } : null;
}

/** What a new panel of the dashboard's own kinds starts with: no items, an empty text; any other panel starts empty. */
export function startingConfig(c: Choice): Record<string, unknown> {
  if (c.plugin !== OWN) return {};
  if (c.panel === TODOS) return { items: [] };
  return c.panel === NOTE ? { text: "" } : {};
}

/** The dashboards' ids with `id` moved by `step` (-1 earlier, 1 later); `null` at an end. */
export function reordered(ids: readonly string[], id: string, to: number): string[] | null {
  const from = ids.indexOf(id);
  if (from < 0 || !Number.isInteger(to) || to < 0 || to >= ids.length || to === from) return null;
  const out = ids.filter((x) => x !== id);
  out.splice(to, 0, id);
  return out;
}

const CROCKFORD = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/** A new id: the prefix (`p`), `_`, and a ULID (48 bits of time, 80 random). */
export function newId(prefix: string, now = Date.now(), random: Uint8Array = crypto.getRandomValues(new Uint8Array(10))): string {
  let time = "";
  let t = now;
  for (let i = 0; i < 10; i += 1) {
    time = (CROCKFORD[t % 32] ?? "0") + time;
    t = Math.floor(t / 32);
  }
  let bits = 0n;
  for (const b of random) bits = (bits << 8n) | BigInt(b);
  let rand = "";
  for (let i = 0; i < 16; i += 1) {
    rand = (CROCKFORD[Number(bits & 31n)] ?? "0") + rand;
    bits >>= 5n;
  }
  return `${prefix}_${time}${rand}`;
}

/**
 * The words this view has for icons of the shared catalogue (`ICON_CATALOGUE`, which the details
 * dialog's icon picker offers whole): the picker's `labels`. An icon without a word shows its name.
 */
export const ICON_WORDS: Readonly<Record<string, Key>> = {
  "layout-dashboard": "iconDashboard",
  kanban: "iconKanban",
  house: "iconHouse",
  "square-check": "iconCheck",
  "file-text": "iconFile",
  bell: "iconBell",
  globe: "iconGlobe",
  brain: "iconBrain",
  bot: "iconBot",
  coins: "iconCoins",
  eye: "iconEye",
  key: "iconKey",
  palette: "iconPalette",
  package: "iconPackage",
  wrench: "iconWrench",
  monitor: "iconMonitor",
  play: "iconPlay",
  folder: "iconFolder",
  search: "iconSearch",
};
