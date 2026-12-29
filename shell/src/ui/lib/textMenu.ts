// The shell's default right-click menus for text (contextMenu.ts says when each opens): editable
// text (a field, a text area, a contenteditable root), selected text that is
// not editable, and links. The editor brings its own `EditOps` (editor/editMenu.ts) and uses
// `editEntries` too, so every text menu reads alike.
//
// Every paste is plain text: the shell keeps no HTML sink, so "Paste as plain text" would say
// the same as Paste and is left out.

import { asOwnEdit, dispatchOwn } from "../../api/trustedInput";
import { keyLabel, onMac } from "../../plugins/keys";
import { toasts } from "../../state/toasts";
import { SEPARATOR, type MenuEntry } from "./contextMenu";
import { mt, type MenuStringKey } from "./menuStrings";

/** What decides which edit items are greyed. */
export interface EditFacts {
  readOnly: boolean;
  hasSelection: boolean;
  /** A password: nothing is copied out of it. */
  secret: boolean;
  empty: boolean;
  /** When the field knows its history (the editor); unknown counts as possible. */
  canUndo?: boolean;
  canRedo?: boolean;
}

export interface EditOps {
  undo: () => void;
  redo: () => void;
  cut: () => void;
  copy: () => void;
  paste: () => void;
  selectAll: () => void;
}

/** Undo, Redo | Cut, Copy, Paste | Select all, greyed where they do not apply. */
export function editEntries(f: EditFacts, ops: EditOps, mac = onMac()): MenuEntry[] {
  return [
    { id: "edit.undo", label: mt("edit.undo"), keys: keyLabel("Mod+Z", mac), disabled: f.readOnly || f.canUndo === false, run: ops.undo },
    { id: "edit.redo", label: mt("edit.redo"), keys: keyLabel(mac ? "Mod+Shift+Z" : "Mod+Y", mac), disabled: f.readOnly || f.canRedo === false, run: ops.redo },
    SEPARATOR,
    { id: "edit.cut", label: mt("edit.cut"), keys: keyLabel("Mod+X", mac), disabled: f.readOnly || !f.hasSelection || f.secret, run: ops.cut },
    { id: "edit.copy", label: mt("edit.copy"), keys: keyLabel("Mod+C", mac), disabled: !f.hasSelection || f.secret, run: ops.copy },
    { id: "edit.paste", label: mt("edit.paste"), keys: keyLabel("Mod+V", mac), disabled: f.readOnly, run: ops.paste },
    SEPARATOR,
    { id: "edit.selectAll", label: mt("edit.selectAll"), keys: keyLabel("Mod+A", mac), disabled: f.empty, run: ops.selectAll },
  ];
}

/** Copy (and Select all, when there is a scope to select) for selected text that is not editable. */
export function selectionEntries(text: string, scope: Element | null, mac = onMac()): MenuEntry[] {
  const entries: MenuEntry[] = [{ id: "text.copy", label: mt("edit.copy"), keys: keyLabel("Mod+C", mac), run: () => { void copyText(text); } }];
  if (scope) entries.push({ id: "text.selectAll", label: mt("edit.selectAll"), keys: keyLabel("Mod+A", mac), run: () => { selectContents(scope); } });
  return entries;
}

/** Open link, Copy link: the link as written (`file:src/main.rs#3`, a `[[Page]]`'s target), else its address. */
export function linkEntries(a: HTMLElement): MenuEntry[] {
  const link = a.dataset.link ?? a.getAttribute("href") ?? "";
  return [
    { id: "link.open", label: mt("link.open"), run: () => { a.click(); } },
    { id: "link.copy", label: mt("link.copy"), disabled: link === "", run: () => { void copyText(link); } },
  ];
}

const owner = {};
function failed(key: MenuStringKey, error: unknown): void {
  const reason = error instanceof Error ? error.message : String(error);
  toasts.pushView(owner, "clipboard", mt("error.from"), { text: mt(key, { reason }), tone: "danger", cause: reason }, null);
}

/** Puts `text` on the clipboard; a refusal is said in a toast. */
export function copyText(text: string): Promise<boolean> {
  return navigator.clipboard.writeText(text).then(
    () => true,
    (error: unknown) => { failed("error.copy", error); return false; },
  );
}

