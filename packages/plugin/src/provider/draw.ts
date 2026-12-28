// What every provider plugin's tab and panel draw and read alike: a source as last read, the
// reads of the sources (each on its own, so one failing never hides the others), and the small
// pieces of the status. Only `ui-*` components; the words come from the plugin's strings.

import type { StatusState } from "../index.js";
import { ask, call, el, type ElementNode } from "../view/index.js";
import type { Service, StatusReadOf } from "./types.js";

export { Region } from "../view/index.js";

/** The words the shared pieces need; a plugin's `Strings` has them all. */
export interface CommonStrings {
  locale: string;
  t(key: "reading" | "servicesHeading" | "svcFailed" | "svcLink", vars?: Record<string, string | number>): string;
  word(family: "svc", value: string): string;
}

/** A source as last read: reading, read, or failed with the reason. */
export type Source<T> = { state: "loading" } | { state: "ok"; value: T } | { state: "failed"; reason: string };

/** A `ui-status` look: a state and its mark. */
export type Look = { state: StatusState; icon?: string };

const OTHER = "the plugin's backend answered something else";

/**
 * Calls the backend's `handler` and checks the answer with `pick` (undefined: not what it should
 * be). Never rejects: a failure is a `failed` source with its reason. `pick` may answer null for a
 * real value ("no plan yet"), so the checked value is boxed.
 */
export async function readSource<T>(handler: string, args: Record<string, unknown>, pick: (v: unknown) => T | undefined): Promise<Source<T>> {
  const got = await ask(handler, args, (v) => { const value = pick(v); return value === undefined ? null : { value }; }, OTHER);
  return got.ok ? { state: "ok", value: got.value.value } : { state: "failed", reason: got.reason };
}

/** A field of an answer, or undefined when the answer is not an object. */
export const field = (v: unknown, key: string): unknown => (typeof v === "object" && v !== null ? (v as Record<string, unknown>)[key] : undefined);

/** The status feed (`status.read`); `fresh` skips the answer the backend shares for a minute. */
export function readStatusAs<S extends StatusReadOf>(isRead: (v: unknown) => v is S, fresh = false): Promise<Source<S>> {
  return readSource("status.read", fresh ? { fresh: true } : {}, (v) => (isRead(v) ? v : undefined));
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

/** How a plugin reads its three sources: the CLI, one more of its own, and the status feed. */
export interface ReaderReads<C, X, S> {
  cli(refresh: boolean): Promise<Source<C>>;
  extra(): Promise<Source<X>>;
  status(fresh: boolean): Promise<Source<S>>;
}

/** What a view does with each source's answer. */
export interface ReaderSinks<C, X, S> {
  cli: (value: Source<C>) => void;
  extra: (value: Source<X>) => void;
  status: (value: Source<S>) => void;
}

/** The reads of the three sources, each in its order (`inOrder`), for the tab and the panel alike. */
export interface ProviderReader {
  /** Reads the sources, each handed on as it comes; `fresh` skips the status's shared answer; `withCli` false leaves the CLI out (a Refresh is detecting it). */
  all(fresh: boolean, withCli?: boolean): Promise<void>;
  /** Reads the CLI's state; `refresh` runs its detection again. */
  cli(refresh: boolean): Promise<void>;
  /** Reads the plugin's one more source (a quota, a sign-in). */
  extra(): Promise<void>;
}

export function createReader<C, X, S>(reads: ReaderReads<C, X, S>, sinks: ReaderSinks<C, X, S>): ProviderReader {
  const cli = inOrder(sinks.cli);
  const extra = inOrder(sinks.extra);
  const status = inOrder(sinks.status);
  return {
    all: async (fresh, withCli = true) => {
      await Promise.all([...(withCli ? [cli(reads.cli(false))] : []), extra(reads.extra()), status(reads.status(fresh))]);
    },
    cli: (refresh) => cli(reads.cli(refresh)),
    extra: () => extra(reads.extra()),
  };
}

/** `statusRefreshMinutes`, or null when it could not be read. */
export async function readRefreshMinutes(): Promise<unknown> {
  try {
    return await call("settings.read", {});
  } catch {
    return null;
  }
}

/** A line of small, quiet text. */
export const small = (line: string) => el("ui-text", { size: "small", emphasis: "low" }, [line]);

/** Nothing to show yet in a card: a spinner beside the plugin's "Reading the …" (`reading`), one line so the card does not jump when it fills. */
export const loading = (s: { t(key: "reading"): string }): ElementNode => el("ui-spinner", { label: s.t("reading") });

/** A failure in words, as the library's error state (the refresher reads again by itself: no Try again). */
export const failure = (line: string) => el("ui-error-state", { title: line });

/** The overall line: a mark and words. */
export const overallRow = (look: Look, text: string) => el("ui-row", { gap: 2 }, [el("ui-status", look, [text])]);

/**
 * One service and its state, in a mark and words; `look` is the plugin's (`svc.<status>` gives the
 * words). The row does not wrap: a long name wraps inside its own space, and the state stays on
 * the first line, at the end.
 */
export function serviceRow(x: Service, s: Pick<CommonStrings, "word">, look: (status: string) => Look): ElementNode {
  return el("ui-row", { gap: 2, justify: "between", align: "start" }, [
    el("ui-text", {}, [x.name]),
    el("ui-status", look(x.status), [s.word("svc", x.status)]),
  ]);
}
