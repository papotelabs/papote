// Keeping a document in step with the disk and with other writers (wiki: Code editor widget,
// "Changes on disk: rebase" and "Inline proposals"; Files decisions 2, 3 and 13): the commands
// `rebase`, `merge.undo`, `conflict.keepMine`, `conflict.takeTheirs`, `apply`, `proposal.show`
// and `proposal.clear`, and Accept / Reject of a proposal. A save that finds the disk changed
// comes here too: the disk's changes are merged as a `rebase` would, and the save runs again.

import { isolateHistory } from "@codemirror/commands";
import { ChangeSet, Text } from "@codemirror/state";
import type { EditorChangesResult, TextChange } from "@papote/plugin";
import { isRecord } from "../api/patch";
import type { EditorDocument } from "./document";
import { changedLinesAfter, changeSetOf, diffChanges, planRebase, touchedLines, spansMeet } from "./merge";
import { dropProposal, firstChange, freshProposal, proposalsOf, showProposal, staleProposal } from "./proposals";
import { BadAnswer, CUT_LINE, errorOf, loadDocument, readWhole, saveDocument } from "./session";

/** Per document: a rebase running, and whether another was asked meanwhile. */
const running = new WeakMap<EditorDocument, { again: boolean }>();
/** Documents whose rebase was asked during a save: it runs when the save ends. */
const afterSave = new WeakSet<EditorDocument>();

const textOf = (s: string) => Text.of(s.split("\n"));

/** Saves, merging the disk's changes first when the save finds the disk changed (then saves once more). */
export async function saveSynced(doc: EditorDocument): Promise<void> {
  await saveDocument(doc, (theirs) => rebaseDocument(doc, { resave: true, theirs }));
  if (afterSave.delete(doc)) await rebaseDocument(doc);
}

/**
 * The command `rebase`: asks `<source>.changes { path, base }` and brings the disk in (see the
 * contract's `rebase`). One at a time per document; one asked meanwhile runs after it, and one
 * asked during a save runs after the save.
 */
export async function rebaseDocument(doc: EditorDocument, opts: { resave?: boolean; theirs?: string } = {}): Promise<void> {
  const phase = doc.info.phase.kind;
  if (phase === "loading") return; // It is reading the disk as it is now.
  // A cut text too is opened again: `changes` are offsets in the file's text, not in the buffer's.
  if (phase !== "ready" || doc.info.mode === "window" || holdsCut(doc)) {
    await loadDocument(doc);
    return;
  }
  const busy = running.get(doc);
  if (busy) {
    busy.again = true;
    return;
  }
  if (doc.isSaving) {
    afterSave.add(doc);
    return;
  }
  const run = { again: false };
  running.set(doc, run);
  try {
    const merged = await rebaseOnce(doc, opts.theirs, run);
    if (merged && opts.resave === true && doc.info.dirty) await saveDocument(doc);
  } catch (error) {
    doc.emit?.("error", errorOf(error));
  } finally {
    running.delete(doc);
  }
  if (run.again) await rebaseDocument(doc);
}

/** The disk changed past what a change set can say: reads it whole, unless the buffer has edits to keep. */
async function reloadWhole(doc: EditorDocument, base: string, version: string, run: { again: boolean }): Promise<boolean> {
  if (doc.info.dirty) {
    doc.emit?.("conflict", { theirs: version });
    return false;
  }
  const generation = doc.generation;
  // Null: the file now has a line `.read` cuts, so there is no whole text to put in the buffer.
  const whole = await readWhole(doc).catch((error: unknown) => {
    if (errorOf(error).code !== CUT_LINE) throw error;
    return null;
  });
  // The read takes several calls on a large file: what changed meanwhile decides again.
  if (movedSince(doc, base, generation)) {
    run.again = true;
    return false;
  }
  if (dirtyNow(doc)) {
    // Typed during the read: the buffer is no longer a copy of the disk to replace.
    doc.emit?.("conflict", { theirs: whole?.version ?? version });
    return false;
  }
  if (!whole) {
    // Opened again, as a first open would: it shows read-only, and `ready` says why.
    await loadDocument(doc);
    return false;
  }
  doc.rebaseOnto(whole.version, textOf(whole.text), "theirs", false);
  return true;
}

