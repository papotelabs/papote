// What the backend answers the view, and the checks the view runs on it before drawing (a file
// from git, a backend of another version): the wiki's Dashboard plugin › Storage and › How the
// dashboard learns the list. The backend's own model is backend/src/model.rs.

import { isObject } from "@papote/plugin/view";
import { MAX_ROW, type Height } from "./layout.ts";

export type { Height };

/** The plugin's own id, and its built-in panel kinds. */
export const OWN = "dashboard";
export const NOTE = "note";
export const TODOS = "todos";
/** The built-in conversation panels (views/conv*.ts), drawn from the core's `conversation.list`: their config holds only their settings. */
export const NEEDS_YOU = "needs-you";
export const WORKING = "working";
export const SPEND = "spend";
export const BY_TAG = "by-tag";
export const CONVERSATION_PANELS = [NEEDS_YOU, WORKING, SPEND, BY_TAG] as const;
export type ConversationPanel = (typeof CONVERSATION_PANELS)[number];

export function isConversationPanel(panel: string): panel is ConversationPanel {
  return (CONVERSATION_PANELS as readonly string[]).includes(panel);
}

export interface PanelData {
  id: string;
  plugin: string;
  panel: string;
  title: string;
  width: number;
  height: Height;
  column: number;
  row: number;
  config: Record<string, unknown>;
}

export interface DashboardData {
  id: string;
  name: string;
  icon: string;
  panels: PanelData[];
}

export interface Limits {
  maxDashboards: number;
  maxPanels: number;
  maxConfigKB: number;
}

/** `dashboards.read`: `missing` is a workspace without the file (one dashboard shown, nothing written yet). */
export interface ReadAnswer {
  state: "ok" | "missing" | "unreadable";
  version: string;
  reason?: string;
  dashboards: DashboardData[];
  limits: Limits;
  /** The approval hash of each automated note as read, by panel id: what approving it names. */
  hashes: Record<string, string>;
}

/** `{ <panel id>: <hash> }` of an answer, checked: what is not text is left out. */
export function asHashes(v: unknown): Record<string, string> {
  // No prototype: no id can reach an inherited setter.
  const out = Object.create(null) as Record<string, string>;
  if (isObject(v)) for (const [id, hash] of Object.entries(v)) if (typeof hash === "string") out[id] = hash;
  return out;
}

/** One lent panel, as `slot.list` lists it. */
export interface Contribution {
  plugin: string;
  id: string;
  title?: string;
  icon?: string;
  priority: number;
  entry: { description?: unknown; width?: unknown; height?: unknown };
}

/** An added plugin, as the person knows it: its id and its display name. */
export interface SlotPlugin {
  id: string;
  name: string;
}

/**
 * `slot.list`'s answer (`SlotListAnswer` in bindings/). `plugins`: every plugin added in the
 * workspace, in the order added; `withheld`: an entry not offered now (`reason: "when"` today);
 * `errors`: an entry the core cannot use. `notAdded`: plugins the core knows that are not added (names only: not being in `plugins` is what says not added). The four read as `[]` when absent (an older core).
 */
export interface SlotList {
  contributions: Contribution[];
  unavailable: { plugin: string; reason: string; message: string }[];
  errors: { plugin: string; contribution: string; message: string }[];
  plugins: SlotPlugin[];
  withheld: { plugin: string; id: string; reason: string }[];
  /** Plugins the core knows that are not added: only to name a panel of one. */
  notAdded: SlotPlugin[];
}

export interface TodoItem {
  id: string;
  text: string;
  done: boolean;
}

/** A changing handler's answer: the new version, or the file changed since `version` was read. */
export type Written<T = object> = (T & { version: string }) | { conflict: { version: string } };

const isInt = (v: unknown, min: number, max: number): v is number => typeof v === "number" && Number.isInteger(v) && v >= min && v <= max;

/** The objects of a list; nothing when `v` is not one. */
const objects = (v: unknown): Record<string, unknown>[] => (Array.isArray(v) ? v.filter(isObject) : []);

export function isHeight(v: unknown): v is Height {
  return v === "fit" || isInt(v, 1, 8);
}

function asPanel(v: unknown): PanelData | null {
  if (!isObject(v)) return null;
  const { id, plugin, panel, title, width, height, column, row, config } = v;
  if (typeof id !== "string" || typeof plugin !== "string" || typeof panel !== "string" || typeof title !== "string") return null;
  if (!isInt(width, 1, 4) || !isHeight(height) || !isInt(column, 1, 4) || !isInt(row, 1, MAX_ROW)) return null;
  return { id, plugin, panel, title, width, height, column, row, config: isObject(config) ? config : {} };
}

export function asDashboard(v: unknown): DashboardData | null {
  if (!isObject(v) || typeof v.id !== "string" || typeof v.name !== "string" || typeof v.icon !== "string" || !Array.isArray(v.panels)) return null;
  const panels = v.panels.map(asPanel);
  if (panels.includes(null)) return null;
  return { id: v.id, name: v.name, icon: v.icon, panels: panels as PanelData[] };
}

