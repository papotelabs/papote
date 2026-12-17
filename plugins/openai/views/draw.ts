// What the tab and the panel draw alike: the reads of the two sources (each on its own, so one
// failing never hides the other), the overall line, a service, the provider's badge and key line,
// and the link to Settings. Only `ui-*` components; the words come from strings.ts.

import { ask, call, el, workspaceLink, type ElementNode } from "@papote/plugin/view";
import { isStatusRead, providerReadOf, type KeySource, type ProviderRead, type Service, type StatusRead } from "../shared/types.ts";
import { keyFrom, overallLook, overallText, providerLook, serviceLook, type ProviderState } from "./model.ts";
import type { Key, Strings } from "./strings.ts";

/** The address of Settings › Providers & models, where the OpenAI key is set. */
export const PROVIDERS = workspaceLink(["settings", "providers"]);

/** The status page's address, until a read says its own. */
export const STATUS_PAGE = "https://status.openai.com";

/** A source as last read: reading, read, or failed with the reason. */
export type Source<T> = { state: "loading" } | { state: "ok"; value: T } | { state: "failed"; reason: string };

const OTHER = "the plugin's backend answered something else";

async function read<T>(handler: string, args: Record<string, unknown>, pick: (v: unknown) => T | undefined): Promise<Source<T>> {
  const got = await ask(handler, args, (v) => { const value = pick(v); return value === undefined ? null : { value }; }, OTHER);
  return got.ok ? { state: "ok", value: got.value.value } : { state: "failed", reason: got.reason };
}

/** The provider's state; `refresh` asks Papote to look again first. */
export const readProvider = (refresh = false): Promise<Source<ProviderRead>> =>
  read("provider.inspect", refresh ? { refresh: true } : {}, providerReadOf);

/** The status page; `fresh` skips the answer the backend shares for a minute. */
export const readStatus = (fresh = false): Promise<Source<StatusRead>> =>
  read("status.read", fresh ? { fresh: true } : {}, (v) => (isStatusRead(v) ? v : undefined));

/**
 * Hands on each read's answer in the order the reads started: an answer that comes after the
 * answer of a read started later is dropped, so an older read never replaces a fresher one.
 */
export function inOrder<T>(take: (value: T) => void): (read: Promise<T>) => Promise<void> {
  let started = 0;
  let shown = 0;
  return async (pending) => {
    const mine = ++started;
    const value = await pending;
    if (mine < shown) return;
    shown = mine;
    take(value);
  };
}

/** What a view does with each source's answer. */
export interface Sinks {
  provider(value: Source<ProviderRead>): void;
  status(value: Source<StatusRead>): void;
}

/** The reads of the two sources, each in its order, for the tab and the panel alike. */
export interface Reader {
  /** Reads both; `fresh` skips the status page's shared answer; `withProvider` false leaves a Look again that runs to answer. */
  all(fresh: boolean, withProvider?: boolean): Promise<void>;
  /** Reads the provider; `refresh` asks Papote to look again first. */
  provider(refresh: boolean): Promise<void>;
}

export function reader(sinks: Sinks): Reader {
  const provider = inOrder(sinks.provider);
  const status = inOrder(sinks.status);
  return {
    all: async (fresh, withProvider = true) => {
      await Promise.all([...(withProvider ? [provider(readProvider())] : []), status(readStatus(fresh))]);
    },
    provider: (refresh) => provider(readProvider(refresh)),
  };
}

/** `statusRefreshMinutes`, or null when it could not be read. */
export async function readRefreshMinutes(): Promise<unknown> {
  try {
    return await call<unknown>("settings.read", {});
  } catch {
    return null;
  }
}

/** A box whose one child is drawn again whole: the SDK's `Region`. */
export { Region } from "@papote/plugin/view";

/** A line of small, quiet text. */
export const small = (line: string) => el("ui-text", { size: "small", emphasis: "low" }, [line]);

/** "Reading…" with a spinner. */
export const loading = (s: Strings) => el("ui-spinner", { label: s.t("reading") });

/** A failure in words, as the library's error state (the refresher reads again by itself). */
export const failure = (line: string) => el("ui-error-state", { title: line });

/** The overall line: a mark and words. */
export function overall(status: StatusRead["status"], s: Strings) {
  const look = overallLook(status.indicator);
  return el("ui-row", { gap: 2 }, [el("ui-status", look, [overallText(status.indicator, status.description, s.t("allOk"))])]);
}

/** One service and its state, in a mark and words. */
export function service(x: Service, s: Strings) {
  return el("ui-row", { gap: 2, justify: "between", wrap: true }, [
    el("ui-text", {}, [x.name]),
    el("ui-status", serviceLook(x.status), [s.word("svc", x.status)]),
  ]);
}

/** The provider's badge: its state in a mark and words. */
export const providerBadge = (state: ProviderState, s: Strings) => el("ui-status", providerLook(state), [s.word("state", state)]);

/** Where the key comes from, in words; never the key. */
export const keyText = (key: KeySource, s: Strings): string => s.t(`key.${keyFrom(key)}` as Key, { variable: key.variable });

/** The link to Settings › Providers & models. */
export function providersLink(s: Strings): ElementNode {
  return el("ui-link", { href: PROVIDERS }, [s.t("providers")]);
}

/** What to do about a missing or unreadable key: set the variable, or save one in Settings. */
export function keyHelp(key: KeySource, s: Strings): ElementNode {
  const which: Key = keyFrom(key) === "locked" ? "lockedHelp" : "noKeyHelp";
  return el("ui-text", { size: "small" }, s.rich(which, { variable: el("ui-code", {}, [key.variable]), providers: providersLink(s) }));
}
