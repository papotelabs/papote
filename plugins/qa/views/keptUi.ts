// What the QA tab keeps so the person finds it as they left it after a tab switch (the view's worker
// is stopped), a reload or a restart (packages/plugin/src/view/kept.ts is the manual):
// - in the address, what is shown: the scenario in the centre (`?scenario=`), or the findings of
//   every run (`?view=findings`) with the selected finding (`&finding=`);
// - in `keptState()`, the lasting choices (the ticked rows, the folders closed, the list's filter and
//   tag chips, the findings' filters) and the drafts: the scenario form, the one-field prompt and the
//   Ignore dialog with what was typed in them, each cleared once saved or cancelled.
// Every value read is checked; one naming something gone is dropped by the tab, silently.

import { keptState, navigate, type KeptField } from "@papote/plugin/view";
import type { FindingKind, FindingState, Severity } from "../shared/types.ts";
import type { Filters } from "./model.ts";
import type { Draft } from "./scenarioForm.ts";

/** The most ticked rows and closed folders kept (the least recent dropped). */
export const KEPT_MAX = 200;

const KINDS: readonly FindingKind[] = ["bug", "spec", "ui"];
const SEVERITIES: readonly Severity[] = ["high", "medium", "low"];
const STATES: readonly (FindingState | "all")[] = ["all", "new", "fixing", "fixed", "ignored"];
const DRAFT_KEYS = ["name", "dir", "script", "tags", "goal", "steps", "expected"] as const satisfies readonly (keyof Draft)[];

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);
const isText = (v: unknown): v is string => typeof v === "string";
const texts = (v: unknown): string[] | undefined => (Array.isArray(v) && v.every(isText) ? v.slice(-KEPT_MAX) : undefined);
const text = (v: unknown): string | undefined => (isText(v) ? v : undefined);
const among = <T>(all: readonly T[], v: unknown): v is T => all.includes(v as T);

/** The tag chips chosen, and whether they show every tag. */
export interface KeptTags {
  tags: string[];
  open: boolean;
}

/** The findings' filters as kept (arrays, not sets). */
export interface KeptFilters {
  kinds: FindingKind[];
  severities: Severity[];
  state: FindingState | "all";
  showIgnored: boolean;
}

/** The scenario form left open: the scenario it edits (null: a new one) and what its fields hold. */
export interface FormDraft {
  editing: string | null;
  values: Draft;
}

/** Which one-field prompt is open, enough to open it again. */
export type PromptMemo = { kind: "move"; ids: string[] } | { kind: "newFolder"; parent: string } | { kind: "rename"; path: string };

/** The one-field prompt left open, with what was typed. */
export type PromptDraft = PromptMemo & { value: string };

/** The Ignore dialog left open with a reason typed, and the finding it is about. */
export interface IgnoreDraft {
  finding: string;
  reason: string;
}

function readTags(v: unknown): KeptTags | undefined {
  const tags = isRecord(v) ? texts(v.tags) : undefined;
  return isRecord(v) && tags && typeof v.open === "boolean" ? { tags, open: v.open } : undefined;
}

function readFilters(v: unknown): KeptFilters | undefined {
  if (!isRecord(v) || !Array.isArray(v.kinds) || !Array.isArray(v.severities) || typeof v.showIgnored !== "boolean") return undefined;
  if (!among(STATES, v.state)) return undefined;
  const kinds = (v.kinds as unknown[]).filter((k): k is FindingKind => among(KINDS, k));
  const severities = (v.severities as unknown[]).filter((k): k is Severity => among(SEVERITIES, k));
  return { kinds, severities, state: v.state, showIgnored: v.showIgnored };
}

/** What a form's fields held, or undefined when a field is missing. */
export function readDraft(v: unknown): Draft | undefined {
  if (!isRecord(v)) return undefined;
  const out: Partial<Draft> = {};
  for (const key of DRAFT_KEYS) {
    const value = v[key];
    if (!isText(value)) return undefined;
    out[key] = value;
  }
  return out as Draft;
}

function readForm(v: unknown): FormDraft | undefined {
  if (!isRecord(v) || !(v.editing === null || isText(v.editing))) return undefined;
  const values = readDraft(v.values);
  return values ? { editing: v.editing, values } : undefined;
}