/** The clipboard's text, or null (said in a toast) when it cannot be read. */
export function readClipboard(): Promise<string | null> {
  return navigator.clipboard.readText().then(
    (t) => t,
    (error: unknown) => { failed("error.paste", error); return null; },
  );
}

function selectContents(el: Element): void {
  const sel = window.getSelection();
  if (!sel) return;
  const range = document.createRange();
  range.selectNodeContents(el);
  sel.removeAllRanges();
  sel.addRange(range);
}

/** Input types that hold text the person types (not a checkbox, a colour or a date). */
const TEXT_TYPES = new Set(["text", "search", "url", "tel", "email", "password", "number", ""]);

export type TextField = HTMLInputElement | HTMLTextAreaElement;

export function isTextField(el: Element): el is TextField {
  if (el instanceof HTMLTextAreaElement) return true;
  return el instanceof HTMLInputElement && TEXT_TYPES.has(el.type);
}

/** The outermost element of a contenteditable region, if `el` is it. */
export function isEditableRoot(el: Element): el is HTMLElement {
  return el instanceof HTMLElement && el.isContentEditable && !(el.parentElement?.isContentEditable ?? false);
}

/**
 * Runs a built-in editing command on what has focus; false when the WebView refused it. The person
 * chose it in the shell's menu: the `input` it makes counts as their press where presses are
 * guarded (api/trustedInput.ts).
 */
function exec(command: string, value?: string): boolean {
  const field = document.activeElement ?? document.body;
  // Deprecated but the only way to edit a field and keep its own undo history.
  // eslint-disable-next-line @typescript-eslint/no-deprecated
  return asOwnEdit(field, () => document.execCommand(command, false, value));
}

/** Inserts `text` over a field's selection, as typing would (its undo, its `input` event). */
function insertInto(el: TextField, text: string, start: number, end: number): void {
  if (exec("insertText", text)) return;
  el.setRangeText(text, start, end, "end");
  dispatchOwn(el, new InputEvent("input", { bubbles: true, inputType: "insertFromPaste", data: text }));
}

/** The edit menu of a text field, its selection taken as it was when the menu opened. */
export function fieldMenu(el: TextField): MenuEntry[] {
  const start = el.selectionStart;
  const end = el.selectionEnd;
  const ranged = start !== null && end !== null;
  const back = () => {
    el.focus();
    if (ranged) el.setSelectionRange(start, end);
  };
  const selected = () => (ranged ? el.value.slice(start, end) : "");
  const facts: EditFacts = {
    readOnly: el.readOnly || el.disabled,
    hasSelection: ranged && start !== end,
    secret: el instanceof HTMLInputElement && el.type === "password",
    empty: el.value === "",
  };
  return editEntries(facts, {
    undo: () => { back(); exec("undo"); },
    redo: () => { back(); exec("redo"); },
    copy: () => { void copyText(selected()); back(); },
    cut: () => {
      void copyText(selected()).then((ok) => {
        if (!ok || !ranged) return;
        back();
        insertInto(el, "", start, end);
      });
    },
    paste: () => {
      void readClipboard().then((text) => {
        if (text === null) return;
        back();
        insertInto(el, text, el.selectionStart ?? el.value.length, el.selectionEnd ?? el.value.length);
      });
    },
    selectAll: () => { el.focus(); el.select(); },
  });
}

/** The edit menu of a contenteditable region (not the code editor, which brings its own). */
export function editableMenu(root: HTMLElement): MenuEntry[] {
  const sel = window.getSelection();
  const range = sel && sel.rangeCount > 0 && root.contains(sel.getRangeAt(0).commonAncestorContainer) ? sel.getRangeAt(0).cloneRange() : null;
  const back = () => {
    root.focus();
    const s = window.getSelection();
    if (range && s) {
      s.removeAllRanges();
      s.addRange(range);
    }
  };
  const text = range?.toString() ?? "";
  const facts: EditFacts = { readOnly: false, hasSelection: text !== "", secret: false, empty: root.textContent === "" };
  return editEntries(facts, {
    undo: () => { back(); exec("undo"); },
    redo: () => { back(); exec("redo"); },
    copy: () => { void copyText(text); back(); },
    cut: () => { void copyText(text).then((ok) => { if (ok) { back(); exec("delete"); } }); },
    paste: () => { void readClipboard().then((t) => { if (t !== null) { back(); exec("insertText", t); } }); },
    selectAll: () => { root.focus(); exec("selectAll"); },
  });
}
