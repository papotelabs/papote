// Spelling suggestions in the shell's right-click menu of a text field (wiki: UI component
// guidelines › Right-click menus; papote-app's spelling.rs). The shell draws every menu itself, so
// the WebView's own, with its suggestions, never shows: on a mouse right-click in a field that
// checks spelling, the word under the caret is asked of the desktop app (`spell_check`, the
// Windows spell checker); when it is misspelled, the menu opens with its suggestions first and
// "Add to dictionary" (`spell_add`). The shell replaces the word itself, as typing would, so the
// field's undo and its `input` listeners see it. When the answer does not come in time, the menu
// opens without them. In a browser nothing is asked.

import { asOwnEdit, dispatchOwn } from "../../api/trustedInput";
import type { MenuEntry } from "./contextMenu";
import { SEPARATOR } from "./contextMenu";
import { mt } from "./menuStrings";

/** How long a right-click waits for the app's answer before the menu opens without it. */
export const SPELLING_WAIT_MS = 600;

/** The longest word asked about, in characters (as the app's `MAX_WORD`). */
export const MAX_WORD = 64;

/** What the shell's menu adds for a right-click on a misspelled word. */
export interface Spelling {
  entries: MenuEntry[];
  /** The menu closed: the item chosen is applied, once the field has the focus back. Once. */
  done: () => void;
}

/** A word of a field's text: where it starts and ends. */
export interface WordAt {
  word: string;
  start: number;
  end: number;
}

