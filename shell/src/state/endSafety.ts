// Whether an end action loses work, for the menus and cards that show it (wiki: Core slot
// handlers, End actions). An action that declares a `safeTitle` (Git's discard: "End and clean
// up") is shown with it, never red, once its plan (`conversation.endPlan`) answers `loses: false`.
// Until that answer, when it fails or says `loses: true` or nothing, the declared title and
// danger stay. Answers are kept briefly, so opening a menu again does not ask git again at once.

import type { CardId } from "@bindings/CardId";
import type { EndAction } from "@bindings/EndAction";
import { createSignal } from "solid-js";
import { fetchEndPlan } from "./conversationEnd";

/** How long an answer is kept, in milliseconds. */
export const SAFETY_TTL_MS = 15_000;

interface Known {
  /** The plan's `loses`; undefined while unknown (asking, failed, not said). */
  loses: boolean | undefined;
  /** When it was asked. */
  at: number;
}

const [known, setKnown] = createSignal<Readonly<Record<string, Known>>>({});
const asking = new Set<string>();

const keyOf = (conversation: string, action: string) => `${conversation}\u0000${action}`;

/** The plan's `loses` for `action` of `conversation`, as known now (reactive); undefined: unknown. */
export function endLoses(conversation: string, action: string): boolean | undefined {
  return known()[keyOf(conversation, action)]?.loses;
}

/**
 * Asks the plan of each action of `conversation` that has a `safeTitle`, unless it was asked less
 * than [`SAFETY_TTL_MS`] ago or is being asked. A failure keeps it unknown until then.
 * `plan` is the call, for tests.
 */
export function probeEndSafety(
  conversation: string,
  actions: readonly EndAction[],
  /** A pending card whose choices these are: its plugin waits on it, so the core answers from the card's plans. */
  card: CardId | null = null,
  now: number = Date.now(),
  plan: typeof fetchEndPlan = fetchEndPlan,
): void {
  for (const action of actions) {
    if (action.safeTitle === undefined) continue;
    const key = keyOf(conversation, action.id);
    const was = known()[key];
    if (asking.has(key) || (was !== undefined && now - was.at < SAFETY_TTL_MS)) continue;
    asking.add(key);
    const settle = (loses: boolean | undefined) => {
      asking.delete(key);
      setKnown((all) => ({ ...all, [key]: { loses, at: now } }));
    };
    plan({ conversation, action, card }).then(
      (p) => { settle(p.loses); },
      () => { settle(undefined); },
    );
  }
}

/**
 * `action` as it should be shown: with its `safeTitle` (and `safeIcon`), not danger, when its
 * plan said it loses nothing; as declared otherwise.
 */
export function presentEnd(action: EndAction, loses: boolean | undefined): EndAction {
  if (loses !== false || action.safeTitle === undefined) return action;
  const icon = action.safeIcon ?? action.icon;
  return { ...action, title: action.safeTitle, ...(icon === undefined ? {} : { icon }), danger: false };
}

/** `action` of `conversation` as shown now (reactive). */
export function shownEnd(conversation: string, action: EndAction): EndAction {
  return presentEnd(action, endLoses(conversation, action.id));
}

/** Forgets every answer: tests. */
export function resetEndSafety(): void {
  asking.clear();
  setKnown({});
}
