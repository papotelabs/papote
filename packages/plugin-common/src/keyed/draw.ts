// What the tab and the panel draw alike: the read of the provider's state (an older answer never
// replacing a fresher one), the state and key badges, the advice on the key, the links. Only
// `ui-*` components; the words come from strings.ts, the plugin's links from its `KeyedProvider`,
// and what every provider tab says alike from `@papote/plugin/provider`.

import { sandboxRefusal } from "@papote/plugin";
import { notLoadedPart, notSetUp, providersLink as providers, retryAction, sentence, setUpBadge, tellRead, type FailedPlace } from "@papote/plugin/provider";
import { ask, el, notLoadedPage, workspaceLink, type ElementNode, type RichPart } from "@papote/plugin/view";
import type { KeyedProvider } from "./plugin.ts";
import { statusOf, type ProviderPluginStatus } from "./types.ts";
import { hasKey, keyLook, keyRefused, stateLook } from "./model.ts";
import type { Strings } from "./strings.ts";

export { sentence, updatedLine } from "@papote/plugin/provider";

/** The plugin's settings page, where the API key is typed. */
export const settingsHref = (plugin: KeyedProvider): string => workspaceLink(["settings", "plugins", "plugin", plugin.id]);

/** A source as last read: reading, read, or failed with the reason. */
export type Source<T> = { state: "loading" } | { state: "ok"; value: T } | { state: "failed"; reason: string };

const OTHER = "the plugin's backend answered something else";

/** The state of `plugin`'s provider; `refresh` runs the providers' Detect first. */
export async function readStatus(plugin: KeyedProvider, refresh = false): Promise<Source<ProviderPluginStatus>> {
  const got = await ask("status.read", refresh ? { refresh: true } : {}, (v) => {
    const status = typeof v === "object" && v !== null ? statusOf((v as Record<string, unknown>).status, plugin) : undefined;
    return status ?? null;
  }, OTHER);
  return got.ok ? { state: "ok", value: got.value } : { state: "failed", reason: got.reason };
}

/**
 * Hands on each read's answer in the order the reads started: an answer that comes after the
 * answer of a read started later is dropped, so an older read never replaces a fresher one.
 */
export function inOrder<T>(take: (value: T) => void): (read: Promise<T>) => Promise<void> {
  let started = 0;
  let shown = 0;
  return async (read) => {
    const mine = ++started;
    const value = await read;
    if (mine < shown) return;
    shown = mine;
    take(value);
  };
}

/** A box whose one child is drawn again whole: the SDK's `Region`. */
export { Region } from "@papote/plugin/view";

/** A line of small, quiet text. */
export const small = (line: string) => el("ui-text", { size: "small", emphasis: "low" }, [line]);

/** "Reading…" with a spinner. */
export const loading = (s: Strings) => el("ui-spinner", { label: s.t("reading") });

/** A failure in words, as the library's error state. Retired: the tab and the panel draw `failedPlace`; kept until no plugin draws it. */
export const failure = (line: string) => el("ui-error-state", { title: line });

/** Where the read of the provider's state is told: its toast's id, what is missing, Retry. */
const statePlace = (s: Strings, retry: () => void): FailedPlace => ({
  id: `read:${s.plugin.id}-state`, what: s.t("notLoaded"), retry, locale: s.locale, plugin: s.plugin.id, pluginName: s.plugin.name,
});

/**
 * The provider's state when its read failed: the toast in `failed`'s words with Retry (once, until
 * it changes or the person asks again), and in its place the muted "Provider state not loaded"
 * with Retry; `page`: the tab's whole body, as an empty state. A host the sandbox refused is no
 * toast unless the person asked (Retry, Refresh); in its place, muted, where to allow it, with Retry.
 */
export function failedPlace(s: Strings, reason: string, retry: () => void, page = false): ElementNode {
  const place = statePlace(s, retry);
  tellRead(place, sentence(s.t("failed", { reason })), reason);
  return page && sandboxRefusal(reason) === null ? notLoadedPage(s.t("notLoaded"), retryAction(place)) : notLoadedPart(place, reason);
}

/** The read of the provider's state worked: its next failure is a new one. */
export function readWorked(s: Strings): void {
  tellRead(statePlace(s, () => undefined), null);
}

