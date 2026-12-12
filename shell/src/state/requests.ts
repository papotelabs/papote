// The items a plugin requests, as the add card lists them (wiki: Permissions and approval levels › 3,
// Adding and updating): each with its size and a checkbox, all ticked but the `optional` ones. What
// is unticked is not granted: it stays not listed, so an agent's tool call that needs it is judged by
// its approval level. The choice is kept here as the items left unticked, by plugin, and goes with the
// answer or the plan. Pure.

import type { AddPlan } from "@bindings/AddPlan";
import type { RequestView } from "@bindings/RequestView";

/** The items left unticked, by plugin id. */
export type Declined = Record<string, string[]>;

/** The items a request list offers unticked: its optional ones. */
export function defaultDeclined(requests: readonly RequestView[] | undefined): string[] {
  return (requests ?? []).filter((r) => r.optional === true).map((r) => r.item);
}

/** What every plugin of a plan has unticked at first: its optional requests. */
export function declinedOfPlan(plan: AddPlan): Declined {
  const out: Declined = {};
  for (const p of plan.plugins) {
    const items = defaultDeclined(p.requests);
    if (items.length > 0) out[p.id] = items;
  }
  return out;
}

/** The unticked items with `item` ticked or not. */
export function toggled(declined: readonly string[], item: string, ticked: boolean): string[] {
  const without = declined.filter((d) => d !== item);
  return ticked ? without : [...without, item];
}

/**
 * The plan with each plugin's unticked items set from `declined`; a plugin it does not name, or
 * that leaves nothing unticked, carries no `declined` at all (a plan nobody changed stays as it was).
 */
export function planDeclining(plan: AddPlan, declined: Declined): AddPlan {
  return {
    plugins: plan.plugins.map((p) => {
      const next = { ...p };
      delete next.declined;
      const items = declined[p.id] ?? [];
      if (items.length > 0) next.declined = items;
      return next;
    }),
  };
}

/** `declined` as a card answer carries it: only the plugins that leave something unticked. */
export function answerDeclined(declined: Declined): Declined {
  return Object.fromEntries(Object.entries(declined).filter(([, items]) => items.length > 0));
}

/** How many items of a request list stay ticked. */
export function tickedCount(requests: readonly RequestView[], declined: readonly string[]): number {
  return requests.filter((r) => !declined.includes(r.item)).length;
}
