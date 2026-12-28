// The words of the header search (the Ctrl K palette: ui/keys/Palette*.tsx, state/palette*.ts), by
// key, in one place (the shell has no i18n layer yet: wiki, UI component guidelines, "What
// exists"). Plugins' names, results' titles and commands' ids are shown as they are.

import { catalogue } from "./catalog";

const EN = {
  "label": "Search or run a command",
  "opener.text": "Search",
  "opener.title": "Search or run a command ({key})",
  "placeholder": "Search {workspace}, or run a command",
  "placeholder.none": "Search, or run a command",
  "close": "Close",
  "results": "Results",
  "kinds": "Kinds of results",
  "kind.all": "All",
  "kind.commands": "Commands",
  "kind.workspaces": "Workspaces",
  "kind.conversations": "Conversations",
  "kind.settings": "Settings",
  "kind.remove": "Search all kinds",
  "noun.commands": "Command",
  "noun.workspaces": "Workspace",
  "noun.conversations": "Conversation",
  "noun.settings": "Settings",
  "chip.count": "{kind} {count} found",
  "chip.countMore": "{kind} {count}… found so far, still searching",
  "chip.waiting": "{kind} … still searching",
  "chip.none": "{kind}, nothing found",
  "chip.n": "{count}",
  "chip.nMore": "{count}…",
  "chip.dots": "…",
  "section.recent": "Recent",
  "section.commands": "Commands",
  "section.best": "Best match",
  "section.further": "Look further",
  "section.title": "In the title",
  "section.messages": "In the messages",
  "recent.clear": "Clear",
  "showAll": "Show all {count}",
  "listed": "Showing the first {shown} of {total}. Type more to narrow the list.",
  "nothing": "Nothing matches “{query}”.",
  "nothing.searched": "Searched {kinds} in {workspace}.",
  "nothing.searchedNone": "Searched {kinds}.",
  "nothing.kind": "Nothing in {kind} matches “{query}”.",
  "typeTo": "Type to search {kind}.",
  "searching": "Still searching {kinds}…",
  "timeout": "{kind} did not answer in time, so its results are missing.",
  "failed": "{kind} could not search, so its results are missing.",
  "retry": "Try again",
  "offline.title": "Not connected.",
  "offline.text": "Papote's own commands, the workspaces, the conversation titles this window holds and the settings are searched. Messages and what plugins find come back with the connection.",
  "noWorkspace": "Conversations are searched by title. Open a workspace to search their messages and its plugins too.",
  "ask": "Ask in a new conversation: “{query}”",
  "inMessage": "In a message: “{text}”",
  "place.pair": "{noun} · {detail}",
  "settings.place": "Settings › {category}",
  "settings.placeCard": "Settings › {category} › {page}",
  "key.choose": "↑↓",
  "key.enter": "↵",
  "key.tab": "Tab",
  "key.backspace": "Backspace",
  "key.esc": "Esc",
  "foot.choose": "choose",
  "foot.open": "open",
  "foot.search": "search",
  "foot.next": "next kind",
  "foot.all": "all kinds",
  "foot.close": "close",
  "foot.searching": "Searching…",
  "foot.offline": "Not connected",
  "count.results.one": "{count} result",
  "count.results.other": "{count} results",
  "count.without.one": "{count} result, without {kinds}",
  "count.without.other": "{count} results, without {kinds}",
  "live.all": "All kinds",
  "live.kind": "{kind}",
  "run.cannotOpen": "Papote could not open “{title}”.",
  "run.badLink": "{plugin} answered a link Papote cannot open.",
  "run.badRoute": "{plugin} gave an address Papote cannot open.",
  "run.noCommand": "{plugin} has no command “{command}”.",
  "run.askFailed": "Papote could not start the conversation.",
} as const;

export type PaletteKey = keyof typeof EN;

const words = catalogue(EN);

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const ps = words.t;
/** The text of `base`'s plural form for `count`. */
export const psCount = words.count;
/** The text of `key` cut around its `{slot}`: what goes before and after an element drawn there. */
export const psAround = words.around;
