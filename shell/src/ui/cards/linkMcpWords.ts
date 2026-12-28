// The words of the `link-mcp` card (wiki: External MCP servers › The card `link-mcp`; mockup
// mcp-links/card.html, card-linked.html). The shell has no i18n layer yet (wiki: UI component
// guidelines, "Text: i18n"): this is the card's English catalogue, with named placeholders and the
// `.one`/`.other` forms read by `lmc.count`.

import { catalogue } from "../../state/catalog";

const EN = {
  "title.new": "Link the {name} server to {workspace}?",
  "title.existing": "Turn on the {name} server in {workspace}?",
  "reason": "Asked by {agent}:",
  "address": "Address",
  "tools": "Its tools",
  "toolPattern": "{id}.<tool>",
  "local": "Connect to {address} on this computer or my network. The server can see what its tools are given.",
  "auth.label": "Sign-in",
  "auth.none": "None",
  "auth.bearer": "Bearer token",
  "auth.header": "Custom header",
  "auth.oauth": "OAuth: Link saves the server, then you sign in through your browser",
  "auth.note": "{agent} cannot choose how it signs in: only what you pick here counts.",
  "headerName": "Header name",
  "headerPlaceholder": "X-Api-Key",
  "secret": "Secret for {host}",
  "secretHint": "Typed here, kept in the secret store as {reference}; {agent} never sees it.",
  "claimed.one": "{agent} says it lends {count} tool",
  "claimed.other": "{agent} says it lends {count} tools",
  "claimed.none": "{agent} did not say which tools it lends",
  "claimed.unchecked": "not checked: Papote has not contacted the server",
  "claimed.label": "What the agent says the server lends",
  "existing.one": "It lends {count} tool, as the server listed it",
  "existing.other": "It lends {count} tools, as the server listed them",
  "existing.label": "What the server lends",
  "tested.one": "The server lists {count} tool",
  "tested.other": "The server lists {count} tools",
  "tested.meta": "read from {host} just now · tick the ones to approve",
  "tested.label": "What the server lends",
  "tested.none": "The server lists no tool.",
  "testing": "Testing {host}…",
  "needsSignIn": "{host} needs you to sign in",
  "testFailed": "Could not connect to {host}",
  "contact": "Papote contacts the address only when you click {test} or {link}. Linking turns it on in {workspace} only; every tool starts at {medium} until you change its size in Settings › Experimental › MCP servers.",
  "contactExisting": "It is already linked in Papote and off in {workspace}: turning it on lends the tools it has on, each at the size set in Settings › Experimental › MCP servers.",
  "test": "Test",
  "link": "Link",
  "turnOn": "Turn on here",
  "linking": "Linking…",
  "tryAgain": "Try again",
  "tickFirst": "Tick the confirmation first",
  "decline": "Decline…",
  "declineSend": "Decline",
  "reasonLabel": "Reason, optional",
  "medium": "medium",
  "settings": "Settings",
  "settled.linked.one": "✓ Linked {name} ({count} tool): it reaches {agent} from its next step",
  "settled.linked.other": "✓ Linked {name} ({count} tools): they reach {agent} from its next step",
  "settled.linkedOauth": "✓ Linked {name}: sign in to read its tools; they reach {agent} from its next step after that",
  "signIn": "Sign in",
  "signInWaiting": "{lead} (up to 5 minutes). {name}'s tools are back from the next step.",
  "notice.setToken": "Set token…",
  "notice.review": "Review",
  "settled.declined": "✕ You declined linking {name}",
  "settled.declinedWhy": "✕ You declined linking {name}: “{reason}”",
  "settled.failed": "✕ {name} could not be linked: {reason}",
  "settled.failedBare": "✕ {name} could not be linked",
  "settled.expired": "Expired: the turn ended before an answer · {name} was not linked",
} as const;

export type LinkMcpWordKey = keyof typeof EN;

const words = catalogue(EN);
export const lmc = words.t;
export const lmcCount = words.count;
export const lmcAround = words.around;
