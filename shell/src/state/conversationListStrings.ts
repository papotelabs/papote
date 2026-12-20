// The words of the conversation list's sorts, search and filter chips, by key, in one place (the
// shell has no i18n layer yet: wiki, UI component guidelines, "What exists").

import { catalogue } from "./catalog";

const EN = {
  "sort.state": "State",
  "sort.activity": "Last activity",
  "sort.created": "Created",
  "search.label": "Search conversations",
  "search.placeholder": "Search conversations…",
  "search.hint": "Matches titles, tags, agents, models and workspaces",
  "filter.group": "Show",
  "filter.all": "All · {count}",
  "filter.needs-you": "⏸ Needs you · {count}",
  "filter.done": "✓ Done · {count}",
  "filter.ended": "– Ended · {count}",
  "result.one": "{count} conversation shown of {total}",
  "result.other": "{count} conversations shown of {total}",
  "needsYou.one": "⏸ {count} needs you",
  "needsYou.other": "⏸ {count} need you",
  "foot.open": "{count} open",
  "foot.done": "{count} done",
  "foot.ended": "{count} ended",
  "foot.join": " · ",
  "children.show.one": "Show {count} sub-conversation",
  "children.show.other": "Show {count} sub-conversations",
  "children.hide.one": "Hide {count} sub-conversation",
  "children.hide.other": "Hide {count} sub-conversations",
  "none.title": "No conversation matches",
  "none.query": "Nothing has “{query}” in its title, tags, agent, model or workspace.",
  "none.filter": "None is in this state.",
  "none.showAll": "Show all",
} as const;

const strings = catalogue(EN);

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const clt = strings.t;

/** The live line saying how many rows the search and chip leave. */
export function resultText(count: number, total: number): string {
  return strings.count("result", count, { total });
}

/** The dock header's badge: `⏸ 1 needs you`, `⏸ 3 need you`. */
export function needsYouText(count: number): string {
  return strings.count("needsYou", count);
}

/** A parent's fold toggle: `Hide 6 sub-conversations` while they show, `Show 6 sub-conversations` once folded. */
export function foldText(count: number, folded: boolean): string {
  return strings.count(folded ? "children.show" : "children.hide", count);
}

/**
 * The list's footer: `3 open · 2 done · 1 ended`. Each count leaves out the others (open is
 * neither done nor ended); done and ended are left out when zero, open is always said.
 */
export function listFootText(open: number, done: number, ended: number): string {
  const parts = [clt("foot.open", { count: open })];
  if (done > 0) parts.push(clt("foot.done", { count: done }));
  if (ended > 0) parts.push(clt("foot.ended", { count: ended }));
  return parts.join(clt("foot.join"));
}
