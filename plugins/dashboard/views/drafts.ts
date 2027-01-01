// What the Dashboard keeps of what the person typed and left open, so it comes back as they left it
// after a tab switch (the view's worker is stopped), a reload or a restart (the manual is
// packages/plugin/src/view/kept.ts): a Note's text editor, a Note's "Have an agent write it…" form,
// a Todos panel's "Add a todo" text and a By tag panel's field, each by the panel's id (a `map`:
// the same panel kind is on the page several times), and the details dialog (rename) by its
// dashboard. Each is cleared once saved or cancelled, and dropped when its panel or dashboard is gone.
// Nothing is kept of the chooser: its search is for the slot it opened on (the popover is transient).

import { agentChipValueOf, keptState } from "@papote/plugin/view";
import type { DashboardData } from "../shared/types.ts";
import type { Draft } from "./automation.ts";

/** A Note's text editor left open: what its title and text fields hold. */
export interface NoteDraft {
  title: string;
  text: string;
}

/** The details dialog left open with something typed, on dashboard `dashboard`. */
export interface DetailsDraft {
  dashboard: string;
  name: string;
  icon: string;
}

/** How many panels keep a draft of each kind at most (the least recently typed dropped). */
const MAX_PANELS = 50;
const KINDS: readonly Draft["kind"][] = ["manual", "every", "start", "daily"];

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);
const isText = (v: unknown): v is string => typeof v === "string";
const text = (v: unknown): string | undefined => (isText(v) && v !== "" ? v : undefined);

const readNote = (v: unknown): NoteDraft | undefined => (isRecord(v) && isText(v.title) && isText(v.text) ? { title: v.title, text: v.text } : undefined);

/** An automation form's draft, or undefined when any field is not one. */
export function readAutomationDraft(v: unknown): Draft | undefined {
  if (!isRecord(v) || !isText(v.title) || !isText(v.prompt) || !isText(v.at)) return undefined;
  const chip = agentChipValueOf(v.chip);
  const kind = KINDS.find((k) => k === v.kind);
  if (!chip || kind === undefined || !(v.hours === null || (typeof v.hours === "number" && Number.isFinite(v.hours)))) return undefined;
  return { title: v.title, prompt: v.prompt, chip, kind, hours: v.hours, at: v.at };
}

function readDetails(v: unknown): DetailsDraft | undefined {
  return isRecord(v) && isText(v.dashboard) && isText(v.name) && isText(v.icon) ? { dashboard: v.dashboard, name: v.name, icon: v.icon } : undefined;
}

/** The store, declared at its first use (the view's start): a module imported outside a view (a test of the grid's placing) touches nothing. */
function declare() {
  const kept = keptState();
  return {
    kept,
    /** A Note's text editor, by panel. */
    notes: kept.map<NoteDraft>("note.drafts", readNote, { max: MAX_PANELS, typed: true }),
    /** A Note's automation form, by panel. */
    automations: kept.map<Draft>("automation.drafts", readAutomationDraft, { max: MAX_PANELS, typed: true }),
    /** A Todos panel's "Add a todo" text, by panel. */
    todos: kept.map<string>("todo.drafts", text, { max: MAX_PANELS, typed: true }),
    /** A By tag panel's field, by panel. */
    tags: kept.map<string>("tag.drafts", text, { max: MAX_PANELS, typed: true }),
    /** The details dialog. */
    details: kept.field<DetailsDraft | null>("details.draft", null, readDetails, { typed: true }),
  };
}

let declared: ReturnType<typeof declare> | null = null;

/** The drafts, by kind. */
export function drafts(): ReturnType<typeof declare> {
  declared ??= declare();
  return declared;
}

/** Reads every draft (never rejects): await it before the first draw. */
export const loadDrafts = (): Promise<void> => drafts().kept.load();

/** Keeps `value` as panel `id`'s text in `map`, or forgets it when empty. */
export function keepText(map: ReturnType<typeof declare>["todos"], id: string, value: string): void {
  if (value === "") map.delete(id);
  else map.set(id, value);
}

/** Drops the drafts of the panels and the dashboard no longer in `dashboards` (as read). */
export function forgetGone(dashboards: readonly DashboardData[]): void {
  const d = drafts();
  const ids = new Set(dashboards.flatMap((x) => x.panels.map((p) => p.id)));
  for (const map of [d.notes, d.automations, d.todos, d.tags]) map.prune((id) => ids.has(id));
  const details = d.details.get();
  if (details !== null && !dashboards.some((x) => x.id === details.dashboard)) d.details.clear();
}