/** One rebase; answers whether the buffer took the disk's changes without a conflict. */
async function rebaseOnce(doc: EditorDocument, theirs: string | undefined, run: { again: boolean }): Promise<boolean> {
  const base = doc.base;
  if (base === null) return false;
  const answer = readChanges(await doc.call(`${doc.source}.changes`, { path: doc.path, base }));
  if (doc.base !== base || doc.isSaving) {
    run.again = true; // Moved meanwhile: ask again against the new base.
    return false;
  }
  if (answer.version === base) {
    // The backend sees no change: a save conflict against the same version is a real conflict.
    if (theirs !== undefined && theirs !== base) doc.emit?.("conflict", { theirs });
    return false;
  }
  if ("reload" in answer) return reloadWhole(doc, base, answer.version, run);
  const disk = changeSetOf(answer.changes, doc.baseText.length);
  if (!disk) throw new BadAnswer("changes did not fit the base text.");
  if (!doc.info.dirty && doc.mine.empty) {
    doc.diskChanged(answer.version, disk, disk, doc.mine.map(disk, true), false);
    return true;
  }
  if (!doc.info.dirty) {
    doc.rebaseOnto(answer.version, textOf(disk.apply(doc.baseText).toString()), "theirs", false);
    return true;
  }
  const plan = planRebase(doc.baseText, doc.mine, disk);
  if (plan.kind === "conflict") {
    doc.emit?.("conflict", { theirs: answer.version });
    return false;
  }
  const applied = doc.diskChanged(answer.version, disk, plan.onBuffer, plan.mine, true);
  const after = doc.state?.doc ?? Text.empty;
  const { count, lines } = changedLinesAfter(applied, after);
  doc.emit?.("merged", { version: answer.version, changes: count, lines, rev: doc.rev });
  return true;
}

/** Whether the document moved on since a rebase read it at `base`: saved, merged, saving or loaded again. Read after an await. */
function movedSince(doc: EditorDocument, base: string, generation: number): boolean {
  return doc.base !== base || doc.isSaving || doc.generation !== generation;
}

/** Whether the buffer differs from its base now (typed while the disk was read). Read after an await. */
const dirtyNow = (doc: EditorDocument): boolean => doc.info.dirty;

/** Whether the buffer holds a text with a cut line (read-only, never dirty): nothing made against the file's text fits it. */
const holdsCut = (doc: EditorDocument): boolean => doc.info.readOnlyReason === CUT_LINE;

/**
 * `conflict.keepMine` / `conflict.takeTheirs`: the disk as it is now becomes the base. Nothing for
 * a window or a cut text, which have no edits to settle. When the disk's file now has a line
 * `.read` cuts ({@link readWhole} fails with `long-line`): see {@link resolveOverCut}.
 */
export async function resolveConflict(doc: EditorDocument, choice: "mine" | "theirs"): Promise<void> {
  if (doc.info.phase.kind !== "ready" || doc.info.mode === "window" || holdsCut(doc)) return;
  try {
    const whole = await readWhole(doc);
    doc.rebaseOnto(whole.version, textOf(whole.text), choice === "mine" ? "mine" : "theirs");
    doc.emit?.("resolved", { choice, version: whole.version, rev: doc.rev });
  } catch (error) {
    const failure = errorOf(error);
    if (failure.code === CUT_LINE) await resolveOverCut(doc, choice);
    else doc.emit?.("error", failure);
  }
}

/**
 * A conflict settled when the disk's text cannot be read whole. Keep mine is refused, the buffer
 * and its base as they were: the edits would be offsets in a text that is not the file's. Take
 * theirs opens the file again, read-only (the person's edits go, as they chose; no undo step).
 */
async function resolveOverCut(doc: EditorDocument, choice: "mine" | "theirs"): Promise<void> {
  if (choice === "mine") {
    const message = "The file on disk now has a line too long for the editor to hold whole, so these edits cannot be kept over it: copy them elsewhere, then take the disk's text.";
    doc.emit?.("error", { code: CUT_LINE, message });
    return;
  }
  await loadDocument(doc);
  const version = doc.base;
  if (doc.info.phase.kind === "ready" && version !== null) doc.emit?.("resolved", { choice, version, rev: doc.rev });
}

/** `merge.undo`: takes the last merge out; nothing when there is none (or it was saved over). */
export function undoMerge(doc: EditorDocument): void {
  doc.undoMerge();
}

/** Why an edit from outside cannot go in: `read-only`, or `changed` (another base). */
function refusal(doc: EditorDocument, base: string): { code: string; message: string } | null {
  if (doc.info.readOnly || doc.info.mode === "window" || !doc.state) return { code: "read-only", message: "The document is read-only." };
  if (doc.base !== base) return { code: "changed", message: `The edit was made against ${base}; the buffer's base is ${doc.base ?? "none"}.` };
  return null;
}

