// What the tab and the panel draw alike: the read of the backend's one handler, the reads on a
// timer, the server's badge and what to do when it is not up. Only `ui-*` components; the words
// come from strings.ts, and what every provider tab says alike ("Updated …", "Not set up") from
// `@papote/plugin/provider`.

import { loading as reading, notLoadedPart, notSetUp, notSetUpBadge, providerLink, sentence, tellRead, type FailedPlace } from "@papote/plugin/provider";
import { ask, el, poller, type ElementNode, type Poller } from "@papote/plugin/view";
import { stateOf, type OllamaState } from "../shared/types.ts";
import { REFRESH_MS, serverLook } from "./model.ts";
import type { Key, Strings } from "./strings.ts";

export { sentence, updatedLine } from "@papote/plugin/provider";

/** Where Ollama is downloaded, for a computer that has none. */
export const DOWNLOAD = "https://ollama.com/download";
/** The state as last read: reading, read, or the call failed with the reason. */
export type Source = { state: "loading" } | { state: "ok"; value: OllamaState } | { state: "failed"; reason: string };

const OTHER = "the plugin's backend answered something else";

/** Ollama's state, from `state.read`; never rejects. */
export async function readState(): Promise<Source> {
  const got = await ask("state.read", {}, stateOf, OTHER);
  return got.ok ? { state: "ok", value: got.value } : { state: "failed", reason: got.reason };
}

/**
 * Reads at once, then every `REFRESH_MS` while the view is shown (the SDK's poller: never two
 * reads at once, an overtaken answer dropped, a read at once when shown again).
 */
export function startReading(take: (source: Source) => void, read: () => Promise<Source> = readState): Poller {
  const poll = poller<Source>({ read, onAnswer: take, everyMs: REFRESH_MS });
  poll.start();
  return poll;
}

/** A box whose one child is drawn again whole: the SDK's `Region`. */
export { Region } from "@papote/plugin/view";

/** A line of small, quiet text. */
export const small = (line: string) => el("ui-text", { size: "small", emphasis: "low" }, [line]);

/** Nothing to show yet: a spinner beside what is read (`key`). */
export const loading = (s: Strings, key: Key) => reading({ t: () => s.t(key) });

/** A part of the answer that could not be read: Ollama's whole state, the models loaded now, or the local models. */
export type Part = "state" | "running" | "models";

/** Where the failed read of `part` is told, in the tab and the panel alike (one toast for both); Retry reads again (`retry`). */
export const partPlace = (s: Strings, part: Part, retry: () => void): FailedPlace => ({
  id: `read:${part}`, what: s.t(`${part}NotLoaded`), locale: s.locale, plugin: "ollama", pluginName: s.t("title"), retry,
});

/**
 * The read of `place` failed: `failure` (the toast's words, `reason` the backend's) told once
 * until it changes or the person asks again, and the muted "… not loaded" with Retry to draw in
 * its place.
 */
export function failedPart(place: FailedPlace, failure: string, reason?: string): ElementNode {
  tellRead(place, sentence(failure), reason);
  return notLoadedPart(place, reason);
}

/** The read of `place` worked: its next failure is a new one. */
export const readPart = (place: FailedPlace): void => tellRead(place, null);

/** The server's badge: Running, Blocked or Not Ollama; "Not set up", as every provider tab says it, when nothing answers. */
export function serverBadge(st: OllamaState, s: Strings): ElementNode {
  if (st.server === "down") return notSetUpBadge(s.locale);
  const look = serverLook(st.server);
  return el("ui-status", { state: look.state }, [s.t(look.word)]);
}

/**
 * What the person reads when the server is not up: what is wrong and what to do; none when up.
 * Nothing answering (not running, or not installed) is not set up, never a failure: how to start
 * it and where to get it, in place of the card's content, or in one line for the panel (`short`).
 */
export function serverProblem(st: OllamaState, s: Strings, opts: { short: boolean }): ElementNode[] {
  const reason = st.reason ?? s.t("unknown");
  if (st.server === "down") {
    const parts = { command: () => el("ui-code", {}, [s.t("serveCommand")]), download: providerLink(DOWNLOAD, s.t("download")) };
    if (opts.short) return [el("ui-text", { size: "small" }, s.rich("downShort", parts))];
    return [notSetUp({ title: s.t("downTitle"), icon: "cpu" }, s.rich("downHelp", parts, { url: st.url }))];
  }
  if (st.server === "refused") return [el("ui-text", { tone: "danger" }, [sentence(s.t("refusedText", { url: st.url, reason }))])];
  if (st.server === "error") return [el("ui-text", { tone: "warning" }, [sentence(s.t("errorText", { url: st.url, reason }))])];
  return [];
}
