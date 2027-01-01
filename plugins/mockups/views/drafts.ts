// What the Mockups tab keeps of a dialog left open (views/kept.ts keeps it): New mockup or Rename or
// move, with what was typed; read back from the kept state and turned into a form again; and the
// mode a mockup was shown in. Pure: no worker.

import { KINDS, type Kind } from "../shared/format.ts";
import { moveForm, newForm, type MoveForm, type NewForm } from "./forms.ts";
import type { Mode } from "./mockupView.ts";

/** The longest text a draft keeps in a field. */
const FIELD_CHARS = 2000;

/** A dialog left open, with what was typed in it. */
export type FormDraft = { kind: "new"; name: string; dir: string; mockupKind: Kind } | { kind: "move"; id: string; name: string; dir: string };

const str = (v: unknown): v is string => typeof v === "string" && v.length <= FIELD_CHARS;

/** A draft as kept, or undefined for anything else. */
export function readFormDraft(v: unknown): FormDraft | undefined {
  const d = v as Record<string, unknown> | null;
  if (typeof d !== "object" || d === null || !str(d.name) || !str(d.dir)) return undefined;
  if (d.kind === "new" && (KINDS as readonly unknown[]).includes(d.mockupKind)) return { kind: "new", name: d.name, dir: d.dir, mockupKind: d.mockupKind as Kind };
  if (d.kind === "move" && str(d.id) && d.id !== "") return { kind: "move", id: d.id, name: d.name, dir: d.dir };
  return undefined;
}

/** The dialog open now, as a draft; null when none is. */
export function draftOf(newOpen: NewForm | null, moveOpen: MoveForm | null): FormDraft | null {
  if (moveOpen) return { kind: "move", id: moveOpen.id, name: moveOpen.name, dir: moveOpen.dir };
  if (newOpen) return { kind: "new", name: newOpen.name, dir: newOpen.dir, mockupKind: newOpen.kind };
  return null;
}

/** The form a draft opens again; Rename or move only while its mockup is listed. */
export function formOf(draft: FormDraft, mockups: readonly { id: string; name: string; dir: string }[]): { newForm?: NewForm; moveForm?: MoveForm } | null {
  if (draft.kind === "new") return { newForm: { ...newForm(draft.dir), name: draft.name, kind: draft.mockupKind } };
  const m = mockups.find((x) => x.id === draft.id);
  return m ? { moveForm: { ...moveForm(m), name: draft.name, dir: draft.dir } } : null;
}

/** A mode as kept, or undefined. */
export const readMode = (v: unknown): Mode | undefined => (v === "live" || v === "picture" || v === "source" ? v : undefined);

/** The mode a mockup of `kind` shows in: the one kept when it has it (Live only for the `ui` kind), else `fallback`. */
export function modeFor(kept: Mode | undefined, kind: Kind, fallback: Mode): Mode {
  return kept === undefined || (kept === "live" && kind !== "ui") ? fallback : kept;
}

/** A `keep` name for what is shown of the mockup `id`: at most 200 characters, none a control character. */
export function keepOf(prefix: string, id: string): string {
  const name = prefix + id;
  if (name.length <= 200 && !/\p{Cc}/u.test(name)) return name;
  let hash = 0x811c9dc5;
  for (let i = 0; i < id.length; i++) hash = Math.imul(hash ^ id.charCodeAt(i), 0x01000193);
  return `${prefix}#${(hash >>> 0).toString(36)}`;
}
