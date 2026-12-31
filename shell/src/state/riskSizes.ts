// The Risk sizes table (wiki: Permissions and approval levels › 2, 8): the rows grouped by kind,
// which of them differ from Papote's, the table with one row set, added or removed, and the page's
// state and calls (`createRiskSizesPage`), and the tools of the added plugins a `tool:` row may size
// (`readPluginTools`). The server is the judge of a row (`settings.saveRiskSizes` refuses a
// `plugin.grant` row or a repeated item).

import type { Size } from "@bindings/Size";
import type { ToolView } from "@bindings/ToolView";
import type { RiskSizesView, SizeRow } from "../api/levelWire";
import { createStore, reconcile, unwrap } from "solid-js/store";
import { itemWords, kindOf, kindWords } from "./levelRules";

/** The sizes, smallest first. */
export const SIZES: readonly Size[] = ["small", "medium", "large"];

/** The kinds a row may size, in the order the page lists them. A `tool:` row overrides the size its plugin declares. */
export const SIZED_KINDS: readonly string[] = [
  "program", "files.read", "files.write", "files.cache", "network", "page", "embed", "secret", "capability", "tool",
  "agent.call", "settings.change", "plugin.add", "workspace.delete",
  "conversation.child",
];

/** A group of rows of one kind. */
export interface SizeGroup {
  kind: string;
  rows: SizeRow[];
}

/** The rows grouped by kind in the page's order, each group in the table's order; a kind with no row has no group. */
export function groupRows(rows: readonly SizeRow[]): SizeGroup[] {
  const order = [...SIZED_KINDS, ...rows.map((r) => kindOf(r.item)).filter((k) => !SIZED_KINDS.includes(k))];
  const kinds = [...new Set(order)];
  return kinds
    .map((kind) => ({ kind, rows: rows.filter((r) => kindOf(r.item) === kind) }))
    .filter((g) => g.rows.length > 0);
}

/** The size Papote's table gives `item`, or undefined when it has no row for it. */
export function shippedSize(shipped: readonly SizeRow[], item: string): Size | undefined {
  return shipped.find((r) => r.item === item)?.size;
}

/** How a row stands against Papote's: its own, as shipped, changed or added by the person. */
export type RowState = "shipped" | "changed" | "added";

export function rowState(shipped: readonly SizeRow[], row: SizeRow): RowState {
  const was = shippedSize(shipped, row.item);
  if (was === undefined) return "added";
  return was === row.size ? "shipped" : "changed";
}

/** Whether the person lowered a row Papote rates higher ("Papote rates this large"). */
export function loweredFrom(shipped: readonly SizeRow[], row: SizeRow): Size | null {
  const was = shippedSize(shipped, row.item);
  if (was === undefined) return null;
  return SIZES.indexOf(row.size) < SIZES.indexOf(was) ? was : null;
}

/** `rows` with the size of `item` set, or the row added at the end when the table has none for it. */
export function withSize(rows: readonly SizeRow[], item: string, size: Size): SizeRow[] {
  if (rows.some((r) => r.item === item)) return rows.map((r) => (r.item === item ? { ...r, size } : r));
  return [...rows, { item, size }];
}

/** `rows` without the row of `item`. */
export function withoutSize(rows: readonly SizeRow[], item: string): SizeRow[] {
  return rows.filter((r) => r.item !== item);
}

/** `rows` with the row of `item` put back as Papote ships it; a row Papote has none for is removed. */
export function resetSize(rows: readonly SizeRow[], shipped: readonly SizeRow[], item: string): SizeRow[] {
  const was = shippedSize(shipped, item);
  return was === undefined ? withoutSize(rows, item) : withSize(rows, item, was);
}

/** Whether the row of `item` shows under the filter typed: the item, its plain words or its group's heading hold the text (an empty filter shows all). */
export function sizeRowShown(filter: string, item: string): boolean {
  const text = filter.trim().toLowerCase();
  return [item, itemWords(item), kindWords(kindOf(item), true)].some((words) => words.toLowerCase().includes(text));
}

/** The rows' kinds, in the page's order: what the page draws a group for. */
export function groupKinds(rows: readonly SizeRow[]): string[] {
  return groupRows(rows).map((g) => g.kind);
}

/* ---------- Plugin tools ---------- */

/** The item a `tool:` row of `plugin`'s `tool` names. */
export function toolItem(plugin: string, tool: string): string {
  return `tool:${plugin}.${tool}`;
}

/** A plugin the tool picker lists the tools of. */
export interface ToolOwner {
  id: string;
  name: string;
}

/** One tool an added plugin declares, with the size its manifest gives it (small when it says none). */
export interface PluginTool {
  plugin: string;
  pluginName: string;
  tool: string;
  size: Size;
}

/** The tools of `owners`, in their order then the manifest's; `failed` names the plugins whose tools could not be read. */
export async function readPluginTools(
  owners: readonly ToolOwner[],
  toolsOf: (plugin: string) => Promise<readonly ToolView[] | undefined>,
): Promise<{ tools: PluginTool[]; failed: string[] }> {
  const answers = await Promise.allSettled(owners.map((o) => toolsOf(o.id)));
  const tools: PluginTool[] = [];
  const failed: string[] = [];
  answers.forEach((answer, i) => {
    const owner = owners[i];
    if (owner === undefined) return;
    if (answer.status === "rejected") { failed.push(owner.name); return; }
    for (const t of answer.value ?? []) tools.push({ plugin: owner.id, pluginName: owner.name, tool: t.name, size: t.size });
  });
  return { tools, failed };
}

/* ---------- The page ---------- */

export interface RiskSizesPageState {
  view: RiskSizesView | null;
  error: string | null;
  busy: boolean;
}

export interface RiskSizesDeps {
  read: () => Promise<RiskSizesView>;
  save: (rows: SizeRow[]) => Promise<RiskSizesView>;
  reset: () => Promise<RiskSizesView>;
  messageOf: (error: unknown) => string;
}

export interface RiskSizesPage {
  state: RiskSizesPageState;
  load: () => void;
  /** Saves the whole table; true once saved. */
  save: (rows: SizeRow[]) => Promise<boolean>;
  /** Puts Papote's table back; true once done. */
  resetAll: () => Promise<boolean>;
}

/**
 * The page's state and calls. Each answer is merged into the view by item (`reconcile`), so a row
 * that is still there keeps its object, and with it its drawn row and the control the person used.
 */
export function createRiskSizesPage(deps: RiskSizesDeps): RiskSizesPage {
  const [state, setState] = createStore<RiskSizesPageState>({ view: null, error: null, busy: false });
  const show = (view: RiskSizesView) => { setState("view", reconcile(view, { key: "item" })); };
  const load = () => {
    deps.read().then(
      (view) => { show(view); setState("error", null); },
      (error: unknown) => { setState("error", deps.messageOf(error)); },
    );
  };
  const run = async (work: () => Promise<RiskSizesView>): Promise<boolean> => {
    if (state.busy) return false;
    setState({ busy: true, error: null });
    try {
      show(await work());
      return true;
    } catch (error) {
      setState("error", deps.messageOf(error));
      return false;
    } finally {
      setState("busy", false);
    }
  };
  return {
    state,
    load,
    // The rows are made of the view's: sent as plain data, never as the store's live rows.
    save: (rows) => run(() => deps.save(structuredClone(unwrap(rows)))),
    resetAll: () => run(deps.reset),
  };
}
