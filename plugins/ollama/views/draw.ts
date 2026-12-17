// What the tab and the panel draw alike: the read of the backend's one handler, the reads on a
// timer, the server's badge and what to do when it is not up. Only `ui-*` components; the words
// come from strings.ts.

import { ask, el, poller, type ElementNode, type Poller } from "@papote/plugin/view";
import { stateOf, type OllamaState } from "../shared/types.ts";
import { REFRESH_MS, serverLook } from "./model.ts";
import type { Strings } from "./strings.ts";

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
export function startReading(take: (source: Source) => void): Poller {
  const poll = poller<Source>({ read: readState, onAnswer: take, everyMs: REFRESH_MS });
  poll.start();
  return poll;
}

/** A box whose one child is drawn again whole: the SDK's `Region`. */
export { Region } from "@papote/plugin/view";

/** A line of small, quiet text. */
export const small = (line: string) => el("ui-text", { size: "small", emphasis: "low" }, [line]);

/** "Reading…" with a spinner. */
export const loading = (s: Strings) => el("ui-spinner", { label: s.t("reading") });

/** A failure in words, as the library's error state (the poller reads again by itself). */
export const failure = (line: string) => el("ui-error-state", { title: line });

/** The server's badge: Running, Not running, Blocked or Not Ollama. */
export function serverBadge(st: OllamaState, s: Strings): ElementNode {
  const look = serverLook(st.server);
  return el("ui-status", { state: look.state }, [s.t(look.word)]);
}

/** What the person reads when the server is not up: what is wrong and what to do; none when up. */
export function serverProblem(st: OllamaState, s: Strings, opts: { short: boolean }): ElementNode[] {
  const reason = st.reason ?? s.t("unknown");
  if (st.server === "down") {
    const help = el("ui-text", { size: "small" }, s.rich("downHelp", { command: el("ui-code", {}, [s.t("serveCommand")]) }, { url: st.url }));
    const parts: ElementNode[] = [el("ui-text", { tone: "danger" }, [s.t("downText")]), help];
    if (!opts.short) parts.push(small(s.t("reasonLine", { reason })));
    return parts;
  }
  if (st.server === "refused") return [el("ui-text", { tone: "danger" }, [s.t("refusedText", { url: st.url, reason })])];
  if (st.server === "error") return [el("ui-text", { tone: "warning" }, [s.t("errorText", { url: st.url, reason })])];
  return [];
}
