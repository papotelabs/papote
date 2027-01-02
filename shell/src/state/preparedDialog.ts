// The Start dialog's request (wiki: Prepared conversations › Screens › 2. Start dialog): which preset
// it shows, at which place, with what the place and the window gave. One dialog at a time, mounted
// once in the frame (ui/prepared/StartDialog.tsx); a new request replaces the open one. With
// `draft` it is Test start: the same dialog with real values, which never sends.

import type { PreparedPreset } from "@bindings/PreparedPreset";
import type { PresetChange } from "@bindings/PresetChange";
import { createSignal, untrack } from "solid-js";
import { isRecord } from "../api/patch";
import { keptStore } from "./kept";
import { conversationParam } from "./router";
import { secretStatus } from "./secretConversation";

export interface StartDialogRequest {
  workspace: string;
  /** The place it was started from: one of the preset's `places`. */
  place: string;
  /** The place's facts (`workspace` and `plugin` are added by the core when left out). */
  facts: Record<string, string>;
  preset: PreparedPreset;
  /** Test start: rendered in place of the stored preset; nothing is sent. */
  draft?: PresetChange;
  /** `papote.selection`: the text selected in the open tab when started; absent when none. */
  selection?: string;
  /** `papote.file`: the file open in the focused tab, relative to the workspace folder. */
  file?: string;
  /** Called once the conversation started (the New-conversation form closes). */
  onStarted?: () => void;
}

/** One opening of the dialog: `key` tells two openings of the same preset apart. */
export interface OpenStartDialog {
  key: number;
  request: StartDialogRequest;
}

const [open, setOpen] = createSignal<OpenStartDialog | null>(null);
let opened = 0;

/** The open dialog, null when none. */
export const startDialog = open;

/**
 * The open dialog as kept on this machine, so a reload opens it again (ui/prepared/StartDialog.tsx
 * finds its preset by id): a stored preset's only, never a Test start.
 */
export interface KeptStartDialog {
  workspace: string;
  place: string;
  facts: Record<string, string>;
  preset: string;
  selection?: string;
  file?: string;
}

const FACT_MAX = 20_000;
const short = (v: unknown, max = 200): v is string => typeof v === "string" && v !== "" && v.length <= max;

/** A kept dialog as stored, or undefined. */
export function readKeptStartDialog(v: unknown): KeptStartDialog | undefined {
  if (!isRecord(v)) return undefined;
  const { workspace, place, facts, preset, selection, file } = v;
  if (!short(workspace) || !short(place) || !short(preset, 400) || !isRecord(facts)) return undefined;
  const pairs = Object.entries(facts);
  if (!pairs.every(([, f]) => typeof f === "string" && f.length <= FACT_MAX)) return undefined;
  if (selection !== undefined && !(typeof selection === "string" && selection.length <= FACT_MAX)) return undefined;
  if (file !== undefined && !short(file, 4000)) return undefined;
  return {
    workspace, place, preset,
    facts: Object.fromEntries(pairs) as Record<string, string>,
    ...(selection === undefined ? {} : { selection }),
    ...(file === undefined ? {} : { file }),
  };
}

// Where a dialog is kept, by construction (wiki: secret conversations keep nothing in storage):
// - one whose facts name a conversation (a message's right-click) goes, with what is typed in it,
//   in a `conversation` store under `<conversation>/start`: pruned with the conversation, refused
//   for a secret one, and written only while that conversation is known not secret (its status
//   unknown counts as secret). It is kept only when it is the conversation on screen, which a
//   reload opens again; else it is not kept at all.
// - any other goes in a `workspace` store under its workspace's slug, pruned with the workspace,
//   unless it carries a selection while a conversation that is secret, or not known yet, is on
//   screen: then it is not kept (a selection is never dropped from a kept dialog, which would
//   render another message than the one being prepared).
// - a picked `conversation` input's value is kept only when it names a conversation known not secret.
// At start (`takeKeptStartDialog`) only the framed workspace's record, or the one of the conversation
// on screen, may open again; every other record is dropped then, so none pops up at a later start.

/** What the person typed in the open dialog: its inputs' values and the searches typed in its pickers. Never an env value. */
export interface StartDialogDraft {
  values: Record<string, string | boolean>;
  queries: Record<string, string>;
}

