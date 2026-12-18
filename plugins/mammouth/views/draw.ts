// What the tab and the panel draw alike: the read of the provider's state (an older answer never
// replacing a fresher one), the state and key badges, the advice on the key, the links. Only
// `ui-*` components; the words come from strings.ts.

import { ask, el, workspaceLink, type ElementNode } from "@papote/plugin/view";
import { statusOf, type ProviderPluginStatus } from "../shared/types.ts";
import { hasKey, keyLook, keyRefused, stateLook } from "./model.ts";
import type { Strings } from "./strings.ts";

/** Settings › Providers & models, where the default provider and the tiers are set. */
export const PROVIDERS = workspaceLink(["settings", "providers"]);
/** The plugin's settings page, where the API key is typed. */
export const PLUGIN_SETTINGS = workspaceLink(["settings", "plugins", "plugin", "mammouth"]);
/** This plugin's tab. */
export const TAB = workspaceLink(["mammouth"]);
/** Mammouth's API documentation, opened outside: a plain link, no frame. */
export const DOCS = "https://info.mammouth.ai/docs/api-quick-start/";
/** Where a Mammouth account makes its API keys, opened outside. */
export const ACCOUNT = "https://mammouth.ai/app/account/settings/api";

/** A source as last read: reading, read, or failed with the reason. */
export type Source<T> = { state: "loading" } | { state: "ok"; value: T } | { state: "failed"; reason: string };

const OTHER = "the plugin's backend answered something else";

/** The provider's state; `refresh` runs the providers' Detect first. */
export async function readStatus(refresh = false): Promise<Source<ProviderPluginStatus>> {
  const got = await ask("status.read", refresh ? { refresh: true } : {}, (v) => {
    const status = typeof v === "object" && v !== null ? statusOf((v as Record<string, unknown>).status) : undefined;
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

/** A failure in words, as the library's error state. */
export const failure = (line: string) => el("ui-error-state", { title: line });

/** The provider's state as a badge. */
export function stateBadge(st: ProviderPluginStatus, s: Strings): ElementNode {
  return el("ui-status", stateLook(st.state), [s.word("state", st.state)]);
}

/** Where the key was found as a badge, and whether Mammouth refused it: never the key. */
export function keyBadge(st: ProviderPluginStatus, s: Strings): ElementNode {
  const refused = keyRefused(st);
  const word = !refused ? st.key.found : hasKey(st) ? `refused.${st.key.found}` : "refused";
  return el("ui-status", keyLook(st.key.found, refused), [s.word("key", word, { variable: st.key.variable })]);
}

/** Made anew at each use, so a sentence may name the variable more than once. */
const variable = (st: ProviderPluginStatus) => () => el("ui-code", {}, [st.key.variable]);
const settingsLink = (s: Strings) => el("ui-link", { href: PLUGIN_SETTINGS }, [s.t("pluginSettings")]);
const accountLink = (s: Strings) => el("ui-link", { href: ACCOUNT }, [s.t("accountPage")]);
export const providersLink = (s: Strings) => el("ui-link", { href: PROVIDERS }, [s.t("providers")]);

/** Where to replace a key Mammouth refused (where it was found, else either place) and where to make a new one. */
function refusedAdvice(st: ProviderPluginStatus, s: Strings): ElementNode[] {
  const parts = { variable: variable(st), settings: settingsLink(s) };
  const key = st.key.found === "env" ? "keyRefusedEnvText" : st.key.found === "secret" ? "keyRefusedSecretText" : "keyRefusedText";
  return [
    el("ui-text", { size: "small", tone: "danger" }, s.rich(key, parts)),
    el("ui-text", { size: "small", emphasis: "low" }, s.rich("keyNewText", { account: accountLink(s) })),
  ];
}

/** What the person should read under the key's badge: where it comes from, or where to set or replace one and get one. */
export function keyAdvice(st: ProviderPluginStatus, s: Strings): ElementNode[] {
  if (keyRefused(st)) return refusedAdvice(st, s);
  const parts = { variable: variable(st), settings: settingsLink(s) };
  const getOne = el("ui-text", { size: "small", emphasis: "low" }, s.rich("keyGetText", { account: accountLink(s) }));
  switch (st.key.found) {
    case "env": return [el("ui-text", { size: "small", emphasis: "low" }, s.rich("keyEnvText", parts))];
    case "secret": return [el("ui-text", { size: "small", emphasis: "low" }, s.rich("keySecretText", { settings: settingsLink(s) }))];
    case "locked": return [el("ui-text", { size: "small", tone: "warning" }, s.rich("keyLockedText", { variable: variable(st) }))];
    default: return [el("ui-text", { size: "small" }, s.rich("keyNoneText", parts)), getOne];
  }
}

/** The short pointer of the panel: where to replace a refused key or set a missing one; null when the key is fine. */
export function keyLine(st: ProviderPluginStatus, s: Strings): ElementNode | null {
  if (keyRefused(st)) {
    const key = st.key.found === "env" ? "replaceKeyEnv" : st.key.found === "secret" ? "replaceKeySecret" : "replaceKey";
    return el("ui-text", { size: "small", tone: "danger" }, s.rich(key, { variable: variable(st), settings: settingsLink(s), account: accountLink(s) }));
  }
  if (hasKey(st)) return null;
  return el("ui-text", { size: "small" }, s.rich("setKey", { settings: settingsLink(s) }));
}
