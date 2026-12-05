// Inline proposals (wiki: Code editor widget, "Inline proposals", decision 13): an agent's edit held
// in the buffer, not applied, until the person accepts or rejects it. Kept in the document's own
// state (a field), so they outlive the widget's node as the buffer does, and mapped through every
// edit: an edit on one of a proposal's lines makes it stale ("Out of date"). The drawing is
// proposalView.ts's.

import { StateEffect, StateField, type ChangeSet, type EditorState, type Text } from "@codemirror/state";

export interface Proposal {
  id: string;
  /** Its heading: "Edit by Assistant". */
  label: string;
  /** Against the buffer as it is now; null once stale. */
  changes: ChangeSet | null;
  /** Where it is drawn: the start of its first changed line. */
  at: number;
}

/** Adds a proposal, or replaces the one of the same id in its place. */
export const showProposal = StateEffect.define<Proposal>();
/** Removes the proposal of that id. */
export const dropProposal = StateEffect.define<string>();

/** The start of the line of `pos` in `doc`. */
function lineStart(doc: Text, pos: number): number {
  return doc.lineAt(Math.max(0, Math.min(pos, doc.length))).from;
}

/** The first changed position of a set, or 0. */
export function firstChange(set: ChangeSet): number {
  let first = -1;
  set.iterChangedRanges((fromA) => { if (first < 0) first = fromA; });
  return Math.max(0, first);
}

/** A proposal made against the buffer now. */
export function freshProposal(id: string, label: string, changes: ChangeSet, doc: Text): Proposal {
  return { id, label, changes, at: lineStart(doc, firstChange(changes)) };
}

/** A proposal already out of date when shown (its base is not the buffer's, or its lines were edited). */
export function staleProposal(id: string, label: string, pos: number, doc: Text): Proposal {
  return { id, label, changes: null, at: lineStart(doc, pos) };
}

/** Whether `edit` (from `doc`) touches a line `p` changes: then `p` cannot be mapped faithfully. */
function touchesLines(p: ChangeSet, edit: ChangeSet, doc: Text): boolean {
  let touched = false;
  p.iterChangedRanges((fromA, toA) => {
    if (touched) return;
    const from = doc.lineAt(fromA).from;
    const to = doc.lineAt(toA).to;
    if (edit.touchesRange(from, to) !== false) touched = true;
  });
  return touched;
}

/** `p` after `edit` (from `doc`): mapped, or stale when the edit touched its lines. */
export function mapProposal(p: Proposal, edit: ChangeSet, doc: Text): Proposal {
  const at = edit.mapPos(p.at, -1);
  if (p.changes === null) return { ...p, at };
  if (touchesLines(p.changes, edit, doc)) return { ...p, changes: null, at };
  return { ...p, changes: p.changes.map(edit), at };
}

export const proposalField = StateField.define<readonly Proposal[]>({
  create: () => [],
  update(list, tr) {
    let next = tr.docChanged ? list.map((p) => mapProposal(p, tr.changes, tr.startState.doc)) : list;
    for (const e of tr.effects) {
      if (e.is(dropProposal)) next = next.filter((p) => p.id !== e.value);
      else if (e.is(showProposal)) {
        const i = next.findIndex((p) => p.id === e.value.id);
        next = i < 0 ? [...next, e.value] : next.map((p, k) => (k === i ? e.value : p));
      }
    }
    return next;
  },
});

/** The proposals of a state (none in a state without the field: window mode). */
export function proposalsOf(state: EditorState): readonly Proposal[] {
  return state.field(proposalField, false) ?? [];
}

/** The ids that went stale between two lists (were live in `before`, are stale in `after`). */
export function newlyStale(before: readonly Proposal[], after: readonly Proposal[]): string[] {
  if (before === after) return [];
  const live = new Set(before.filter((p) => p.changes !== null).map((p) => p.id));
  return after.filter((p) => p.changes === null && live.has(p.id)).map((p) => p.id);
}

/**
 * The proposal the cursor is on (its changed lines, or the line it is drawn at), for the keys;
 * the first such, or null.
 */
export function proposalAt(state: EditorState, pos: number): Proposal | null {
  const line = state.doc.lineAt(pos).number;
  for (const p of proposalsOf(state)) {
    if (state.doc.lineAt(p.at).number === line || changesLine(p, state, line)) return p;
  }
  return null;
}

/** Whether a proposal changes line `line` of the state's text. */
function changesLine(p: Proposal, state: EditorState, line: number): boolean {
  let on = false;
  p.changes?.iterChangedRanges((fromA, toA) => {
    if (line >= state.doc.lineAt(fromA).number && line <= state.doc.lineAt(toA).number) on = true;
  });
  return on;
}