export function readStartDialogDraft(v: unknown): StartDialogDraft | undefined {
  if (!isRecord(v) || !isRecord(v.values) || !isRecord(v.queries)) return undefined;
  const values = Object.entries(v.values);
  const queries = Object.entries(v.queries);
  if (!values.every(([, x]) => typeof x === "boolean" || (typeof x === "string" && x.length <= FACT_MAX))) return undefined;
  if (!queries.every(([, x]) => typeof x === "string" && x.length <= 2000)) return undefined;
  return { values: Object.fromEntries(values) as Record<string, string | boolean>, queries: Object.fromEntries(queries) as Record<string, string> };
}

/** A kept dialog and what was typed in it. */
interface KeptRecord {
  dialog: KeptStartDialog;
  draft: StartDialogDraft | null;
}

function readRecord(v: unknown): KeptRecord | undefined {
  if (!isRecord(v)) return undefined;
  const dialog = readKeptStartDialog(v.dialog);
  const draft = v.draft === null ? null : readStartDialogDraft(v.draft);
  return dialog === undefined || draft === undefined ? undefined : { dialog, draft };
}

const inWorkspace = keptStore<KeptRecord | null>("dock.prepared.inWorkspace", null, readRecord, { scope: "workspace", draft: true, max: 20 });
const inConversation = keptStore<KeptRecord | null>("dock.prepared.inConversation", null, readRecord, { scope: "conversation", draft: true, max: 20 });
const startIdOf = (conversation: string) => `${conversation}/start`;

/** Known not secret: the only conversations anything is written for. */
const knownOpen = (conversation: string): boolean => secretStatus(conversation) === false;

/** Where a dialog is kept: under its workspace, under a conversation, or nowhere. */
type KeptAt = { kind: "workspace"; id: string } | { kind: "conversation"; id: string } | null;
/** Where the open dialog is kept. */
let keptAt: KeptAt = null;
/** The kept dialog taken at start, until it is reopened or forgotten. */
let taken: KeptAt = null;

/** The conversation a dialog's facts name, if any. */
function conversationFact(facts: Readonly<Record<string, string>>): string | undefined {
  return Object.hasOwn(facts, "conversation") ? facts.conversation : undefined;
}

/** Where a request may be kept (see above); null: nowhere. */
export function keptAtOf(request: Pick<StartDialogRequest, "workspace" | "draft" | "preset" | "facts" | "selection">, onScreen: string | null): KeptAt {
  if (request.draft !== undefined || request.preset.id === "") return null;
  const conversation = conversationFact(request.facts);
  if (conversation !== undefined) return conversation === onScreen && knownOpen(conversation) ? { kind: "conversation", id: conversation } : null;
  if (request.selection !== undefined && onScreen !== null && !knownOpen(onScreen)) return null;
  return { kind: "workspace", id: request.workspace };
}

/** `draft` without a picked conversation that is not known open: an id of a secret one is never written. */
function writableDraft(draft: StartDialogDraft, request: StartDialogRequest): StartDialogDraft {
  const inputs = request.draft?.inputs ?? request.preset.inputs;
  const values: Record<string, string | boolean> = {};
  for (const [name, value] of Object.entries(draft.values)) {
    const picksConversation = inputs.some((i) => i.name === name && i.type === "conversation");
    if (!picksConversation || value === "" || (typeof value === "string" && knownOpen(value))) values[name] = value;
  }
  return { values, queries: { ...draft.queries } };
}

function recordAt(at: KeptAt): KeptRecord | null {
  if (at === null) return null;
  return at.kind === "workspace" ? inWorkspace.get(at.id) : inConversation.get(startIdOf(at.id));
}

function writeKept(at: KeptAt, record: KeptRecord): void {
  if (at?.kind === "workspace") inWorkspace.set(at.id, record);
  else if (at?.kind === "conversation" && knownOpen(at.id)) inConversation.set(startIdOf(at.id), record);
}

function forgetAt(at: KeptAt): void {
  if (at?.kind === "conversation") inConversation.forget(startIdOf(at.id));
  else if (at?.kind === "workspace") inWorkspace.forget(at.id);
}

/**
 * At start: the kept dialog that may open again, the framed workspace's (`framed`), else the one of
 * the conversation on screen (`onScreen`) when it is of the framed workspace or none is framed;
 * every other kept dialog is dropped. Null when none.
 */
