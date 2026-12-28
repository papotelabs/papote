// The words of the robot in the top bar and its popover (ui/frame/Agents.tsx), by key, in one
// place (the shell has no i18n layer yet: wiki, UI component guidelines, "What exists").

import { catalogue, listText } from "./catalog";

const EN = {
  "label": "Active conversations",
  "label.detail": "Active conversations: {detail}",
  "label.need.one": "{count} needs you",
  "label.need.other": "{count} need you",
  "label.working.one": "{count} working",
  "label.working.other": "{count} working",
  "title": "Active conversations",
  "close": "Close the list",
  "scope": "Conversations shown",
  "scope.workspace": "This workspace",
  "scope.all": "All workspaces",
  "group.needs-you": "Needs you · {count}",
  "group.working": "Working · {count}",
  "none.needs-you": "No conversation is waiting on you.",
  "none.working": "No conversation is working.",
  "empty.title": "Nothing running, nothing waiting on you",
  "empty.workspace": "In {workspace}. All workspaces shows the others.",
  "empty.all": "In any workspace.",
  "outside": "Outside any workspace",
  "loading": "Loading conversations…",
  "error": "The conversations could not be listed: {error}",
  "offline": "Not connected to Papote's backend: this list may be out of date.",
} as const;

const strings = catalogue(EN);

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const agt = strings.t;

/** The robot's name, as its popover's title: "Active conversations", or "Active conversations: 2 need you and 1 working" while any does. */
export function agentsLabel(needsYou: number, working: number): string {
  const parts: string[] = [];
  if (needsYou > 0) parts.push(strings.count("label.need", needsYou));
  if (working > 0) parts.push(strings.count("label.working", working));
  return parts.length === 0 ? agt("label") : agt("label.detail", { detail: listText(parts) });
}
