// The words of the conversation list's sorts, search and filter chips, by key, in one place (the
// shell has no i18n layer yet: wiki, UI component guidelines, "What exists").

import { fill, pluralForm } from "./catalog";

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
  "foot.open": "{count} open",
  "foot.done": "{count} done",
  "foot.ended": "{count} ended",
  "foot.join": " · ",
  "none.title": "No conversation matches",
  "none.query": "Nothing has “{query}” in its title, tags, agent, model or workspace.",
  "none.filter": "None is in this state.",
  "none.showAll": "Show all",
} as const;

type Key = keyof typeof EN;

export function clt(key: Key, values?: Record<string, string | number>): string {
  return values ? fill(EN[key], values) : EN[key];
}

/** The live line saying how many rows the search and chip leave. */
export function resultText(count: number, total: number): string {
  return clt(pluralForm(count) === "one" ? "result.one" : "result.other", { count, total });
}

const NEEDS_YOU = { "one": "⏸ {count} needs you", "other": "⏸ {count} need you" } as const;

/** The dock header's badge: `⏸ 1 needs you`, `⏸ 3 need you`. */
export function needsYouText(count: number): string {
  return fill(NEEDS_YOU[pluralForm(count)], { count });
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