export function takeKeptStartDialog(framed: string | null, onScreen: string | null): KeptStartDialog | null {
  const own = framed === null ? null : inWorkspace.get(framed);
  const fromConversation = own === null && onScreen !== null ? inConversation.get(startIdOf(onScreen)) : null;
  const fits = fromConversation !== null && (framed === null || fromConversation.dialog.workspace === framed);
  taken = own !== null && framed !== null ? { kind: "workspace", id: framed } : fits && onScreen !== null ? { kind: "conversation", id: onScreen } : null;
  const keep = taken;
  inWorkspace.prune((id) => keep?.kind === "workspace" && id === keep.id);
  inConversation.prune((id) => keep?.kind === "conversation" && id === startIdOf(keep.id));
  return recordAt(taken)?.dialog ?? null;
}

/** The dialog taken at start, while it is still kept; null once reopened elsewhere, forgotten or closed. */
export function keptStartDialog(): KeptStartDialog | null {
  return recordAt(taken)?.dialog ?? null;
}

/** The kept draft of the open dialog, when it was opened again from the kept one; else null. */
export function keptStartDraft(key: number): StartDialogDraft | null {
  return restoredKey === key ? recordAt(keptAt)?.draft ?? null : null;
}

/** The open dialog as kept, from its request. */
function keptOf(request: StartDialogRequest): KeptStartDialog {
  return {
    workspace: request.workspace,
    place: request.place,
    facts: { ...request.facts },
    preset: request.preset.id,
    ...(request.selection === undefined ? {} : { selection: request.selection }),
    ...(request.file === undefined ? {} : { file: request.file }),
  };
}

/** Keeps what was typed in the open dialog `key`, where that dialog is kept. */
export function keepStartDraft(key: number, draft: StartDialogDraft): void {
  const now = open();
  if (now === null || now.key !== key) return;
  writeKept(keptAt, { dialog: keptOf(now.request), draft: writableDraft(draft, now.request) });
}

let restoredKey: number | null = null;

/** Opens the Start dialog (Settings' Test start passes `draft`); a dialog already open is replaced. */
export function openStartDialog(request: StartDialogRequest): void {
  opened += 1;
  restoredKey = null;
  setOpen({ key: opened, request: { ...request, facts: { ...request.facts } } });
  forgetAt(keptAt);
  forgetAt(taken);
  taken = null;
  keptAt = keptAtOf(request, untrack(conversationParam));
  writeKept(keptAt, { dialog: keptOf(request), draft: null });
}

/** Opens again the dialog taken at start, with `preset` found by its id, and what was typed in it. */
export function reopenStartDialog(kept: KeptStartDialog, preset: PreparedPreset): void {
  opened += 1;
  restoredKey = opened;
  keptAt = taken;
  taken = null;
  setOpen({
    key: opened,
    request: {
      workspace: kept.workspace,
      place: kept.place,
      facts: { ...kept.facts },
      preset,
      ...(kept.selection === undefined ? {} : { selection: kept.selection }),
      ...(kept.file === undefined ? {} : { file: kept.file }),
    },
  });
}

/** Forgets the kept dialog and its draft: the open one's, and the one taken at start (its preset is gone, or it was closed). */
export function forgetKeptStartDialog(): void {
  forgetAt(keptAt);
  forgetAt(taken);
  keptAt = null;
  taken = null;
}

/** "Edit this prepared conversation": the preset Settings › Prepared conversations is asked to open. */
export interface PresetEditRequest {
  workspace: string;
  preset: string;
}

const [editRequest, setEditRequest] = createSignal<PresetEditRequest | null>(null);

/** The preset the Start dialog asked Settings to open, until Settings takes it. */
export const presetEditRequest = editRequest;

/** Asks Settings › Prepared conversations of `workspace` to open `preset`'s editor (the caller navigates there). */
export function requestPresetEdit(workspace: string, preset: string): void {
  setEditRequest({ workspace, preset });
}

/** The preset to open in `workspace`'s Settings page, once: the request is dropped as it is taken. */
export function takePresetEdit(workspace: string): string | null {
  const r = editRequest();
  if (r === null || r.workspace !== workspace) return null;
  setEditRequest(null);
  return r.preset;
}

/** Closes it, when `key` is still the one open (a late close of a replaced dialog does nothing). */
export function closeStartDialog(key?: number): void {
  const now = open();
  if (now === null || (key !== undefined && now.key !== key)) return;
  setOpen(null);
  restoredKey = null;
  forgetKeptStartDialog();
}