/** `dashboards.read`'s answer, checked; `null` when it is not that shape. */
export function asReadAnswer(v: unknown): ReadAnswer | null {
  if (!isObject(v) || !Array.isArray(v.dashboards) || typeof v.version !== "string") return null;
  if (v.state !== "ok" && v.state !== "missing" && v.state !== "unreadable") return null;
  const dashboards = v.dashboards.map(asDashboard);
  if (dashboards.includes(null)) return null;
  const l = isObject(v.limits) ? v.limits : {};
  const limit = (x: unknown, d: number) => (isInt(x, 1, 1_000_000) ? x : d);
  return {
    state: v.state,
    version: v.version,
    ...(typeof v.reason === "string" ? { reason: v.reason } : {}),
    dashboards: dashboards as DashboardData[],
    limits: { maxDashboards: limit(l.maxDashboards, 9), maxPanels: limit(l.maxPanels, 12), maxConfigKB: limit(l.maxConfigKB, 16) },
    hashes: asHashes(v.hashes),
  };
}

/** A value shown as text: a string, or a number or boolean spelled out; anything else (an object would read "[object Object]") is the fallback. */
function asText(x: unknown, fallback: string): string {
  if (typeof x === "string") return x;
  return typeof x === "number" || typeof x === "boolean" ? String(x) : fallback;
}

/** The longest title the backend stores, in characters (`MAX_TITLE` in backend/src/model.rs). */
export const MAX_TITLE = 200;

/**
 * Another plugin's title made one the backend stores (`fit_title` in backend/src/model.rs):
 * control characters become spaces, then trimmed and cut to `MAX_TITLE` characters; `""` when
 * nothing is left.
 */
export function fitTitle(title: string): string {
  return Array.from(title.replace(/\p{Cc}/gu, " ").trim()).slice(0, MAX_TITLE).join("").trimEnd();
}

/** `slot.list`'s answer, checked; entries of another shape are left out, titles fitted. */
export function asSlotList(v: unknown): SlotList | null {
  if (!isObject(v) || !Array.isArray(v.contributions)) return null;
  const contributions: Contribution[] = [];
  for (const c of v.contributions) {
    if (!isObject(c) || typeof c.plugin !== "string" || typeof c.id !== "string") continue;
    const title = typeof c.title === "string" ? fitTitle(c.title) : "";
    contributions.push({
      plugin: c.plugin,
      id: c.id,
      ...(title !== "" ? { title } : {}),
      ...(typeof c.icon === "string" ? { icon: c.icon } : {}),
      priority: typeof c.priority === "number" ? c.priority : 0,
      entry: isObject(c.entry) ? c.entry : {},
    });
  }
  const unavailable = objects(v.unavailable).flatMap((u) =>
    typeof u.plugin === "string" ? [{ plugin: u.plugin, reason: asText(u.reason, "failed"), message: asText(u.message, "") }] : [],
  );
  const errors = objects(v.errors).flatMap((e) =>
    typeof e.plugin === "string" ? [{ plugin: e.plugin, contribution: asText(e.contribution, ""), message: asText(e.message, "") }] : [],
  );
  const named = (list: unknown): SlotPlugin[] =>
    objects(list).flatMap((p) => (typeof p.id === "string" ? [{ id: p.id, name: typeof p.name === "string" && p.name.trim() !== "" ? p.name : p.id }] : []));
  const plugins = named(v.plugins);
  const withheld = objects(v.withheld).flatMap((w) =>
    typeof w.plugin === "string" && typeof w.id === "string" ? [{ plugin: w.plugin, id: w.id, reason: asText(w.reason, "when") }] : [],
  );
  return { contributions, unavailable, errors, plugins, withheld, notAdded: named(v.notAdded) };
}

/** A Todos panel's items; `null` when its config holds something else. */
export function todoItems(config: Record<string, unknown>): TodoItem[] | null {
  const items = config.items ?? [];
  if (!Array.isArray(items)) return null;
  const out: TodoItem[] = [];
  for (const i of items) {
    if (!isObject(i) || typeof i.id !== "string" || typeof i.text !== "string" || typeof i.done !== "boolean") return null;
    out.push({ id: i.id, text: i.text, done: i.done });
  }
  return out;
}

/** A Note's text; empty when there is none. */
export function noteText(config: Record<string, unknown>): string {
  return typeof config.text === "string" ? config.text : "";
}

/** A lent panel's size when added: its entry's, checked (1-4 columns, fit or 1-8 rows), else half and fitting. */
export function entrySize(entry: Contribution["entry"]): { width: number; height: Height } {
  return { width: isInt(entry.width, 1, 4) ? entry.width : 2, height: isHeight(entry.height) ? entry.height : "fit" };
}

/** A config's size as the backend counts it: its JSON's UTF-8 bytes. */
export function configBytes(config: Record<string, unknown>): number {
  return new TextEncoder().encode(JSON.stringify(config)).length;
}
