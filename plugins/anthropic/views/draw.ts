// What the tab and the panel draw alike: the reads of the two sources (each on its own, so one
// failing never hides the other), the refresh every few minutes and on a key saved or cleared, the
// provider's state and advice, a rate-limit meter and the API's status line. Only `ui-*`
// components; the words come from strings.ts.

import { ask, el, onViewEvent, poller, workspaceLink, type ElementNode } from "@papote/plugin/view";
import { KEY_EVENT, isApiRead, isStatusRead, type ApiRead, type StatusRead } from "../shared/types.ts";
import { apiStatus, serviceLook, stateLook, type LimitMeter } from "./model.ts";
import type { Strings } from "./strings.ts";

/** Where the person saves the key: this plugin's settings page. */
export const SETTINGS = workspaceLink(["settings", "plugins", "anthropic"]);
/** Settings › Providers & models, which says whether the provider found a key. */
export const PROVIDERS = workspaceLink(["settings", "providers"]);
/** Settings › Security › Secrets, where the store is unlocked. */
export const SECRETS = workspaceLink(["settings", "security", "secrets"]);
/** This plugin's tab. */
export const TAB = workspaceLink(["anthropic"]);
/** The status page's address, until a read says its own. */
export const STATUS_PAGE = "https://status.claude.com";
/** How often the views read again while shown. */
export const REFRESH_MS = 5 * 60_000;

/** A source as last read: reading, read, or failed with the reason. */
export type Source<T> = { state: "loading" } | { state: "ok"; value: T } | { state: "failed"; reason: string };

const OTHER = "the plugin's backend answered something else";

async function read<T>(handler: string, fresh: boolean, pick: (v: unknown) => T | undefined): Promise<Source<T>> {
  const got = await ask(handler, fresh ? { fresh: true } : {}, (v) => { const value = pick(v); return value === undefined ? null : { value }; }, OTHER);
  return got.ok ? { state: "ok", value: got.value.value } : { state: "failed", reason: got.reason };
}

/** Hands on each read's answer in the order the reads started: an overtaken answer is dropped. */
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
  api(value: Source<ApiRead>): void;
  status(value: Source<StatusRead>): void;
}

/** Reads both sources, each handed on as it comes; `fresh` skips the backend's shared answer. */
export function reader(sinks: Sinks): { all(fresh: boolean): Promise<void>; api(fresh: boolean): Promise<void> } {
  const api = inOrder(sinks.api);
  const status = inOrder(sinks.status);
  const readApi = (fresh: boolean) => api(read("api.read", fresh, (v) => (isApiRead(v) ? v : undefined)));
  return {
    all: async (fresh) => { await Promise.all([readApi(fresh), status(read("status.read", fresh, (v) => (isStatusRead(v) ? v : undefined)))]); },
    api: readApi,
  };
}

/** Reads again every few minutes while shown, and the API at once when the key is saved or cleared. */
export function startRefresh(tick: () => Promise<void>, keyChanged: () => Promise<void>): void {
  const poll = poller<void>({
    read: tick,
    onAnswer: () => undefined,
    onError: (e) => { console.error("anthropic: the refresh failed", e); },
    everyMs: () => REFRESH_MS,
    readOnStart: false,
  });
  poll.start();
  onViewEvent(KEY_EVENT, () => { void keyChanged(); });
}

/** A box whose one child is drawn again whole: the SDK's `Region`. */
export { Region } from "@papote/plugin/view";

/** A line of small, quiet text. */
export const small = (line: string) => el("ui-text", { size: "small", emphasis: "low" }, [line]);

/** "Reading…" with a spinner. */
export const loading = (s: Strings) => el("ui-spinner", { label: s.t("reading") });

/** A failure in words, as the library's error state. */
export const failure = (line: string) => el("ui-error-state", { title: line });

const link = (href: string, text: string) => el("ui-link", { href }, [text]);

/** The provider's state, as a mark and words. */
export const stateBadge = (read: ApiRead, s: Strings) => el("ui-status", stateLook(read.state), [s.word("state", read.state)]);

/** What the person should read under the state: what it means and what to do. */
export function advice(read: ApiRead, s: Strings): ElementNode {
  const settings = link(SETTINGS, s.t("settings"));
  const problem = read.problem ?? "";
  switch (read.state) {
    case "configured":
      return small(s.t("configuredText"));
    case "rejected":
      return el("ui-text", { tone: "danger" }, s.rich("rejectedText", { settings }, { problem }));
    case "locked":
      return el("ui-text", { tone: "warning" }, s.rich("lockedText", { secrets: link(SECRETS, s.t("secretsPage")) }));
    case "environment":
      return el("ui-text", { size: "small" }, s.rich("environmentText", { settings }));
    case "notConfigured":
      return el("ui-text", { size: "small" }, s.rich(read.apiKey === "unknown" ? "unknownKeyText" : "missingText", { settings, providers: link(PROVIDERS, s.t("providers")) }));
    default:
      return el("ui-text", { tone: "warning" }, [s.t("unknownText", { problem })]);
  }
}

/** Why the limits and the models are not shown: the key comes from the environment, or none is accepted. */
export const needKey = (read: ApiRead, s: Strings) => small(s.t(read.state === "environment" ? "limitsNeedStored" : "limitsNeedKey"));

/** The same for the panel's limits, which have no heading over them: the sentence names its subject. */
export const panelNeedKey = (read: ApiRead, s: Strings) => small(s.t(read.state === "environment" ? "panelLimitsNeedStored" : "panelLimitsNeedKey"));

/** The panel's pointer when no key is found: where to set one, as the key-based providers' panels say it. */
export const setKeyLine = (s: Strings) => el("ui-text", { size: "small" }, s.rich("setKey", { settings: link(SETTINGS, s.t("pluginSettings")) }));

/** One kind of rate limit: the meter when its share is known, else its figures in words. */
export function limitMeter(m: LimitMeter, s: Strings): ElementNode {
  const name = s.word("kind", m.kind);
  let figure = s.t("noFigure");
  if (m.remaining !== null && m.limit !== null) figure = s.t("remainingOf", { remaining: s.count(m.remaining), limit: s.count(m.limit) });
  else if (m.remaining !== null) figure = s.t("remainingOnly", { remaining: s.count(m.remaining) });
  const head = m.left === null
    ? el("ui-row", { gap: 2, justify: "between" }, [el("ui-text", { emphasis: "high" }, [name]), el("ui-text", {}, [figure])])
    : el("ui-meter", { label: name, value: Math.round(m.left * 100), max: 100, tone: m.tone, text: figure });
  const parts: ElementNode[] = [head];
  if (m.resetAt !== null) parts.push(small(s.t("resetsAt", { time: s.time(m.resetAt) })));
  return el("ui-stack", { gap: 1 }, parts);
}

/** The API's own state in one line: its service on the status page, else the overall indicator. */
export function apiLine(st: StatusRead["status"], s: Strings): ElementNode {
  const state = apiStatus(st.api, st.indicator);
  return el("ui-status", serviceLook(state), [state === "operational" && st.indicator === "none" ? s.t("allOk") : s.word("svc", state)]);
}

/** The same line named, for the panel, where no heading says whose state it is: "API status" before it, on one row that wraps. */
export const namedApiLine = (st: StatusRead["status"], s: Strings) =>
  el("ui-row", { gap: 2, align: "center", wrap: true }, [small(s.t("svcHeading")), apiLine(st, s)]);
