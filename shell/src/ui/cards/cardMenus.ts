// The right-click menus of the cards, as data (ui/lib/contextMenu.ts draws them). A card that is
// answered by buttons (question, confirmation, permission-refused) offers its buttons' actions as
// items while it waits (its own menu, innermost), and the same items disabled once answered (the
// frame's, CardView.tsx). Every card's frame offers Copy text (its plain-text `fallback`); a card
// this shell cannot draw adds Copy JSON; the secret card's Copy goes through its clipboard guard
// (SecretCard.tsx). Pure: what each item does is handed in.

import type { Card } from "@bindings/Card";
import type { PermissionChoice } from "@bindings/PermissionChoice";
import { dmt } from "../../state/dockMenuStrings";
import { SEPARATOR, type MenuEntry } from "../lib/contextMenu";

export type Copy = (text: string) => void;

/** Whether the card's items can be chosen now: not once answered, nor while an answer is sent. */
export interface AnswerFacts {
  answered: boolean;
  busy: boolean;
}

/** Why an answer item is disabled, or undefined when it is not. */
function whyNot(f: AnswerFacts): string | undefined {
  if (f.answered) return dmt("answered");
  return f.busy ? dmt("busy") : undefined;
}

/** A Dismiss list longer than this goes in a submenu. */
const DISMISS_INLINE = 3;

/** Submit | Dismiss (or Undo dismiss) of each question, in a submenu past three. */
export function questionEntries(
  f: AnswerFacts & { canSubmit: boolean; questions: readonly { header: string; dismissed: boolean }[] },
  act: { submit: () => void; toggle: (index: number) => void },
): MenuEntry[] {
  const why = whyNot(f);
  const off = why !== undefined;
  const dismiss: MenuEntry[] = f.questions.map((q, i) => ({
    id: `question-dismiss-${i}`,
    label: q.dismissed ? dmt("question.undo", { header: q.header }) : dmt("question.dismiss", { header: q.header }),
    disabled: off,
    detail: why,
    run: () => { act.toggle(i); },
  }));
  return [
    { id: "question-submit", label: dmt("question.submit"), icon: "check", disabled: off || !f.canSubmit, detail: why, run: act.submit },
    SEPARATOR,
    ...(dismiss.length > DISMISS_INLINE ? [{ id: "question-dismiss", label: dmt("question.dismissMenu"), disabled: off, items: dismiss }] : dismiss),
  ];
}

/**
 * Confirm, Decline… (which opens the reason field, as its button). A host card (the Browser's
 * origin gate) says Allow once, adds Always allow <host>, then Decline…; a first-use card (a
 * plugin tool's first call in the workspace, `tool`) says Allow once, Always allow <tool>.
 */
export function confirmationEntries(
  f: AnswerFacts,
  act: { confirm: () => void; decline: () => void; alwaysAllow?: () => void },
  host?: string,
  tool?: string,
): MenuEntry[] {
  const why = whyNot(f);
  const always = act.alwaysAllow;
  const target = host ?? tool;
  return [
    { id: "confirm", label: dmt(target ? "confirm.once" : "confirm.confirm"), icon: "check", disabled: why !== undefined, detail: why, run: act.confirm },
    ...(target && always ? [{ id: "always-allow", label: dmt("confirm.always", { host: target }), icon: "check", disabled: why !== undefined, detail: why, run: always }] : []),
    { id: "decline", label: dmt("confirm.decline"), icon: "x", disabled: why !== undefined, detail: why, run: act.decline },
  ];
}

/** What a permission-refused card offers: Allow once only where it may, Never not for a file; a held card (`waiting`) words them its own way. */
export interface RefusedOffer {
  allowOnce: boolean;
  waiting: boolean;
  file: boolean;
}

/** The words of a permission-refused card's button, for its buttons and its menu alike. */
export function refusedLabel(choice: Exclude<PermissionChoice, "reload">, waiting: boolean): string {
  if (choice === "allow-once") return dmt(waiting ? "refused.onceHeld" : "refused.once");
  if (choice === "always-allow") return dmt(waiting ? "refused.alwaysHeld" : "refused.always");
  if (choice === "keep-refused") return dmt(waiting ? "refused.keepHeld" : "refused.keep");
  return dmt("refused.never");
}

