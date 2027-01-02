// A view's asks to leave its worker (wiki: Remote rendering, "Leaving the view: an address, the
// clipboard"): `open-external` opens an `https:` address as a web link (state/external.ts), `copy-text`
// puts text on the clipboard. A view runs whenever its worker likes, so each is honoured only
// within ACT_GESTURE_MS (ui-capture's second) of a press or key of the person's that the shell
// told this view, as an event or a toast action. The runtime notes each as it posts it (`note`),
// reading the DOM event being dispatched then (`window.event`): an event a widget sends on its
// own (a terminal's output, a scroll, a blur when the person clicks elsewhere) is not the person's
// press, and a press elsewhere in the window reaches no view. A page view, which handles its own
// DOM events, has its runtime listen for these on the view's host and shadow root instead, and hand
// each event to `note`. One press opens one address, proposes one conversation and does one act on
// an automation (viewAutomation.ts): the events that follow its start (a pointerdown's click, a
// keydown's click) do not make it a new one.
// Copying also needs the plugin's grant `clipboard.write`, as the core serves it
// (`PluginView.host`), and a text within COPY_TEXT_MAX_BYTES.

import { ACT_GESTURE_MS, CLIPBOARD_GRANT, COPY_TEXT_MAX_BYTES, httpsHref, type AutomationErrorCode, type CopyTextErrorCode, type OpenExternalErrorCode, type ToastMessage, type ViewAskErrorCode } from "@papote/plugin";
import { openExternal, type OpenResult } from "../state/external";
import type { TextClipboard } from "../ui/lib/copy/copyModel";
import { jsonByteLength } from "./limits";

export type ViewActCode = OpenExternalErrorCode | CopyTextErrorCode | ViewAskErrorCode | AutomationErrorCode;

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
  "not-https": "Only a well-formed https: address opens.",
  "no-gesture": "Papote opens an address or copies for a view only right after the person's own press in it.",
  "open-failed": "The address could not be opened.",
  "not-granted": "This plugin may not use the clipboard: its grant lacks clipboard.write.",
  "too-large": `A copied text is at most ${COPY_TEXT_MAX_BYTES} bytes.`,
  "clipboard-failed": "Could not copy: the clipboard refused it.",
  invalid: "The view's request was malformed.",
  "no-workspace": "This view is drawn in no workspace.",
  declined: "The person declined: nothing was started.",
  "changed-since-shown": "The automation changed since it was shown: nothing was approved. Read its state again.",
};

const refuse = (code: ViewActCode) => new ViewActRefusal(code, VIEW_ACT_WORDS[code]);

/** The DOM events that are the person's own press or key, or what one makes at once (a field's input). */
export const PERSON_EVENTS: ReadonlySet<string> = new Set([
  "click", "auxclick", "dblclick", "contextmenu", "pointerdown", "pointerup", "mousedown", "mouseup",
  "touchend", "keydown", "keyup", "input", "beforeinput", "change", "submit",
]);

/** The events that start a press; the others follow one, or stand alone when none started within the window. */
const PRESS_STARTS: ReadonlySet<string> = new Set(["pointerdown", "mousedown", "keydown"]);

/** The clicks a pointer makes (`detail` counts them); a key's click on a button has `detail` 0. */
const POINTER_CLICKS: ReadonlySet<string> = new Set(["click", "auxclick"]);

function pointerClick(e: Event): boolean {
  const detail = (e as { detail?: unknown }).detail;
  return POINTER_CLICKS.has(e.type) && typeof detail === "number" && detail > 0;
}

export interface ViewActDeps {
  /** The plugin's granted capabilities, as the core serves them (`PluginView.host`); undefined: not known, so none. */
  grant: () => readonly string[] | undefined;
  /** The view's plugin: the Browser plugin's own views open the system browser (state/external.ts `fromPlugin`). */
  plugin?: string;
  /** Opens an address checked already (state/external.ts `openExternal`, in the Browser tab when the workspace has it). */
  open?: (href: string) => Promise<OpenResult>;
  clipboard?: () => TextClipboard | undefined;
  /** The DOM event being dispatched now (`window.event`); undefined outside one. */
  currentEvent?: () => Event | undefined;
  /** Whether the person made `e` (`isTrusted`); a test's fake, as jsdom makes no trusted event. */
  trusted?: (e: Event) => boolean;
  now?: () => number;
}

