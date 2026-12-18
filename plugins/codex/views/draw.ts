// What the tab and the panel draw alike: a region that is redrawn whole, the reads of the two
// sources (each on its own, so one failing never hides the other), the overall line, a service,
// the sign-in help and the usage limits' note. Only `ui-*` components; the words come from
// strings.ts.

import { ask, call, el, workspaceLink } from "@papote/plugin/view";
import { cliOf, isStatusRead, type CodexCli, type Service, type StatusRead } from "../shared/types.ts";
import { overallLook, overallText, serviceLook } from "./model.ts";
import type { Strings } from "./strings.ts";

/** The address of Settings › Providers & models (the Codex provider's page). */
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

const field = (v: unknown, key: string): unknown => (typeof v === "object" && v !== null ? (v as Record<string, unknown>)[key] : undefined);

/** The Codex CLI's state; `refresh` runs `codex --version` again. */
export const readCli = (refresh = false): Promise<Source<CodexCli>> =>
  read("cli.inspect", refresh ? { refresh: true } : {}, (v) => cliOf(field(v, "cli")));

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
  cli(value: Source<CodexCli>): void;
  status(value: Source<StatusRead>): void;
}

/** The reads of the two sources, each in its order (`inOrder`), for the tab and the panel alike. */
export interface Reader {
  /** Reads both, each handed on as it comes; `fresh` skips the status page's shared answer. `withCli` false leaves the CLI to a Look again that runs. */
  all(fresh: boolean, withCli?: boolean): Promise<void>;
  /** Reads the CLI's state; `refresh` runs `codex --version` again. */
  cli(refresh: boolean): Promise<void>;
}

export function reader(sinks: Sinks): Reader {
  const cli = inOrder(sinks.cli);
  const status = inOrder(sinks.status);
  return {
    all: async (fresh, withCli = true) => {
      await Promise.all([...(withCli ? [cli(readCli())] : []), status(readStatus(fresh))]);
    },
    cli: (refresh) => cli(readCli(refresh)),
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

/** A failure in words, as the library's error state (the refresher reads again by itself: no Try again). */
export const failure = (line: string) => el("ui-error-state", { title: line });

/** The overall line: a mark and words. */
export function overall(status: StatusRead["status"], s: Strings) {
  const look = overallLook(status.indicator);
  return el("ui-row", { gap: 2 }, [el("ui-status", look, [overallText(status.indicator, status.description, s)])]);
}

/** One service and its state, in a mark and words. */
export function service(x: Service, s: Strings) {
  return el("ui-row", { gap: 2, justify: "between", wrap: true }, [
    el("ui-text", {}, [x.name]),
    el("ui-status", serviceLook(x.status), [s.word("svc", x.status)]),
  ]);
}

/** "Run codex login in a terminal, then press Detect in Settings › Providers & models." */
export function signInHelp(s: Strings) {
  return el("ui-text", { size: "small" }, s.rich("signIn", {
    command: el("ui-code", {}, [s.t("signInCommand")]),
    providers: providersLink(s),
  }));
}

/** The link to Settings › Providers & models, where the Codex provider is set. */
export function providersLink(s: Strings) {
  return el("ui-link", { href: PROVIDERS }, [s.t("providers")]);
}

/** That the CLI reports no plan and no usage limits, and where Codex shows them. */
export function limitsNote(s: Strings) {
  return el("ui-stack", { gap: 1 }, [
    el("ui-text", {}, s.rich("limitsNone", { command: el("ui-code", {}, [s.t("limitsCommand")]) })),
    small(s.t("limitsWhere")),
  ]);
}
