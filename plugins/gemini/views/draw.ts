// What the tab and the panel draw alike: the reads of the three sources (each on its own, so one
// failing never hides the others), the overall line, a service, the sign-in's badge and advice,
// and the links. Only `ui-*` components; the words come from strings.ts.

import type { StatusState } from "@papote/plugin";
import { ask, call, el, workspaceLink, type ElementNode } from "@papote/plugin/view";
import { isAuth, isCli, isStatusRead, type GeminiAuth, type GeminiCli, type Service, type StatusRead } from "../shared/types.ts";
import { overallLook, serviceLook, type SignIn } from "./model.ts";
import type { Strings } from "./strings.ts";

/** Settings › Providers & models, where Papote's Gemini provider is set. */
export const PROVIDERS = workspaceLink(["settings", "providers"]);
/** This plugin's settings, where its permissions show the recorded `gemini` and Detect again. */
export const PLUGIN_SETTINGS = workspaceLink(["settings", "plugins", "gemini"]);
/** The status page's address, until a read says its own. */
export const STATUS_PAGE = "https://status.cloud.google.com";

/** A source as last read: reading, read, or failed with the reason. */
export type Source<T> = { state: "loading" } | { state: "ok"; value: T } | { state: "failed"; reason: string };

const OTHER = "the plugin's backend answered something else";

async function read<T>(handler: string, args: Record<string, unknown>, pick: (v: unknown) => T | undefined): Promise<Source<T>> {
  const got = await ask(handler, args, (v) => { const value = pick(v); return value === undefined ? null : { value }; }, OTHER);
  return got.ok ? { state: "ok", value: got.value.value } : { state: "failed", reason: got.reason };
}

const field = (v: unknown, key: string): unknown => (typeof v === "object" && v !== null ? (v as Record<string, unknown>)[key] : undefined);

/** The Gemini CLI's state; `refresh` runs `gemini --version` again. */
export const readCli = (refresh = false): Promise<Source<GeminiCli>> =>
  read("cli.inspect", refresh ? { refresh: true } : {}, (v) => { const c = field(v, "cli"); return isCli(c) ? c : undefined; });

/** The sign-in, from `~/.gemini`. */
export const readAuth = (): Promise<Source<GeminiAuth>> =>
  read("auth.read", {}, (v) => { const a = field(v, "auth"); return isAuth(a) ? a : undefined; });

/** The status feed; `fresh` skips the answer the backend shares for a minute. */
export const readStatus = (fresh = false): Promise<Source<StatusRead>> =>
  read("status.read", fresh ? { fresh: true } : {}, (v) => (isStatusRead(v) ? v : undefined));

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

/** What a view does with each source's answer. */
export interface Sinks {
  cli(value: Source<GeminiCli>): void;
  auth(value: Source<GeminiAuth>): void;
  status(value: Source<StatusRead>): void;
}

export interface Reader {
  /** Reads the sources; `fresh` skips the status's shared answer; `withCli` false leaves out a CLI a Look again is reading. */
  all(fresh: boolean, withCli?: boolean): Promise<void>;
  /** Reads the CLI's state; `refresh` runs `gemini --version` again. */
  cli(refresh: boolean): Promise<void>;
  auth(): Promise<void>;
}

export function reader(sinks: Sinks): Reader {
  const cli = inOrder(sinks.cli);
  const auth = inOrder(sinks.auth);
  const status = inOrder(sinks.status);
  return {
    all: async (fresh, withCli = true) => {
      await Promise.all([...(withCli ? [cli(readCli())] : []), auth(readAuth()), status(readStatus(fresh))]);
    },
    cli: (refresh) => cli(readCli(refresh)),
    auth: () => auth(readAuth()),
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

export { Region } from "@papote/plugin/view";

/** A line of small, quiet text. */
export const small = (line: string) => el("ui-text", { size: "small", emphasis: "low" }, [line]);

/** "Reading…" with a spinner. */
export const loading = (s: Strings) => el("ui-spinner", { label: s.t("reading") });

/** A failure in words (the refresher reads again by itself: no Try again). */
export const failure = (line: string) => el("ui-error-state", { title: line });

/** The overall line: a mark and words. */
export function overall(status: StatusRead["status"], s: Strings) {
  return el("ui-row", { gap: 2 }, [el("ui-status", overallLook(status.indicator), [s.word("overall", status.indicator)])]);
}

/** One service and its state, in a mark and words. */
export function service(x: Service, s: Strings) {
  return el("ui-row", { gap: 2, justify: "between", wrap: true }, [
    el("ui-text", {}, [x.name]),
    el("ui-status", serviceLook(x.status), [s.word("svc", x.status)]),
  ]);
}

/** The sign-in's badge. */
export function signInBadge(sign: SignIn, s: Strings): ElementNode {
  const looks: Record<SignIn["state"], { state: StatusState; icon?: string }> = {
    ready: { state: "succeeded" },
    signedOut: { state: "failed", icon: "lock" },
    unchecked: { state: "idle", icon: "circle-help" },
    none: { state: "warning" },
    unreadable: { state: "failed" },
  };
  return el("ui-status", looks[sign.state], [s.word("state", sign.state)]);
}

/** What the person should read about the sign-in, by its state. */
export function signInAdvice(sign: SignIn, problem: string | null, s: Strings): ElementNode {
  const command = () => el("ui-code", {}, [s.t("signInCommand")]);
  switch (sign.state) {
    case "ready": return small(s.t("readyText"));
    case "signedOut": return el("ui-text", { tone: "danger", size: "small" }, s.rich("signedOutText", { command }));
    case "unchecked": return el("ui-text", { size: "small" }, [s.t("uncheckedText")]);
    case "none": return el("ui-text", { tone: "warning", size: "small" }, s.rich("noneText", { command }));
    case "unreadable": return el("ui-text", { tone: "danger", size: "small" }, [s.t("unreadableText", { problem: problem ?? "" })]);
  }
}

/** The link to Settings › Providers & models. */
export const providersLink = (s: Strings) => el("ui-link", { href: PROVIDERS }, [s.t("providers")]);

/** The link to this plugin's permissions. */
export const pluginSettingsLink = (s: Strings) => el("ui-link", { href: PLUGIN_SETTINGS }, [s.t("pluginSettings")]);
