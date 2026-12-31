// The Start dialog's request (wiki: Prepared conversations › Screens › 2. Start dialog): which preset
// it shows, at which place, with what the place and the window gave. One dialog at a time, mounted
// once in the frame (ui/prepared/StartDialog.tsx); a new request replaces the open one. With
// `draft` it is Test start: the same dialog with real values, which never sends.

import type { PreparedPreset } from "@bindings/PreparedPreset";
import type { PresetChange } from "@bindings/PresetChange";
import { createSignal } from "solid-js";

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

/** Opens the Start dialog (Settings' Test start passes `draft`); a dialog already open is replaced. */
export function openStartDialog(request: StartDialogRequest): void {
  opened += 1;
  setOpen({ key: opened, request: { ...request, facts: { ...request.facts } } });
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
}
