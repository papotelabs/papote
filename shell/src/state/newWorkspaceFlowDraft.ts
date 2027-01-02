// The New workspace dialog's draft (state/newWorkspaceFlow.ts): which opener shows it (Home or the
// top bar's switcher) and its form step as typed, the Name, the Folder and the starters ticked. A
// dialog open with something typed comes back open with it after a reload. Cancelling (the ✕,
// Escape, Cancel) and creating remove it at once: a creation running or done is never replayed,
// the dialog comes back on its form step only. One dialog shows at a time.

import { createSignal } from "solid-js";
import { isRecord } from "../api/patch";
import { keptRead, keptSignal } from "./kept";
import { STARTERS, type StarterId } from "./starters";

/** Where the dialog is opened from: each mounts its own. */
export type NewWorkspaceOpener = "home" | "topbar";

/** The form step's values. */
export interface NewWorkspaceForm {
  name: string;
  folder: string;
  ticks: Record<StarterId, boolean>;
}

interface Stored extends NewWorkspaceForm {
  opener: NewWorkspaceOpener;
}

const opener = keptRead.oneOf<NewWorkspaceOpener>(["home", "topbar"]);
const name = keptRead.text(200);
const folder = keptRead.text(4096);

function readTicks(v: unknown): Record<StarterId, boolean> | undefined {
  if (!isRecord(v)) return undefined;
  const out: Partial<Record<StarterId, boolean>> = {};
  for (const id of STARTERS) {
    const t = keptRead.boolean(v[id]);
    if (t === undefined) return undefined;
    out[id] = t;
  }
  return out as Record<StarterId, boolean>;
}

function readStored(v: unknown): Stored | undefined {
  if (!isRecord(v)) return undefined;
  const o = opener(v.opener);
  const n = name(v.name);
  const f = folder(v.folder);
  const ticks = readTicks(v.ticks);
  if (o === undefined || n === undefined || f === undefined || ticks === undefined) return undefined;
  return { opener: o, name: n, folder: f, ticks };
}

const [stored, setStored] = keptSignal<Stored | null>("frame.newWorkspace.draft", null, readStored, { draft: true });
/** The opener whose dialog is open; null: none. Open again at start when a draft was kept. */
const [openedBy, setOpenedBy] = createSignal<NewWorkspaceOpener | null>(stored()?.opener ?? null);

/** Whether `by`'s dialog is open. */
export function newWorkspaceOpen(by: NewWorkspaceOpener): boolean {
  return openedBy() === by;
}

/** Opens the dialog from `by`, with what was typed last when it was left open there. */
export function openNewWorkspace(by: NewWorkspaceOpener): void {
  if (stored()?.opener !== by) setStored(null);
  setOpenedBy(by);
}

/** Closes the dialog: cancelled, or the workspace created. Its draft goes at once. */
export function closeNewWorkspace(): void {
  setOpenedBy(null);
  setStored(null);
}

/** The form as it was left from `by`; null: none kept, start empty. */
export function newWorkspaceDraft(by: NewWorkspaceOpener): NewWorkspaceForm | null {
  const s = stored();
  return s?.opener === by ? { name: s.name, folder: s.folder, ticks: { ...s.ticks } } : null;
}

/**
 * Keeps the form of `by`'s open dialog as typed; a form with nothing typed and every default tick
 * (`untouched`), or null (the creation started), removes it.
 */
export function keepNewWorkspaceDraft(by: NewWorkspaceOpener, form: NewWorkspaceForm | null, untouched: Record<StarterId, boolean>): void {
  if (openedBy() !== by) return;
  const blank = form === null || (form.name === "" && form.folder === "" && STARTERS.every((id) => form.ticks[id] === untouched[id]));
  if (blank) {
    if (stored() !== null) setStored(null);
    return;
  }
  if (name(form.name) === undefined || folder(form.folder) === undefined) return;
  setStored({ opener: by, name: form.name, folder: form.folder, ticks: { ...form.ticks } });
}