function readPrompt(v: unknown): PromptDraft | undefined {
  if (!isRecord(v) || !isText(v.value)) return undefined;
  const ids = texts(v.ids);
  if (v.kind === "move" && ids && ids.length > 0) return { kind: "move", ids, value: v.value };
  if (v.kind === "newFolder" && isText(v.parent)) return { kind: "newFolder", parent: v.parent, value: v.value };
  if (v.kind === "rename" && isText(v.path) && v.path !== "") return { kind: "rename", path: v.path, value: v.value };
  return undefined;
}

function readIgnore(v: unknown): IgnoreDraft | undefined {
  return isRecord(v) && isText(v.finding) && isText(v.reason) ? { finding: v.finding, reason: v.reason } : undefined;
}

const kept = keptState();

/** The scenarios ticked in the list, in the order the list reported them. */
export const keptPicked = kept.field<string[]>("list.picked", [], texts);
/** The folders the person closed in the scenario tree. */
export const keptCollapsed = kept.field<string[]>("tree.collapsed", [], texts);
/** The scenario list's filter text. */
export const keptFilterText = kept.field("list.filterText", "", text, { typed: true });
export const keptTags = kept.field<KeptTags>("list.tags", { tags: [], open: false }, readTags);
export const keptFilters = kept.field<KeptFilters>("findings.filters", { kinds: [], severities: [], state: "all", showIgnored: false }, readFilters);
export const keptForm = kept.field<FormDraft | null>("form.draft", null, readForm, { typed: true });
export const keptPrompt = kept.field<PromptDraft | null>("prompt.draft", null, readPrompt, { typed: true });
export const keptIgnore = kept.field<IgnoreDraft | null>("ignore.draft", null, readIgnore, { typed: true });

/** Reads every kept value (never rejects): await it before the first draw. */
export const loadKept = (): Promise<void> => kept.load();

/** Sets `field` to `value` only when it differs (each set writes). */
export function keepIn<T>(field: KeptField<T>, value: T): void {
  if (JSON.stringify(field.get()) !== JSON.stringify(value)) field.set(value);
}

/** The findings' filters of what is kept. */
export const filtersOf = (k: KeptFilters): Filters => ({ kinds: new Set(k.kinds), severities: new Set(k.severities), state: k.state, showIgnored: k.showIgnored });

/** The findings' filters as kept. */
export const keptOfFilters = (f: Filters): KeptFilters => ({ kinds: [...f.kinds], severities: [...f.severities], state: f.state, showIgnored: f.showIgnored });

/** What the address shows: a scenario, or the findings of every run and the finding selected there. */
export interface Address {
  scenario: string | null;
  findings: boolean;
  finding: string | null;
}

/** The address of a tab context (anything else reads as nothing shown). */
export function addressOf(context: Record<string, unknown>): Address {
  const q = isRecord(context.query) ? context.query : {};
  const findings = q.view === "findings";
  const scenario = !findings && isText(q.scenario) && q.scenario !== "" ? q.scenario : null;
  const finding = findings && isText(q.finding) && q.finding !== "" ? q.finding : null;
  return { scenario, findings, finding };
}

/** The query that says `a`. */
export function queryOf(a: Address): Record<string, string> {
  if (a.findings) return a.finding === null ? { view: "findings" } : { view: "findings", finding: a.finding };
  return a.scenario === null ? {} : { scenario: a.scenario };
}

/** The address as the tab last sent or heard it: sent again only when what is shown differs. */
export class AddressKeeper {
  private sent = "";
  private push = false;

  /** The next address is the person's move (Back comes back to the one before); otherwise it replaces. */
  moved(): void {
    this.push = true;
  }

  /** `a` was heard from the shell: answers whether it differs from the last one (not the tab's own, heard back), and takes it. */
  heard(a: Address): boolean {
    const sig = JSON.stringify(queryOf(a));
    if (sig === this.sent) return false;
    this.sent = sig;
    return true;
  }

  /** Sends `a` unless it is the last one. */
  send(a: Address): void {
    const query = queryOf(a);
    const push = this.push;
    this.push = false;
    if (this.heard(a)) navigate({ path: [], query, replace: !push });
  }
}
