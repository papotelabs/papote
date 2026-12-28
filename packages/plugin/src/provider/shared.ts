// What every provider tab says in the same words and draws the same way, whoever draws it: the
// CLI providers through tab.ts, the key-based ones through `@papote/plugin-common/keyed`, and
// Codex, Anthropic and Ollama in their own views. Refresh, "Updated {time}", the link to the
// providers' settings, a state that is not set up, a backend's sentence. The words are here and
// not in each plugin's catalogue, so they cannot differ; English until Papote gives plugins
// catalogues, while the times follow the locale.

import { catalogue, el, formats, workspaceLink, type Child, type ElementNode, type Formats, type ToolbarItem, type Words } from "../view/index.js";

const EN = {
  refresh: "Refresh",
  updated: "Updated {time}",
  notSetUp: "Not set up",
  providers: "Settings › Agents & models › Providers",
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

export const sharedWord = (locale: string, key: SharedWord): string => of(locale).words.t(key);

/** Settings › Agents & models › Providers, where the providers are detected and the default one is chosen. */
export const PROVIDERS = workspaceLink(["settings", "agents", "providers"]);

/** The link to it, named as the app names the page. */
export const providersLink = (locale: string): ElementNode => el("ui-link", { href: PROVIDERS }, [sharedWord(locale, "providers")]);

/** The header's one action: Refresh, which reads everything again; disabled while it runs. */
export const refreshItems = (s: { locale: string }, busy: boolean): ToolbarItem[] => [
  { key: "refresh", label: sharedWord(s.locale, "refresh"), icon: "refresh-cw", ...(busy ? { disabled: true } : {}) },
];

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

/** The badge of what is not set up: a state to act on, never a failure. */
export const notSetUpBadge = (locale: string): ElementNode => el("ui-status", { state: "warning" }, [sharedWord(locale, "notSetUp")]);

/**
 * What is not set up (no key, a CLI not installed, signed out), in place of a card's or a tab's
 * content: an icon, what is missing, and `todo`, one sentence saying what to do, with its links
 * (a `rich` sentence's children). No danger tone, no toast.
 */
export function notSetUp(o: { title: string; icon: string }, todo: readonly Child[]): ElementNode {
  return el("ui-empty", { title: o.title, icon: o.icon }, [el("ui-text", { size: "small" }, [...todo])]);
}
