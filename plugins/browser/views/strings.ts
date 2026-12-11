// The Browser tab's words, by key (wiki: UI component guidelines › 1. Text: i18n). English only
// until Papote gives plugins catalogues: a locale without its own falls back to `en`. Addresses,
// titles and the core's messages are data, shown as they are.

import { fillerFor, supported } from "@papote/plugin/view";

const EN = {
  title: "Browser",
  address: "Address",
  placeholder: "Type an address: localhost:5173, docs.rs…",
  back: "Back",
  forward: "Forward",
  reload: "Reload",
  stop: "Stop",
  picker: "Page",
  bar: "Page actions",
  more: "More actions",
  mine: "Your page",
  agent: "Agent",
  busy: "busy",
  page: "Your page in the browser",
  agentPage: "An agent's page in the browser, watched",
  empty: "No page is open. Type an address and press Enter.",
  watching: "An agent's page: you watch it, read-only. The agent drives it.",
  agentsFailed: "The agents' pages could not be listed: {reason}",
  takeOver: "Take over",
  release: "Release",
  noAgentPage: "That agent has no open page now.",
  holding: "You hold this page: it takes your clicks and keys, and the agent waits until you release it.",
  linkAsks: "A link asks to open the address in the bar, signed in as you. Check it, then press Enter to open it.",
} as const;

export type Key = keyof typeof EN;

export interface Words {
  t(key: Key, values?: Readonly<Record<string, string | number>>): string;
}

export function words(locale: string): Words {
  const fill = fillerFor(supported(locale));
  return { t: (key, values = {}) => fill(EN[key], values) };
}
