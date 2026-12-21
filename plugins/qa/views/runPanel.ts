// The panel of a run under way: its state, how long it has run (mm:ss, kept by a timer in the tab),
// its cost and its findings so far, with Open run and Stop run; or, while only the automation runs
// and the agent has not called begin_run, "Starting the QA agent…" with Stop.

import { el, text, type WireElement, type WireText } from "@papote/plugin/view";
import type { Run } from "../shared/types.ts";
import { conversationLink, costText } from "./model.ts";
import { RUN_STATE } from "./parts.ts";
import type { Strings } from "./strings.ts";

/** `ms` as mm:ss (minutes past 59 keep counting: 75:03); 00:00 for a time that has not come. */
export function clock(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const two = (n: number) => String(n).padStart(2, "0");
  return `${two(Math.floor(total / 60))}:${two(total % 60)}`;
}

/** What the panel shows. */
export interface PanelInput {
  /** The QA run going; null while only the automation runs. */
  run: Run | null;
  /** Its findings so far. */
  findingCount: number;
  /** The conversation of the run, when known. */
  conversation: string | undefined;
  now: number;
}

/** The panel drawn, with the node of its elapsed time and when the run started, for the timer. */
export interface RunPanel {
  node: WireElement;
  elapsed: WireText | null;
  startedAt: number | null;
}

function fact(label: string, value: string | WireElement | WireText): WireElement {
  return el("ui-stack", { gap: 0 }, [
    el("ui-text", { size: "small", emphasis: "low" }, [label]),
    typeof value === "string" || "data" in value ? el("ui-text", {}, [value]) : value,
  ]);
}

function actions(s: Strings, conversation: string | undefined, stop: () => void): WireElement {
  return el("ui-row", { gap: 3, align: "center", wrap: true, pad: 3 }, [
    ...(conversation ? [el("ui-link", { href: conversationLink(conversation) }, [s.t("openRun")])] : []),
    el("ui-button", { tone: "danger", icon: "square" }, [s.t("stopRun")], { press: stop }),
  ]);
}

/** The panel of the run under way; `stop` is Stop run's press. */
export function runPanel(s: Strings, input: PanelInput, stop: () => void): RunPanel {
  const { run } = input;
  if (!run) {
    return {
      node: el("ui-panel", { label: s.t("running"), tone: "warning" }, [
        el("ui-row", { gap: 2, align: "center", pad: 3 }, [el("ui-text", {}, [s.t("starting")])]),
        actions(s, input.conversation, stop),
      ]),
      elapsed: null,
      startedAt: null,
    };
  }
  const state = RUN_STATE[run.state];
  const elapsed = text(clock(input.now - run.startedAt));
  return {
    node: el("ui-panel", { label: s.t("running"), tone: "warning" }, [
      el("ui-row", { gap: 4, wrap: true, pad: 3 }, [
        fact(s.t("runState"), el("ui-badge", { tone: state.tone, mark: true }, [s.t(state.key)])),
        fact(s.t("elapsed"), elapsed),
        fact(s.t("cost"), run.costMicros === undefined ? s.t("none") : costText(run.costMicros, s.locale)),
        fact(s.t("findingsSoFar"), String(input.findingCount)),
      ]),
      actions(s, input.conversation ?? run.conversation, stop),
    ]),
    elapsed,
    startedAt: run.startedAt,
  };
}