const WORD_CHAR = /[\p{L}\p{M}\p{N}'’]/u;
const QUOTE = /['’]/u;

/** `text` without the apostrophes at both ends. */
function withoutEdgeQuotes(text: string): string {
  let from = 0;
  let to = text.length;
  while (from < to && QUOTE.test(text.charAt(from))) from++;
  while (to > from && QUOTE.test(text.charAt(to - 1))) to--;
  return text.slice(from, to);
}

/**
 * The word a right-click is on: the selection when it is one word, else the word around the caret
 * (the WebView moves the caret where the right-click lands). Quotes around it are left out; null
 * when there is no word, or no letter in it.
 */
export function wordAt(text: string, selStart: number, selEnd: number): WordAt | null {
  let start = Math.max(0, Math.min(selStart, text.length));
  let end = Math.max(start, Math.min(selEnd, text.length));
  if (start === end) {
    while (start > 0 && WORD_CHAR.test(text.charAt(start - 1))) start--;
    while (end < text.length && WORD_CHAR.test(text.charAt(end))) end++;
  }
  const raw = text.slice(start, end);
  const word = withoutEdgeQuotes(raw);
  const length = word.match(/./gsu)?.length ?? 0;
  if (length === 0 || length > MAX_WORD || !/\p{L}/u.test(word) || !/^[\p{L}\p{M}\p{N}'’]+$/u.test(word)) return null;
  const lead = raw.indexOf(word);
  return { word, start: start + lead, end: start + lead + word.length };
}

type TextField = HTMLTextAreaElement | HTMLInputElement;

/** The field a right-click on `target` lands in, when it checks spelling and can be edited. */
export function spellingField(target: EventTarget | null): TextField | null {
  if (!(target instanceof Element)) return null;
  const field = target.closest("input, textarea");
  if (field instanceof HTMLInputElement && !["text", "search", ""].includes(field.type)) return null;
  if (!(field instanceof HTMLTextAreaElement || field instanceof HTMLInputElement)) return null;
  // The attribute, inherited: `spellcheck={false}` on the field or a parent turns it off.
  if (field.closest("[spellcheck]")?.getAttribute("spellcheck") === "false" || field.readOnly || field.disabled) return null;
  return field;
}

/**
 * Replaces `start`..`end` of the field by `text` as typing would: undoable, `input` sent. The
 * person chose the word in the shell's menu: its `input` counts as their press where presses are
 * guarded (api/trustedInput.ts), as a script's would not.
 */
export function replaceIn(field: TextField, start: number, end: number, text: string): void {
  field.focus();
  field.setSelectionRange(start, end);
  // insertText keeps the field's undo; deprecated, but the only way that does in a WebView.
  // eslint-disable-next-line @typescript-eslint/no-deprecated
  if (typeof document.execCommand === "function" && asOwnEdit(field, () => document.execCommand("insertText", false, text))) return;
  field.setRangeText(text, start, end, "end");
  dispatchOwn(field, new InputEvent("input", { bubbles: true, inputType: "insertReplacementText", data: text }));
}

/** The app's answer, read defensively: anything malformed is "spelled right". */
export function spellCheckOf(value: unknown): { misspelled: boolean; suggestions: string[] } {
  if (typeof value !== "object" || value === null) return { misspelled: false, suggestions: [] };
  const { misspelled, suggestions } = value as Record<string, unknown>;
  const list = Array.isArray(suggestions) ? suggestions.filter((s): s is string => typeof s === "string" && s.trim() !== "") : [];
  return { misspelled: misspelled === true, suggestions: list.slice(0, 5) };
}

/** The menu's spelling group: the suggestions (or a disabled "No suggestions"), then Add to dictionary. */
export function spellingEntries(suggestions: readonly string[], choose: (pick: { replace: string } | "add") => void): MenuEntry[] {
  const words: MenuEntry[] = suggestions.length > 0
    ? suggestions.map((s, i) => ({ id: `spelling.${String(i)}`, label: s, run: () => { choose({ replace: s }); } }))
    : [{ id: "spelling.none", label: mt("spell.none"), disabled: true, run: () => undefined }];
  return [...words, SEPARATOR, { id: "spelling.add", label: mt("spell.add"), run: () => { choose("add"); } }];
}

/** What contextMenuListener.ts asks of the spelling suggestions. */
export interface SpellingMenus {
  /** Whether a mouse right-click on `target` waits for the spelling of its word. */
  wants: (target: EventTarget | null) => boolean;
  /** The spelling group for a right-click on `target`, or null (spelled right, no answer in time). */
  lookup: (target: EventTarget | null) => Promise<Spelling | null>;
}

export interface SpellingDeps {
  invoke: <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
  wait?: number;
  setTimer?: (f: () => void, ms: number) => unknown;
}

export function createSpelling(deps: SpellingDeps): SpellingMenus {
  const wait = deps.wait ?? SPELLING_WAIT_MS;
  const setTimer = deps.setTimer ?? ((f: () => void, ms: number) => setTimeout(f, ms));
  const lookup = async (target: EventTarget | null): Promise<Spelling | null> => {
    const field = spellingField(target);
    if (!field) return null;
    const at = wordAt(field.value, field.selectionStart ?? 0, field.selectionEnd ?? 0);
    if (!at) return null;
    const answer = await Promise.race([
      deps.invoke<unknown>("spell_check", { word: at.word }).catch((error: unknown) => {
        console.warn("The spelling could not be checked:", error);
        return null;
      }),
      new Promise<null>((resolve) => { setTimer(() => { resolve(null); }, wait); }),
    ]);
    const { misspelled, suggestions } = spellCheckOf(answer);
    if (!misspelled) return null;
    let chosen: { replace: string } | "add" | null = null;
    let finished = false;
    return {
      entries: spellingEntries(suggestions, (pick) => { chosen = pick; }),
      done: () => {
        if (finished) return;
        finished = true;
        // After the menu gave the focus back to the field.
        setTimer(() => {
          const pick = chosen;
          if (pick === "add") {
            deps.invoke<null>("spell_add", { word: at.word }).catch((error: unknown) => {
              console.error("The word could not be added to the dictionary:", error);
            });
          } else if (pick && field.value.slice(at.start, at.end) === at.word) {
            replaceIn(field, at.start, at.end, pick.replace);
          }
        }, 0);
      },
    };
  };
  return { wants: (target) => spellingField(target) !== null, lookup };
}
