// What the ComfyUI tab keeps of itself in the view's store (`keptState`, per plugin and workspace),
// so a tab switch (its worker stops), a reload or a restart gives it back as the person left it:
// the Change folder dialog with the path typed, and an Agent workflows dialog with what was typed.
// Both are drafts: written as typed, removed once saved or cancelled. Never imported by the card
// (card.ts): a card belongs to a conversation, which may be secret, and the store to the workspace.

import { isObject, keptState } from "@papote/plugin/view";
import type { Dialog } from "./workflowDialogs.ts";

/** The longest path kept for the folder dialog. */
const MAX_PATH = 4096;
/** The longest text of one field kept; a workflow's file longer than this is not kept (the rest of its dialog is). */
export const MAX_TEXT = 12_000;

/** A workflows dialog as kept: its fields as typed, its workflow by id. Never Remove: a confirmation is not kept. */
export type KeptDialog =
  | { kind: "add"; text: string; name: string; id: string; idTouched: boolean; description: string; source: string }
  | { kind: "replace"; wf: string; text: string; source: string }
  | { kind: "edit"; wf: string; name: string; description: string; defaults: Record<string, string> }
  | { kind: "input"; wf: string; pick: string; name: string };

const text = (v: unknown, max = 1000): v is string => typeof v === "string" && v.length <= max;
const file = (v: string): string => (v.length <= MAX_TEXT ? v : "");

/** What `d` keeps: `null` for Remove, a confirmation. */
export function keptDialogOf(d: Dialog): KeptDialog | null {
  switch (d.kind) {
    case "add": return { kind: "add", text: file(d.text), name: d.name, id: d.id, idTouched: d.idTouched, description: d.description, source: d.source };
    case "replace": return { kind: "replace", wf: d.wf.id, text: file(d.text), source: d.source };
    case "edit": return { kind: "edit", wf: d.wf.id, name: d.name, description: d.description, defaults: d.defaults };
    case "input": return { kind: "input", wf: d.wf.id, pick: d.pick, name: d.name };
    case "remove": return null;
  }
}

/** A kept dialog, checked; undefined for anything else. */
export function readKeptDialog(v: unknown): KeptDialog | undefined {
  if (!isObject(v)) return undefined;
  if (v.kind === "add") {
    if (!text(v.text, MAX_TEXT) || !text(v.name) || !text(v.id) || typeof v.idTouched !== "boolean" || !text(v.description) || !text(v.source)) return undefined;
    return { kind: "add", text: v.text, name: v.name, id: v.id, idTouched: v.idTouched, description: v.description, source: v.source };
  }
  if (!text(v.wf, 100) || v.wf === "") return undefined;
  if (v.kind === "replace") return text(v.text, MAX_TEXT) && text(v.source) ? { kind: "replace", wf: v.wf, text: v.text, source: v.source } : undefined;
  if (v.kind === "input") return text(v.pick) && text(v.name) ? { kind: "input", wf: v.wf, pick: v.pick, name: v.name } : undefined;
  if (v.kind !== "edit" || !text(v.name) || !text(v.description) || !isObject(v.defaults)) return undefined;
  const defaults = Object.entries(v.defaults);
  if (defaults.length > 50 || !defaults.every(([, d]) => text(d))) return undefined;
  return { kind: "edit", wf: v.wf, name: v.name, description: v.description, defaults: Object.fromEntries(defaults) as Record<string, string> };
}

const kept = keptState();
/** The Change folder dialog open, with the path typed in it. */
export const folderDraft = kept.field<string | null>("tab.folder", null, (v) => (text(v, MAX_PATH) ? v : undefined), { typed: true });
/** The Agent workflows dialog open, with what was typed in it. */
export const dialogDraft = kept.field<KeptDialog | null>("workflows.dialog", null, (v) => readKeptDialog(v), { typed: true });

/** Keeps `d` as the workflows dialog open, or none. */
export function keepDialog(d: Dialog | null): void {
  const next = d === null ? null : keptDialogOf(d);
  if (next === null) dialogDraft.clear();
  else dialogDraft.set(next);
}
