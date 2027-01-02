// The code editor's find and replace bar, kept per document (keptWidget.ts's id): open or not, its
// query, its replacement and its options come back after a reload, as they already did after a
// tab switch (the model lives with the document). Typed text: a draft, written 300 ms after the
// last change; the bar closed with nothing typed and no option set is the default, not kept.

import type { FindOptions } from "@papote/plugin";
import type { SetStoreFunction } from "solid-js/store";
import { keptStore } from "../state/kept";
import type { FindModel } from "./find";

/** The longest query or replacement kept. */
const MAX_TEXT = 2000;

const bool = (v: unknown): v is boolean => typeof v === "boolean";
const text = (v: unknown): v is string => typeof v === "string" && v.length <= MAX_TEXT;

/** A kept bar, checked: undefined for anything else. */
export function readFind(value: unknown): FindModel | undefined {
  if (typeof value !== "object" || value === null) return undefined;
  const v = value as Record<string, unknown>;
  const o = v.options as Record<string, unknown> | null | undefined;
  if (!bool(v.open) || !bool(v.showReplace) || !text(v.query) || !text(v.replace) || typeof o !== "object" || o === null) return undefined;
  if (!bool(o.caseSensitive) || !bool(o.wholeWord) || !bool(o.regexp)) return undefined;
  const options: FindOptions = { caseSensitive: o.caseSensitive, wholeWord: o.wholeWord, regexp: o.regexp };
  return { open: v.open, showReplace: v.showReplace, query: v.query, replace: v.replace, options };
}

const CLOSED: FindModel = { open: false, showReplace: false, query: "", replace: "", options: { caseSensitive: false, wholeWord: false, regexp: false } };

const keptFind = keptStore<FindModel>("editor.find", CLOSED, readFind, { scope: "workspace", max: 100, draft: true });

/** Puts the bar kept for `id` in a new model. */
export function seedFind(setFind: SetStoreFunction<FindModel>, id: string): void {
  const kept = keptFind.get(id);
  if (kept !== CLOSED) setFind({ ...kept, options: { ...kept.options } });
}

/** Keeps the bar as `model` holds it now (reading every field: an effect calling it follows them). */
export function keepFind(id: string, model: FindModel): void {
  const { caseSensitive, wholeWord, regexp } = model.options;
  keptFind.set(id, { open: model.open, showReplace: model.showReplace, query: model.query, replace: model.replace, options: { caseSensitive, wholeWord, regexp } });
}