function dispatching(): Event | undefined {
  const e: unknown = (globalThis as { event?: unknown }).event;
  return typeof Event !== "undefined" && e instanceof Event ? e : undefined;
}

/** One view's `open-external` and `copy-text`, and the presses that allow them. */
export class ViewActs {
  private readonly deps: Required<Omit<ViewActDeps, "plugin">>;
  /** When the person's press last reached the view (`now`'s clock); null: never. */
  private heard: number | null = null;
  /** That press opened an address already. */
  private opened = false;
  /** That press copied a text already. */
  private copied = false;
  /** That press proposed a conversation already. */
  private proposed = false;
  /** That press approved, ran or turned off an automation already. */
  private automated = false;
  /** When the press heard last began (a pointerdown, a mousedown, a first keydown); null: never. */
  private started: number | null = null;

  constructor(deps: ViewActDeps) {
    const plugin = deps.plugin;
    this.deps = {
      open: (href) => openExternal(href, plugin === undefined ? {} : { fromPlugin: plugin }),
      clipboard: () => (typeof navigator === "undefined" ? undefined : navigator.clipboard),
      currentEvent: dispatching,
      trusted: (e) => e.isTrusted,
      now: () => performance.now(),
      ...deps,
    };
  }

  /**
   * The runtime posts the view an event or a toast action (the event being dispatched), or a page
   * view's listener heard `e`: noted when it is the person's own press. A new press frees one more
   * address, proposal and automation act. A press starts with a pointerdown, a mousedown or a
   * keydown that is not a repeat, and with a pointer's click (`detail` above 0: a button whose
   * view hears only clicks) that follows no such start; any other event starts one only when it
   * stands alone: neither within ACT_GESTURE_MS of the start heard last nor right after another
   * event of the person's. So two clicks are two presses however close, while a held key's
   * repeats, the `input` each makes in a field (which has no `repeat`) and the clicks a held
   * Enter makes on a button (`detail` 0) stay one press however long the key is held.
   */
  note(e: Event | undefined = this.deps.currentEvent()): void {
    if (e === undefined || !this.deps.trusted(e) || !PERSON_EVENTS.has(e.type)) return;
    const now = this.deps.now();
    const repeat = (e as { repeat?: unknown }).repeat === true;
    const followsStart = this.started !== null && now - this.started <= ACT_GESTURE_MS;
    const starts = (PRESS_STARTS.has(e.type) && !repeat) || (pointerClick(e) && !followsStart);
    const continues = this.heard !== null && now - this.heard < ACT_GESTURE_MS;
    if (starts || (!repeat && !followsStart && !continues)) {
      this.opened = false;
      this.copied = false;
      this.proposed = false;
      this.automated = false;
    }
    if (PRESS_STARTS.has(e.type) && !repeat) this.started = now;
    this.heard = now;
  }

  /** Whether a conversation may be proposed now: within the person's press, the first for it. Takes the press when it may. */
  takeProposal(): boolean {
    if (!this.withinPress() || this.proposed) return false;
    this.proposed = true;
    return true;
  }

  /**
   * Whether an automation may be approved, run or turned off now (viewAutomation.ts): within the
   * person's press, the first act for it. Takes the press when it may.
   */
  takeAutomation(): boolean {
    if (!this.withinPress() || this.automated) return false;
    this.automated = true;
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

  /** Opens `url` (the Browser tab or the system's browser, `open`), or rejects with a {@link ViewActRefusal}. Checked at once, before any wait. */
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
    if (!this.withinPress() || this.copied) throw refuse("no-gesture");
    // Held while the write runs, so a second copy of the same press waits its turn and is refused;
    // given back when the write fails, so a failed write does not use up the press.
    this.copied = true;
    const clipboard = this.deps.clipboard();
    try {
      if (clipboard === undefined) throw new Error("no clipboard");
      await clipboard.writeText(text);
    } catch {
      this.copied = false;
      throw refuse("clipboard-failed");
    }
  }
}
