// A view's asks to leave its worker (wiki: Remote rendering, "Leaving the view: an address, the
// clipboard"): `open-external` opens an `https:` address in the system's browser, `copy-text`
// puts text on the clipboard. A view runs whenever its worker likes, so each is honoured only
// within ACT_GESTURE_MS (ui-capture's second) of a press or key of the person's that the shell
// told this view, as an event or a toast action. The runtime notes each as it posts it (`note`),
// reading the DOM event being dispatched then (`window.event`): an event a widget sends on its
// own (a terminal's output, a scroll, a blur when the person clicks elsewhere) is not the person's
// press, and a press elsewhere in the window reaches no view. One press opens one address.
// Copying also needs the plugin's grant `clipboard.write`, as the core serves it
// (`PluginView.host`), and a text within COPY_TEXT_MAX_BYTES.

import { ACT_GESTURE_MS, CLIPBOARD_GRANT, COPY_TEXT_MAX_BYTES, httpsHref, type CopyTextErrorCode, type OpenExternalErrorCode, type ToastMessage, type ViewAskErrorCode } from "@papote/plugin";
import { openExternal, type OpenResult } from "../state/external";
import type { TextClipboard } from "../ui/lib/copy/copyModel";
import { jsonByteLength } from "./limits";

export type ViewActCode = OpenExternalErrorCode | CopyTextErrorCode | ViewAskErrorCode;

/** Why the shell did not open or copy for a view: the `CallError` the view's promise rejects with. */
export class ViewActRefusal extends Error {
  override name = "ViewActRefusal";
  constructor(
    readonly code: ViewActCode,
    message: string,
  ) {
    super(message);
  }
}

/** The shell's words for each refusal, in the view's `CallError.message`. */
export const VIEW_ACT_WORDS: Record<ViewActCode, string> = {
  "not-https": "Only a well-formed https: address opens outside Papote.",
  "no-gesture": "Papote opens an address or copies for a view only right after the person's own press in it.",
  "open-failed": "The address could not be opened in the system's browser.",
  "not-granted": "This plugin may not use the clipboard: its grant lacks clipboard.write.",
  "too-large": `A copied text is at most ${COPY_TEXT_MAX_BYTES} bytes.`,
  "clipboard-failed": "Could not copy: the clipboard refused it.",
  invalid: "The view's request was malformed.",
  "no-workspace": "This view is drawn in no workspace.",
};

const refuse = (code: ViewActCode) => new ViewActRefusal(code, VIEW_ACT_WORDS[code]);

/** The DOM events that are the person's own press or key, or what one makes at once (a field's input). */
const PERSON_EVENTS: ReadonlySet<string> = new Set([
  "click", "auxclick", "dblclick", "contextmenu", "pointerdown", "pointerup", "mousedown", "mouseup",
  "touchend", "keydown", "keyup", "input", "beforeinput", "change", "submit",
]);

export interface ViewActDeps {
  /** The plugin's granted capabilities, as the core serves them (`PluginView.host`); undefined: not known, so none. */
  grant: () => readonly string[] | undefined;
  /** Opens an address checked already (state/external.ts `openExternal`). */
  open?: (href: string) => Promise<OpenResult>;
  clipboard?: () => TextClipboard | undefined;
  /** The DOM event being dispatched now (`window.event`); undefined outside one. */
  currentEvent?: () => Event | undefined;
  now?: () => number;
}

function dispatching(): Event | undefined {
  const e: unknown = (globalThis as { event?: unknown }).event;
  return typeof Event !== "undefined" && e instanceof Event ? e : undefined;
}

/** One view's `open-external` and `copy-text`, and the presses that allow them. */
export class ViewActs {
  private readonly deps: Required<ViewActDeps>;
  /** When the person's press last reached the view (`now`'s clock); null: never. */
  private heard: number | null = null;
  /** That press opened an address already. */
  private opened = false;
  /** That press proposed a conversation already. */
  private proposed = false;

  constructor(deps: ViewActDeps) {
    this.deps = {
      open: openExternal,
      clipboard: () => (typeof navigator === "undefined" ? undefined : navigator.clipboard),
      currentEvent: dispatching,
      now: () => performance.now(),
      ...deps,
    };
  }

  /** The runtime posts the view an event or a toast action: noted when it is the person's own press. */
  note(): void {
    const e = this.deps.currentEvent();
    if (!e?.isTrusted || !PERSON_EVENTS.has(e.type)) return;
    this.heard = this.deps.now();
    this.opened = false;
    this.proposed = false;
  }

  /** Whether a conversation may be proposed now: within the person's press, the first for it. Takes the press when it may. */
  takeProposal(): boolean {
    if (!this.withinPress() || this.proposed) return false;
    this.proposed = true;
    return true;
  }

  private withinPress(): boolean {
    if (this.heard === null) return false;
    const since = this.deps.now() - this.heard;
    return since >= 0 && since <= ACT_GESTURE_MS;
  }

  /**
   * What pressing a view toast's action does: opens its `open` (the press on the shell's own
   * button is the person's), then tells the view (`tell`) when the toast has an id. Null: no action.
   */
  toastAct(toast: ToastMessage, tell: (id: string) => void): (() => void) | null {
    const { action, id } = toast;
    const href = action?.open === undefined ? null : httpsHref(action.open);
    if (!action || (href === null && id === undefined)) return null;
    return () => {
      if (href !== null) void this.deps.open(href);
      if (id !== undefined) tell(id);
    };
  }

  /** Opens `url` in the system's browser, or rejects with a {@link ViewActRefusal}. Checked at once, before any wait. */
  async openExternal(url: string): Promise<void> {
    const href = httpsHref(url);
    if (href === null) throw refuse("not-https");
    if (!this.withinPress() || this.opened) throw refuse("no-gesture");
    this.opened = true;
    const result = await this.deps.open(href);
    if (result === "failed" || result === "refused") throw refuse("open-failed");
  }

  /** Puts `text` on the clipboard, or rejects with a {@link ViewActRefusal}. Checked at once, before any wait. */
  async copyText(text: string | null): Promise<void> {
    if (text === null || jsonByteLength(text, COPY_TEXT_MAX_BYTES) > COPY_TEXT_MAX_BYTES) throw refuse("too-large");
    if (this.deps.grant()?.includes(CLIPBOARD_GRANT) !== true) throw refuse("not-granted");
    if (!this.withinPress()) throw refuse("no-gesture");
    const clipboard = this.deps.clipboard();
    try {
      if (clipboard === undefined) throw new Error("no clipboard");
      await clipboard.writeText(text);
    } catch {
      throw refuse("clipboard-failed");
    }
  }
}
