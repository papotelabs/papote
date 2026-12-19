// The lines the Dashboard panels share around their rows: the notice (reading the first answers,
// or why a read failed), the alert callouts (one alert, or every one that holds) and the footer
// ("All normal · N processes" and the link to the Monitor tab).

import { el, type MutationRecord } from "@papote/plugin/view";
import { Holder, LiveProp, LiveText, type Drawn } from "../../shared/live.ts";
import { failures, notice } from "../../shared/notice.ts";
import { alertLine, footer, monitorHref } from "../health/model.ts";
import type { PanelSource } from "../health/poll.ts";
import type { PanelEnv } from "./env.ts";

/** Why the reads of `sources` failed, or `"loading"` while none of them has answered yet. */
export function noticeMessages(env: PanelEnv, sources: readonly PanelSource[]): string[] | "loading" {
  const failed = failures(env.state.errors, sources, env.words);
  if (failed.length > 0) return failed;
  // `history` comes with `processes`: the usage alone says the panel has read something.
  const read = sources.filter((s) => s !== "history");
  return read.every((s) => env.state[s] === null) ? "loading" : [];
}

/** The notice line in `holder` for the panel that reads `sources`; built again when its lines change. */
export function showNotice(holder: Holder<PanelEnv>, env: PanelEnv, sources: readonly PanelSource[]): MutationRecord[] {
  const msgs = noticeMessages(env, sources);
  const key = msgs === "loading" ? "loading" : msgs.join("|");
  return holder.show(key, (e) => notice(msgs, e.words), env);
}

/** The callout for the `index`th alert that holds: what crossed, how long and who, and "Show it". */
export function alertCallout(env0: PanelEnv, index: number): Drawn<PanelEnv> {
  const lead = new LiveText("");
  const rest = new LiveText("");
  const show = el("ui-link", { href: "" }, [env0.words.t("showIt")]);
  const href = new LiveProp(show, "href");
  const node = el("ui-callout", { tone: "warning", icon: "triangle-alert" }, [
    el("ui-text", { size: "small", emphasis: "high" }, [lead.node]),
    el("ui-text", { size: "small" }, [rest.node]),
    el("ui-text", { size: "small" }, [show]),
  ]);
  const update = (env: PanelEnv): MutationRecord[] => {
    const a = env.state.alerts;
    const alert = a?.active[index];
    if (!a || !alert) return [];
    const line = alertLine(alert, a, env.formats, env.words, env.now);
    return [...lead.set(line.lead), ...rest.set(line.rest), ...href.set(line.href)];
  };
  return { node, update };
}

/** Every alert that holds, one callout each, in the backend's order; empty when none does. */
export function alertList(env0: PanelEnv): Drawn<PanelEnv> {
  const count = env0.state.alerts?.active.length ?? 0;
  const callouts = Array.from({ length: count }, (_, i) => alertCallout(env0, i));
  return {
    node: el("ui-stack", { gap: count > 0 ? 1 : 0 }, callouts.map((c) => c.node)),
    update: (env) => callouts.flatMap((c) => c.update(env)),
  };
}

/** How many alerts hold now. */
export const alertCount = (env: PanelEnv): number => env.state.alerts?.active.length ?? 0;

/** The footer: "All normal · N processes" while no alert holds (blank while one does), and "Open Monitor". */
export function footerLine(env0: PanelEnv): Drawn<PanelEnv> {
  const text = new LiveText("");
  const node = el("ui-row", { gap: 2, align: "center", justify: "between", wrap: true }, [
    el("ui-text", { size: "small" }, [text.node]),
    el("ui-text", { size: "small" }, [el("ui-link", { href: monitorHref() }, [env0.words.t("openMonitor")])]),
  ]);
  return { node, update: (env) => text.set(alertCount(env) > 0 ? "" : footer(env.state.processes, env.words)) };
}

/** An empty part, for a holder showing nothing. */
export const nothing = (): Drawn<PanelEnv> => ({ node: el("ui-stack", { gap: 0 }), update: () => [] });