/**
 * The provider's state as a badge, in the words every provider tab shares: "No key found" when no
 * key was found anywhere, else "Not set up" (a key refused or locked keeps its own key badge).
 */
export function stateBadge(st: ProviderPluginStatus, s: Strings): ElementNode {
  if (st.state === "not-configured") return st.key.found === "none" && !keyRefused(st) ? setUpBadge(s.locale, "noKey") : setUpBadge(s.locale);
  return el("ui-status", stateLook(st.state), [s.word("state", st.state)]);
}

/**
 * Where the key was found as a badge, and whether the provider refused it: never the key. None
 * for a missing key: the provider's badge says no key was found, and one fact has one badge.
 */
export function keyBadge(st: ProviderPluginStatus, s: Strings): ElementNode | null {
  const refused = keyRefused(st);
  if (!refused && st.key.found === "none") return null;
  const word = !refused ? st.key.found : hasKey(st) ? `refused.${st.key.found}` : "refused";
  return el("ui-status", keyLook(st.key.found, refused), [s.word("key", word, { variable: st.key.variable })]);
}

/** Made anew at each use, so a sentence may name the variable more than once. */
const variable = (st: ProviderPluginStatus) => () => el("ui-code", {}, [st.key.variable]);
const settingsLink = (s: Strings) => el("ui-link", { href: settingsHref(s.plugin) }, [s.t("pluginSettings")]);
export const providersLink = (s: Strings) => providers(s.locale);

/** The link to where an account makes its keys, as a sentence's `{account}`; nothing for a plugin that names no such place. */
function accountPart(s: Strings): Record<string, RichPart> {
  const href = s.plugin.account;
  return href === undefined ? {} : { account: el("ui-link", { href }, [s.t("accountPage")]) };
}

/** Where to replace a key the provider refused (where it was found, else either place), and where to make a new one. */
function refusedAdvice(st: ProviderPluginStatus, s: Strings): ElementNode[] {
  const parts = { variable: variable(st), settings: settingsLink(s) };
  const key = st.key.found === "env" ? "keyRefusedEnvText" : st.key.found === "secret" ? "keyRefusedSecretText" : "keyRefusedText";
  const more = s.plugin.account === undefined ? [] : [el("ui-text", { size: "small", emphasis: "low" }, s.rich("keyNewText", accountPart(s)))];
  return [el("ui-text", { size: "small", tone: "danger" }, s.rich(key, parts)), ...more];
}

/**
 * What the person should read in the API key card: where the key comes from, or where to replace
 * one. A missing key is not set up, never a failure: one sentence says what to do, with its links
 * (the page where a key is made too, for a plugin that names it).
 */
export function keyAdvice(st: ProviderPluginStatus, s: Strings): ElementNode[] {
  if (keyRefused(st)) return refusedAdvice(st, s);
  const parts = { variable: variable(st), settings: settingsLink(s) };
  switch (st.key.found) {
    case "env": return [el("ui-text", { size: "small", emphasis: "low" }, s.rich("keyEnvText", parts))];
    case "secret": return [el("ui-text", { size: "small", emphasis: "low" }, s.rich("keySecretText", { settings: settingsLink(s) }))];
    case "locked": return [el("ui-text", { size: "small", tone: "warning" }, s.rich("keyLockedText", { variable: variable(st) }))];
    default: return [notSetUp({ title: s.t("keyNoneTitle"), icon: "key-round" }, s.rich("keyNoneText", { ...parts, ...accountPart(s) }))];
  }
}

/** The short pointer of the panel: where to replace a refused key or set a missing one; null when the key is fine. */
export function keyLine(st: ProviderPluginStatus, s: Strings): ElementNode | null {
  if (keyRefused(st)) {
    const key = st.key.found === "env" ? "replaceKeyEnv" : st.key.found === "secret" ? "replaceKeySecret" : "replaceKey";
    return el("ui-text", { size: "small", tone: "danger" }, s.rich(key, { variable: variable(st), settings: settingsLink(s), ...accountPart(s) }));
  }
  if (hasKey(st)) return null;
  return el("ui-text", { size: "small" }, s.rich("setKey", { settings: settingsLink(s) }));
}
