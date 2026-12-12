// Copy and paste in a terminal, wired (wiki: Terminal widget, "Input" and "Selection and copy"):
// Ctrl Shift C, the browser's copy and paste events on the terminal, `copyOnSelect`, the question
// before a multi-line paste outside bracketed paste, and the note when a paste is refused. The
// rules are clipboard.ts's. `copy`, `paste` and `pasteFromClipboard` are what the right-click menu
// calls; there is deliberately no view command for them (the wiki's "Commands").

import { createSignal, onCleanup } from "solid-js";
import { pastePlan, selectionText, type SelectionLine, type SelectionRange } from "./clipboard";
import { t } from "./strings";

/** The part of xterm's `Terminal` copy and paste use. */
export interface ClipboardTerm {
  hasSelection(): boolean;
  getSelectionPosition(): SelectionRange | undefined;
  readonly buffer: { readonly active: { getLine(y: number): SelectionLine | undefined } };
  readonly modes: { readonly bracketedPasteMode: boolean };
}

/** The browser's clipboard, as far as text goes (absent where the page may not reach it). */
export interface TextClipboard {
  writeText(text: string): Promise<void>;
  readText(): Promise<string>;
}

export interface ClipboardDeps {
  term: () => ClipboardTerm | null;
  /** Whether a paste reaches the program now (this widget holds a live session). */
  canInput: () => boolean;
  input: (bytes: Uint8Array) => void;
  say: (text: string) => void;
  emit: (name: string, payload: unknown) => void;
  warnMultilinePaste: () => boolean;
  copyOnSelect: () => boolean;
  clipboard?: () => TextClipboard | undefined;
  /** How long the refusal note stays. */
  noteMs?: number;
}

/** A multi-line paste waiting for the person's answer. */
export interface PasteQuestion {
  lines: number;
  preview: string[];
  data: Uint8Array;
}

const NOTE_MS = 8000;

const browserClipboard = (): TextClipboard | undefined =>
  typeof navigator === "undefined" ? undefined : navigator.clipboard;

/** The selection's text, cleaned; "" when nothing is selected. */
export function copiedText(term: ClipboardTerm | null): string {
  const range = term?.hasSelection() ? term.getSelectionPosition() : undefined;
  if (!term || !range) return "";
  const buffer = term.buffer.active;
  return selectionText((y) => buffer.getLine(y), range);
}

export function createTerminalClipboard(deps: ClipboardDeps) {
  const clipboard = deps.clipboard ?? browserClipboard;
  const [question, setQuestion] = createSignal<PasteQuestion | null>(null);
  const [note, setNote] = createSignal<string | null>(null);
  let noteTimer: ReturnType<typeof setTimeout> | null = null;
  const clearNote = () => {
    if (noteTimer !== null) clearTimeout(noteTimer);
    noteTimer = null;
    setNote(null);
  };
  /** A short line in the widget, said by its polite region too. */
  const showNote = (text: string) => {
    clearNote();
    setNote(text);
    deps.say(text);
    noteTimer = setTimeout(clearNote, deps.noteMs ?? NOTE_MS);
  };
  onCleanup(clearNote);

  /** Copies the selection; false when there was none or the clipboard refused. */
  const copy = async (): Promise<boolean> => {
    const text = copiedText(deps.term());
    const board = clipboard();
    if (text === "") return false;
    try {
      if (!board) throw new Error("no clipboard");
      await board.writeText(text);
    } catch {
      deps.say(t("term.copyFailed"));
      return false;
    }
    deps.say(t("term.copied"));
    return true;
  };

  /** Pastes `text` under the rules: refused over 1 MiB, asked about when multi-line and unbracketed. */
  const paste = (text: string): void => {
    const term = deps.term();
    if (!term || !deps.canInput()) return;
    const plan = pastePlan(text, { bracketed: term.modes.bracketedPasteMode, warn: deps.warnMultilinePaste() });
    if (plan.kind === "empty") return;
    if (plan.kind === "refuse") {
      const message = t("term.paste.tooLarge");
      showNote(message);
      deps.emit("error", { code: "too-large", message });
      return;
    }
    clearNote();
    if (plan.kind === "ask") setQuestion({ lines: plan.lines, preview: plan.preview, data: plan.data });
    else deps.input(plan.data);
  };

  /** Reads the clipboard and pastes it (the menu's Paste; keys use the paste event instead). */
  const pasteFromClipboard = async (): Promise<void> => {
    let text: string;
    try {
      const board = clipboard();
      if (!board) throw new Error("no clipboard");
      text = await board.readText();
    } catch {
      showNote(t("term.paste.readFailed"));
      return;
    }
    paste(text);
  };

  /** The person's answer to the multi-line question. */
  const answer = (send: boolean) => {
    const asked = question();
    setQuestion(null);
    if (send && asked && deps.canInput()) deps.input(asked.data);
  };

  /**
   * Listens on the box xterm draws in, before xterm's own textarea: a paste (Ctrl Shift V, Cmd V,
   * the browser's menu) and a copy go through the rules here, never xterm's; a pointer released on
   * a selection copies it when `copyOnSelect`.
   */
  const bind = (host: HTMLElement): (() => void) => {
    const onPaste = (e: ClipboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      paste(e.clipboardData?.getData("text/plain") ?? "");
    };
    const onCopy = (e: ClipboardEvent) => {
      const text = copiedText(deps.term());
      if (text === "" || !e.clipboardData) return;
      e.preventDefault();
      e.stopPropagation();
      e.clipboardData.setData("text/plain", text);
      deps.say(t("term.copied"));
    };
    // A drag that started here may end anywhere: the release is heard on the window, then read
    // after xterm's own handling has settled the selection.
    const onPointerUp = () => {
      setTimeout(() => { if (copiedText(deps.term()) !== "") void copy(); }, 0);
    };
    const onPointerDown = (e: PointerEvent) => {
      if (e.button === 0 && deps.copyOnSelect()) window.addEventListener("pointerup", onPointerUp, { once: true });
    };
    host.addEventListener("paste", onPaste, true);
    host.addEventListener("copy", onCopy, true);
    host.addEventListener("pointerdown", onPointerDown);
    return () => {
      host.removeEventListener("paste", onPaste, true);
      host.removeEventListener("copy", onCopy, true);
      host.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("pointerup", onPointerUp);
    };
  };

  return { copy, paste, pasteFromClipboard, question, answer, note, bind };
}

export type TerminalClipboard = ReturnType<typeof createTerminalClipboard>;