/** The card's buttons as items: Allow once (when offered), Always allow | Keep refused, Never (not for a file). */
export function refusedEntries(f: AnswerFacts & RefusedOffer, press: (choice: PermissionChoice) => void): MenuEntry[] {
  const why = whyNot(f);
  const off = why !== undefined;
  const item = (choice: Exclude<PermissionChoice, "reload">, icon?: string): MenuEntry => ({
    id: choice, label: refusedLabel(choice, f.waiting), icon, disabled: off, detail: why, run: () => { press(choice); },
  });
  return [
    ...(f.allowOnce ? [item("allow-once")] : []),
    item("always-allow", "check"),
    SEPARATOR,
    item("keep-refused", "lock"),
    ...(f.file ? [] : [item("never", "x")]),
  ];
}

/** Show or Hide, as the value is, then Copy (the card's own, through its clipboard guard). */
export function secretEntries(f: { shown: boolean; busy: boolean; locked: boolean }, act: { show: () => void; hide: () => void; copy: () => void }): MenuEntry[] {
  const off = f.busy || (f.locked && !f.shown);
  return [
    f.shown
      ? { id: "secret-hide", label: dmt("secret.hide"), icon: "eye-off", run: act.hide }
      : { id: "secret-show", label: dmt("secret.show"), icon: "eye", disabled: off, run: act.show },
    { id: "secret-copy", label: dmt("secret.copy"), icon: "copy", disabled: off, run: act.copy },
  ];
}

/** Copy text: the card's plain-text fallback, when it has one. */
export function cardCopyEntries(card: Pick<Card, "fallback">, copy: Copy): MenuEntry[] {
  // A record from the wire can lack it; no words, no Copy text.
  const text = typeof card.fallback === "string" ? card.fallback.trim() : "";
  return text === "" ? [] : [{ id: "card-copy-text", label: dmt("copy.text"), icon: "copy", run: () => { copy(text); } }];
}

/** The record as JSON, for a card this shell cannot draw. */
export function cardJson(card: Card): string {
  const { id, kind, owner, status, data, outcome, fallback } = card;
  return JSON.stringify({ id, kind, owner, status, fallback, data, outcome }, null, 2);
}

/** A card this shell cannot draw: Copy text, Copy JSON. */
export function fallbackCardEntries(card: Card, copy: Copy): MenuEntry[] {
  return [...cardCopyEntries(card, copy), { id: "card-copy-json", label: dmt("copy.json"), icon: "file-json", run: () => { copy(cardJson(card)); } }];
}

const nothing = () => undefined;
const ANSWERED: AnswerFacts = { answered: true, busy: false };

/**
 * The frame's menu: a settled card answered by buttons shows them disabled, then Copy text. A
 * waiting one's own menu (innermost) has them live.
 */
export function cardFrameEntries(card: Card, copy: Copy): MenuEntry[] {
  const settled = card.status !== null && card.status !== "pending";
  const own = card.owner === "papote" && settled ? answeredEntries(card) : [];
  return [...own, SEPARATOR, ...cardCopyEntries(card, copy)];
}

/** The answer items of a settled core card, all disabled; none for the other kinds. */
function answeredEntries(card: Card): MenuEntry[] {
  // A plugin's card may bear a core kind's name: the caller has checked the owner, so the kind is the core's.
  if (card.kind === "question") {
    const { questions } = (card as Extract<Card, { kind: "question" }>).data;
    return questionEntries(
      { ...ANSWERED, canSubmit: false, questions: questions.map((q) => ({ header: q.header, dismissed: false })) },
      { submit: nothing, toggle: nothing },
    );
  }
  if (card.kind === "confirmation") return confirmationEntries(ANSWERED, { confirm: nothing, decline: nothing });
  if (card.kind === "permission-refused") {
    const { allowOnce, waiting, resource } = (card as Extract<Card, { kind: "permission-refused" }>).data;
    return refusedEntries({ ...ANSWERED, allowOnce, waiting: waiting === true, file: resource === "file" }, nothing);
  }
  return [];
}
