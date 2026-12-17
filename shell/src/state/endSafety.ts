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

// Bumped when an answer's lifetime ends, so what read it (an open menu, a card) reads again.
const [expiries, setExpiries] = createSignal(0);
const timers = new Set<ReturnType<typeof setTimeout>>();

// A plan of a pending card and one of a menu are different sources: the card is part of the key.
const keyOf = (conversation: string, action: string, card: CardId | null) =>
  `${conversation}\u0000${action}\u0000${card ?? ""}`;

/**
 * The plan's `loses` for `action` of `conversation` (of `card`, when a pending card's choices),
 * as known now (reactive); undefined: unknown, or the answer is older than [`SAFETY_TTL_MS`].
 */
export function endLoses(
  conversation: string,
  action: string,
  card: CardId | null = null,
  now: number = Date.now(),
): boolean | undefined {
  expiries();
  const was = known()[keyOf(conversation, action, card)];
  return was !== undefined && now - was.at < SAFETY_TTL_MS ? was.loses : undefined;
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
    const key = keyOf(conversation, action.id, card);
    const was = known()[key];
    if (asking.has(key) || (was !== undefined && now - was.at < SAFETY_TTL_MS)) continue;
    asking.add(key);
    const settle = (loses: boolean | undefined) => {
      asking.delete(key);
      setKnown((all) => ({ ...all, [key]: { loses, at: now } }));
      const timer = setTimeout(() => {
        timers.delete(timer);
        setExpiries((n) => n + 1);
      }, SAFETY_TTL_MS);
      timers.add(timer);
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
export function shownEnd(conversation: string, action: EndAction, now: number = Date.now()): EndAction {
  return presentEnd(action, endLoses(conversation, action.id, null, now));
}

/** Forgets every answer: tests. */
export function resetEndSafety(): void {
  for (const timer of timers) clearTimeout(timer);
  timers.clear();
  asking.clear();
  setKnown({});
}
