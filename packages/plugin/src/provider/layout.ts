// The one layout of the eight provider panels and tabs (Anthropic, Claude, Codex, Gemini, Mammouth,
// Mistral, OpenAI, Ollama), in pieces each plugin only calls: the status line (a `ui-status` pill
// with the words beside it, as Codex and Gemini draw it), a panel's section heading, a link
// (always underlined), a sentence with its final full stop, and the empty state of a CLI that is
// not ready for the plugin, by its state, in the words of the plugin's settings page. The words
// are shared.ts's, so no two plugins say it differently.

import type { ComponentProps } from "../components.js";
import { el, richText, workspaceLink, type ElementNode, type RichPart } from "../view/index.js";
import type { Look } from "./draw.js";
import { overallLook, overallText } from "./model.js";
import { notSetUp, sentence, setUpBadge, sharedWord } from "./shared.js";

/** A link in a provider's view: always underlined in the accent colour, never the quiet kind, so it reads as one. */
export const providerLink = (href: string, text: string): ElementNode => el("ui-link", { href }, [text]);

/**
 * A section's heading in a provider's panel: the default level, which the Dashboard's slot shifts
 * under the panel's title, so every panel's headings have one size. A tab's sections use
 * `section` (draw.ts), level 3.
 */
export const panelHeading = (text: string): ElementNode => el("ui-heading", {}, [text]);

/** A sentence as a `ui-text`: trimmed, with its final full stop (`sentence`). */
export const sentenceText = (text: string, props: ComponentProps["ui-text"] = {}): ElementNode => el("ui-text", props, [sentence(text)]);

/**
 * The one status line: the state as a `ui-status` pill (its mark and tone from `look`) carrying
 * `text`; with `label`, a small quiet word before it naming whose state it is ("API status"), on
 * one row that wraps.
 */
export function statusLine(look: Look, text: string, label?: string): ElementNode {
  const pill = el("ui-status", look, [text]);
  if (label === undefined || label === "") return el("ui-row", { gap: 2, align: "center" }, [pill]);
  return el("ui-row", { gap: 2, align: "center", wrap: true }, [el("ui-text", { size: "small", emphasis: "low" }, [label]), pill]);
}

/** A status page's overall state as the status line: `allOk` when nothing is wrong, else the page's own description. */
export function overallLine(status: { indicator: string; description?: string }, allOk: string, label?: string): ElementNode {
  return statusLine(overallLook(status.indicator), overallText(status.indicator, status.description ?? "", allOk), label);
}

/** Why a CLI is not ready for the plugin: not found where granted, not granted, or blocked. */
export type CliAbsence = "missing" | "notGranted" | "blocked";

/** What the empty state of a CLI says of it; the words around are shared. */
export interface CliEmptyOptions {
  /** The view's locale. */
  locale: string;
  state: CliAbsence;
  /** The plugin's id: the link goes to its settings page, at What it may touch. */
  plugin: string;
  /** The program's granted name (`codex`), shown as `program:codex`. */
  program: string;
  /** The CLI as a sentence names it: "the Codex CLI", "Claude Code". */
  name: string;
  /** The title when it is missing or not granted: "No Codex CLI yet". */
  title: string;
  /** The empty state's icon (a Lucide name). */
  icon: string;
  /** How to install it: the command, and the page that says more. */
  install: { command: string; guide: { href: string; label: string } };
  /** The settings link's words: "Settings › Plugins › Codex". */
  settingsLabel: string;
}

/** The plugin's settings page at What it may touch, where Grant again, Detect again and Unblock are. */
export const grantsLink = (plugin: string): string => `${workspaceLink(["settings", "plugins", "plugin", plugin])}#plugin-grants`;

/** The sentence's parts: made anew at each use, so a sentence may hold one twice. */
function cliParts(o: CliEmptyOptions): Record<string, RichPart> {
  return {
    name: o.name,
    command: () => el("ui-code", {}, [o.install.command]),
    guide: () => providerLink(o.install.guide.href, o.install.guide.label),
    settings: () => providerLink(grantsLink(o.plugin), o.settingsLabel),
    item: () => el("ui-code", {}, [`program:${o.program}`]),
    program: () => el("ui-code", {}, [o.program]),
  };
}

/**
 * A CLI that is not ready for the plugin: not set up, never a failure, with the one remedy of its
 * state, in the buttons' own words (`missing`: granted but not found, install it then Detect
 * again; `notGranted`: install it then Grant again beside `program:x`; `blocked`: Unblock, then
 * Grant again), each under What it may touch on the plugin's settings page. In a tab's card, the
 * compact empty state; `short` (a panel): the "Not set up" pill and one line.
 */
export function cliEmpty(o: CliEmptyOptions, short = false): ElementNode[] {
  const words = richText(sharedWord(o.locale, short ? `cli.${o.state}Short` : `cli.${o.state}`), cliParts(o));
  if (short) return [setUpBadge(o.locale), el("ui-text", { size: "small" }, words)];
  const title = o.state === "blocked" ? sharedWord(o.locale, "cli.blockedTitle", { program: o.program }) : o.title;
  return [notSetUp({ title, icon: o.icon }, words)];
}
