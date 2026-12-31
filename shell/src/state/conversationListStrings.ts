// The words of the conversation list's sorts, search and filter chips, by key, in one place (the
// shell has no i18n layer yet: wiki, UI component guidelines, "What exists").

import { catalogue } from "./catalog";

const EN = {
  "sort.state": "State",
  "sort.activity": "Last activity",
  "sort.created": "Created",
  "search.label": "Search conversations",
  "search.toggle": "Search conversations",
  "search.placeholder": "Search conversations…",
  "search.hint": "Words match titles, tags, agents, models and workspaces. A * stands for any run of characters and makes a pattern for the whole title (*pill*). Fields: title:, tag:, agent:, status:",
  "filter.group": "Show",
  "filter.all": "All",
  "filter.title": "{state}: {count}",
  "filter.clear": "Clear",
  "filter.clearHint": "Clear the search, the states and the tags",
  "filter.shown": "{count} of {total} shown",
  "tags.label": "Tags",
  "tags.summary": "Tags · {count}",
  "tags.find": "Find a tag",
  "tags.option": "{tag} · {count}",
  "tags.hint": "Keeps the conversations that carry every tag picked",
  "tag.pick": "Show only the conversations tagged {tag}",
  "result.one": "{count} conversation shown of {total}",
  "result.other": "{count} conversations shown of {total}",
  "rail.needsYou.one": "Conversations: {count} needs you",
  "rail.needsYou.other": "Conversations: {count} need you",
  "foot.open": "{count} open",
  "foot.done": "{count} done",
  "foot.ended": "{count} ended",
  "foot.join": " · ",
  "foot.fullView": "Open in full view",
  "foot.fullViewHint": "Conversations open in the main area; the list stays beside them",
  "foot.all": "All conversations",
  "foot.allHint": "Every conversation, of every workspace: they open in the main area, the list beside them",
  "children.show.one": "Show {count} sub-conversation",
  "children.show.other": "Show {count} sub-conversations",
  "children.hide.one": "Hide {count} sub-conversation",
  "children.hide.other": "Hide {count} sub-conversations",
  "children.needs.one": "{count} needs you",
  "children.needs.other": "{count} need you",
  "children.withNeeds": "{fold}: {needs}",
  "none.title": "No conversation matches",
  "none.query": "Nothing matches “{query}”.",
  "none.filter": "None is in the states picked and carries every tag picked.",
  "none.showAll": "Show all",
} as const;

const strings = catalogue(EN);

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const clt = strings.t;

/** The live line saying how many rows the search and chip leave. */
export function resultText(count: number, total: number): string {
  return strings.count("result", count, { total });
}

/** The pane bar's Conversations button, named while some wait: `Conversations: 1 needs you`, `Conversations: 3 need you`. */
export function railNeedsYouName(count: number): string {
  return strings.count("rail.needsYou", count);
}

/**
 * A parent's fold toggle: `Hide 6 sub-conversations` while they show, `Show 6 sub-conversations`
 * once folded, with how many of those hidden need an answer: `Show 2 sub-conversations: 1 needs you`.
 */
export function foldText(count: number, folded: boolean, needsYou = 0): string {
  const fold = strings.count(folded ? "children.show" : "children.hide", count);
  return needsYou > 0 ? clt("children.withNeeds", { fold, needs: strings.count("children.needs", needsYou) }) : fold;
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
