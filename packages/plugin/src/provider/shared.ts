// What every provider tab says in the same words and draws the same way, whoever draws it: the
// CLI providers through tab.ts, the key-based ones through `@papote/plugin-common/keyed`, and
// Anthropic and Ollama in their own views. "Updated {time}", the link to the providers' settings,
// a state that is not set up, a backend's sentence. The words are here and not in each plugin's
// catalogue, so they cannot differ; English until Papote gives plugins catalogues, while the
// times follow the locale.

import { catalogue, el, formats, workspaceLink, type Child, type ElementNode, type Formats, type Words } from "../view/index.js";

const EN = {
  updated: "Updated {time}",
  notSetUp: "Not set up",
  noKey: "No key found",
  providers: "Settings › Agents & models › Providers",
  retry: "Retry",
  // A place whose read failed, when its view names none of its own; the failure itself is a toast.
  notLoaded: "Not loaded",
  statusNotLoaded: "Service status not loaded",
  // A read the sandbox refused, the host not granted (failed.ts): what to do, never a failure.
  "refused.notGranted": "{plugin} is not allowed to reach {host}. To allow it, press Grant again beside it under What it may touch in {settings}.",
  "refused.blocked": "{plugin} is blocked from reaching {host}. To allow it, press Unblock beside it, then Grant again, under What it may touch in {settings}.",
  "refused.notGrantedPlain": "This plugin is not allowed to reach {host}. To allow it, press Grant again beside it under What it may touch on the plugin's settings page.",
  "refused.blockedPlain": "This plugin is blocked from reaching {host}. To allow it, press Unblock beside it, then Grant again, under What it may touch on the plugin's settings page.",
  pluginSettings: "Settings › Plugins › {plugin}",
  // A CLI that is not ready for the plugin (cliEmpty, layout.ts), by its state; the buttons as the plugin's settings page names them.
  "cli.blockedTitle": "The {program} program is blocked",
  "cli.missing": "Install {name} with {command} (see {guide}), then press Detect again, under What it may touch in {settings}, and Refresh here.",
  "cli.notGranted": "Install {name} with {command} (see {guide}), then press Grant again beside {item}, under What it may touch in {settings}, and Refresh here.",
  "cli.blocked": "This plugin may not run {program}: press Unblock beside {item}, then Grant again, under What it may touch in {settings}, and Refresh here.",
  "cli.missingShort": "Install {name}, then press Detect again, under What it may touch in {settings}.",
  "cli.notGrantedShort": "Install {name}, then press Grant again beside {item}, under What it may touch in {settings}.",
  "cli.blockedShort": "Press Unblock beside {item}, then Grant again, under What it may touch in {settings}.",
} as const;

/** A word every provider view says alike. */
export type SharedWord = keyof typeof EN;

const words = catalogue<SharedWord>(EN);
let last: { locale: string; words: Words<SharedWord>; formats: Formats } | null = null;

/** The shared words and the SDK's formatters of `locale`, made once for the locale in use. */
function of(locale: string): { words: Words<SharedWord>; formats: Formats } {
  if (last?.locale !== locale) last = { locale, words: words(locale), formats: formats(locale) };
  return last;
}

export const sharedWord = (locale: string, key: SharedWord, vars?: Record<string, string | number>): string => of(locale).words.t(key, vars);

/** Settings › Agents & models › Providers, where the providers are detected and the default one is chosen. */
export const PROVIDERS = workspaceLink(["settings", "agents", "providers"]);

/** The link to it, named as the app names the page. */
export const providersLink = (locale: string): ElementNode => el("ui-link", { href: PROVIDERS }, [sharedWord(locale, "providers")]);

/** "Updated 14:49", the weekday or the date before the time when it was not today; never seconds. */
export function updatedText(locale: string, at: number, now = Date.now()): string {
  const { words: w, formats: f } = of(locale);
  return w.t("updated", { time: f.when(at, now) });
}

/** The header's one time, beside the subtitle (in `ui-page-meta`): when what the tab shows was read; empty before (`at` null). */
export const updatedLine = (locale: string, at: number | null, now = Date.now()): ElementNode =>
  el("ui-text", { size: "small", emphasis: "low" }, [at === null ? "" : updatedText(locale, at, now)]);

/** A backend's sentence as a sentence: trimmed, with a final full stop unless it ends one already. */
export function sentence(text: string): string {
  const t = text.trim();
  return t === "" || /[.!?…]$/.test(t) ? t : `${t}.`;
}

/**
 * The one pill of what is not set up, a state to act on, never a failure: "Not set up" (`notSetUp`,
 * the default), or "No key found" (`noKey`) where the key is what is missing.
 */
export function setUpBadge(locale: string, what: "notSetUp" | "noKey" = "notSetUp"): ElementNode {
  return el("ui-status", what === "noKey" ? { state: "warning", icon: "key-round" } : { state: "warning" }, [sharedWord(locale, what)]);
}

/** The badge of what is not set up: `setUpBadge(locale)`. */
export const notSetUpBadge = (locale: string): ElementNode => setUpBadge(locale);

/**
 * What is not set up (no key, a CLI not installed, signed out), in place of a card's or a tab's
 * content: an icon, what is missing, and `todo`, one sentence saying what to do, with its links
 * (a `rich` sentence's children). No danger tone, no toast. Compact (`ui-empty`'s `compact`): it
 * sits inside a card or a panel, never alone in a tab.
 */
export function notSetUp(o: { title: string; icon: string }, todo: readonly Child[]): ElementNode {
  return el("ui-empty", { title: o.title, icon: o.icon, compact: true }, [el("ui-text", { size: "small" }, [...todo])]);
}
