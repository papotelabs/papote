// What the Calendar tab keeps so the person finds it as they left it after a tab switch (the view's
// worker is stopped), a reload or a restart (the manual is packages/plugin/src/view/kept.ts): the
// event form left open with what was typed in it, for the day of the event it edits. Written 300 ms
// after the last change, cleared once the form is saved or closed. The day picked and the view are in
// the tab's address, not here. Every value read is checked.

import { keptState } from "@papote/plugin/view";
import { isDay, type Day } from "./dates.ts";
import { EVERY, type Draft } from "./model.ts";

export type Scope = "one" | "all";

/** The form as it was left: what its fields held, the scope picked, and the day each scope shows. */
export interface FormStart {
  scope: Scope;
  dates: Record<Scope, string>;
  draft: Draft;
}

/** The form left open: the day of the event it edits (null: a new one, on `day`), and its fields. */
export interface FormDraft extends FormStart {
  event: { id: string; date: Day } | null;
  day: Day;
}

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);
const isText = (v: unknown): v is string => typeof v === "string";
const isCount = (v: unknown): v is number | null => v === null || (typeof v === "number" && Number.isFinite(v));
const isScope = (v: unknown): v is Scope => v === "one" || v === "all";

/** A kept draft of the form's fields, or undefined when a field is missing or of another kind. */
export function readDraft(v: unknown): Draft | undefined {
  if (!isRecord(v)) return undefined;
  const { title, date, allDay, start, end, note, every, interval, ends, until, count } = v;
  if (![title, date, start, end, note, until].every(isText) || typeof allDay !== "boolean") return undefined;
  const everyOk = every === "" || EVERY.some((e) => e === every);
  if (!everyOk || !isCount(interval) || !isCount(count) || !(ends === "never" || ends === "until" || ends === "count")) return undefined;
  return {
    title: title as string, date: date as string, allDay, start: start as string, end: end as string, note: note as string,
    every: every as Draft["every"], interval, ends, until: until as string, count,
  };
}

/** A kept form, or undefined when it is not one. */
export function readFormDraft(v: unknown): FormDraft | undefined {
  if (!isRecord(v) || !isScope(v.scope) || !isRecord(v.dates) || typeof v.day !== "string" || !isDay(v.day)) return undefined;
  const { one, all } = v.dates;
  if (!isText(one) || !isText(all)) return undefined;
  const e = v.event;
  const event = e === null ? null : isRecord(e) && isText(e.id) && typeof e.date === "string" && isDay(e.date) ? { id: e.id, date: e.date } : undefined;
  const draft = readDraft(v.draft);
  if (event === undefined || draft === undefined) return undefined;
  return { event, day: v.day, scope: v.scope, dates: { one, all }, draft };
}

/** The store, declared at its first use (the tab's start): a module imported outside a view touches nothing. */
function declare() {
  const kept = keptState();
  return { kept, form: kept.field<FormDraft | null>("event.draft", null, readFormDraft, { typed: true }) };
}

let declared: ReturnType<typeof declare> | null = null;

/** The kept values of the tab. */
export function kept(): ReturnType<typeof declare> {
  declared ??= declare();
  return declared;
}
