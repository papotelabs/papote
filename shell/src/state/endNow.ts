// Choosing an end action in a menu (End beside Send, a conversation's ⋯ or right-click menu) or
// through a pending card's choice. An action the plugin marks `immediate` (Git's discard) runs
// `conversation.end` at once, with no dialog: one click ends the conversation, as the person
// decided. Any other action opens the end dialog (EndDialog.tsx).
// Its safe title ("End and clean up") never deletes unsaved work: the title may rest on a check up
// to SAFETY_TTL_MS old (state/endSafety.ts), so, clicked under it (as drawn, the caller says), the
// end goes with `onlyIfNothingLost` and the plugin refuses it at the act when work would be lost
// (`would-lose`): the menu shows the real, red title again and a toast says why. Through a card,
// whose options the core checks against its stored plan, the plan is asked again first instead.
// Chosen under its real title, it runs at once.
// The address key `end=<action>` never comes here: it always opens the dialog, so a link alone
// cannot end a conversation with no click on End (EndKey in EndDialog.tsx).

import type { EndAction } from "@bindings/EndAction";
import { createSignal } from "solid-js";
import { endBusy, endRefusalReason, endRefusalText, endedToast, fetchEndPlan, openEnd, runEnd, type EndRequest } from "./conversationEnd";
import { cvt } from "./conversationStrings";
import { noteEndLoses } from "./endSafety";
import { et } from "./endStrings";
import { toasts } from "./toasts";

/** Whether `action` ends at once when chosen from a menu or a card, with no dialog. */
export const endsAtOnce = (action: Pick<EndAction, "immediate">): boolean => action.immediate === true;

const [ending, setEnding] = createSignal<ReadonlySet<string>>(new Set());

/** Whether an action that ends at once is under way for `conversation`: its End shows it is working. */
export const endingNow = (conversation: string): boolean => ending().has(conversation);

const mark = (conversation: string, on: boolean) => {
  setEnding((now) => {
    const next = new Set(now);
    if (on) next.add(conversation);
    else next.delete(conversation);
    return next;
  });
};

const owner = {};
const failed = (conversation: string, text: string) => {
  toasts.pushView(owner, `end-failed:${conversation}`, cvt("toast.from"), { text, tone: "danger", cause: text }, null);
};

/** The option that has the plugin refuse, in a sentence, an end that would delete unsaved work. */
export const ONLY_IF_NOTHING_LOST = { onlyIfNothingLost: true } as const;
/** The reason of that refusal. */
const WOULD_LOSE = "would-lose";

/** Nothing was done: the menus show the real, red title again, and a toast says why. */
const nowLoses = (r: EndRequest) => {
  noteEndLoses(r.conversation, r.action.id, r.card, true);
  failed(r.conversation, et("nowLoses", { action: r.action.title }));
};

/**
 * Through a card, under its safe title: whether the plan asked now still says nothing is lost.
 * The core checks a card's options against the plan it stored, which does not hold
 * `onlyIfNothingLost`, so the plan is asked first there.
 */
async function stillSafe(r: EndRequest): Promise<boolean> {
  try {
    const loses = (await fetchEndPlan(r)).loses;
    if (loses === false) return true;
    nowLoses(r);
  } catch (err) {
    noteEndLoses(r.conversation, r.action.id, r.card, undefined);
    failed(r.conversation, et("notChecked", { action: r.action.title, message: endRefusalText(err) }));
  }
  return false;
}

/** Whether `shown`, the action as a menu or card drew it, wore `declared`'s safe title. */
export const drawnAsSafe = (declared: Pick<EndAction, "safeTitle" | "title">, shown: Pick<EndAction, "title">): boolean =>
  declared.safeTitle !== undefined && declared.safeTitle !== declared.title && shown.title === declared.safeTitle;

/**
 * `r`'s action chosen: ended at once when it is `immediate`, its answer the toast of `endedToast`
 * and a refusal or a failure an error toast in the plugin's words (the conversation unchanged);
 * the dialog otherwise. A second choice while one ends at once does nothing. `drawnSafe`: the
 * title the person clicked was the safe one, as drawn then: the end goes with
 * `onlyIfNothingLost`, and the plugin's refusal shows the real title again.
 */
export function chooseEnd(r: EndRequest, drawnSafe = false): void {
  if (!endsAtOnce(r.action)) { openEnd(r); return; }
  if (endingNow(r.conversation) || endBusy()) return;
  mark(r.conversation, true);
  const safe = drawnSafe && r.action.safeTitle !== undefined;
  const end = () => runEnd(r, safe && r.card === null ? { ...ONLY_IF_NOTHING_LOST } : undefined).then(endedToast, (err: unknown) => {
    if (safe && endRefusalReason(err) === WOULD_LOSE) nowLoses(r);
    else failed(r.conversation, endRefusalText(err));
  });
  const done = safe && r.card !== null ? stillSafe(r).then((go) => (go ? end() : undefined)) : end();
  void done.finally(() => { mark(r.conversation, false); });
}

/** Forgets what is under way, for tests. */
export function resetEndNow(): void {
  setEnding(new Set<string>());
}