/** `apply { base, changes, label }`: one undo step, mapped over the edits since `base`. */
export function applyEdit(doc: EditorDocument, args: Record<string, unknown>): void {
  const base = typeof args.base === "string" ? args.base : "";
  const changes = changesArg(args.changes);
  const refused = refusal(doc, base);
  if (refused) {
    doc.emit?.("error", refused);
    return;
  }
  const set = changes ? changeSetOf(changes, doc.baseText.length) : null;
  if (!set) {
    doc.emit?.("error", { code: "bad-changes", message: "apply's changes do not fit the base text." });
    return;
  }
  doc.apply({ changes: set.map(doc.mine), userEvent: "input.apply", annotations: [isolateHistory.of("full")] });
}

/** `proposal.show { id, base, changes, label }`: drawn live, or stale when it cannot be mapped. */
export function showProposalOf(doc: EditorDocument, args: Record<string, unknown>): boolean {
  const id = typeof args.id === "string" ? args.id : "";
  const changes = changesArg(args.changes);
  if (id === "" || !changes) return false;
  const label = typeof args.label === "string" ? args.label : "";
  const refused = refusal(doc, typeof args.base === "string" ? args.base : "");
  const state = doc.state;
  if (!state || refused?.code === "read-only") {
    doc.emit?.("error", refused ?? { code: "read-only", message: "The document is read-only." });
    return true;
  }
  const set = refused ? null : changeSetOf(changes, doc.baseText.length);
  // What differs from the base now (a line typed on and put back as it was does not count); a
  // clean buffer is the base, and the whole-file diff on the UI thread is skipped.
  let mine: ChangeSet | null = null;
  if (set) mine = doc.info.dirty ? diffChanges(doc.baseText, state.doc) : ChangeSet.empty(doc.baseText.length);
  // Its lines edited since the base: it cannot be applied as the agent meant it.
  const live = set && mine && !spansMeet(touchedLines(set, doc.baseText), touchedLines(mine, doc.baseText)) ? set.map(mine) : null;
  const staleAt = () => (set && mine ? mine.mapPos(firstChange(set)) : (changes[0]?.from ?? 0));
  const proposal = live ? freshProposal(id, label, live, state.doc) : staleProposal(id, label, staleAt(), state.doc);
  doc.apply({ effects: showProposal.of(proposal) });
  if (!live) doc.emit?.("proposal", { id, outcome: "stale" });
  return true;
}

/** `proposal.clear { id }`: removed, no event. */
export function clearProposal(doc: EditorDocument, args: Record<string, unknown>): boolean {
  if (typeof args.id !== "string") return false;
  doc.apply({ effects: dropProposal.of(args.id) });
  return true;
}

/**
 * The person settles a proposal: `accept` applies it (one undo step; the file stays unsaved),
 * `reject` drops it, `dismiss` drops a stale one (its `stale` was sent already).
 */
export function settleProposal(doc: EditorDocument, id: string, action: "accept" | "reject" | "dismiss"): void {
  const p = doc.state ? proposalsOf(doc.state).find((x) => x.id === id) : undefined;
  if (!p) return;
  if (action === "accept" && p.changes && !doc.info.readOnly) {
    doc.apply({ changes: p.changes, effects: dropProposal.of(id), userEvent: "input.proposal", annotations: [isolateHistory.of("full")] });
    doc.emit?.("proposal", { id, outcome: "accepted" });
    return;
  }
  doc.apply({ effects: dropProposal.of(id) });
  if (action !== "dismiss" && p.changes) doc.emit?.("proposal", { id, outcome: "rejected" });
}

function changesArg(value: unknown): TextChange[] | null {
  if (!Array.isArray(value)) return null;
  const out: TextChange[] = [];
  for (const c of value) {
    if (!isRecord(c) || !isCount(c.from) || !isCount(c.to) || typeof c.insert !== "string") return null;
    out.push({ from: c.from, to: c.to, insert: c.insert });
  }
  return out;
}

const isCount = (v: unknown): v is number => typeof v === "number" && Number.isInteger(v) && v >= 0;

function readChanges(value: unknown): EditorChangesResult {
  if (!isRecord(value) || typeof value.version !== "string") throw new BadAnswer("changes answered no version.");
  if (value.reload === true) return { version: value.version, reload: true };
  const changes = changesArg(value.changes);
  if (!changes) throw new BadAnswer("changes answered neither changes nor reload.");
  return { version: value.version, changes };
}
