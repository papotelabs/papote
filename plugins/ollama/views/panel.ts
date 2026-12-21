// The Ollama plugin's panel for the Dashboard (`dashboard.panel` `status`, titled Ollama): up or
// down, the version, how many models and how much disk they take, and the models loaded now, in a
// view the Dashboard hosts in a `ui-slot`. It draws only its content (the Dashboard draws the frame
// and the title) and never sees the layout.
//
// One column (`context.columns` 1): all in one stack. Two or more: the server and the counts on
// the left, the models loaded now on the right, in a two-column `ui-grid` that keeps both columns
// at any width (`fold: false`). `config` is not read: the panel has no setting. Bundled into
// dist/views/panel.js.

import {
  ROOT_ID, el, insert, onContext, onEnvironmentChange, onInit, remove, send, workspaceLink, type ElementNode, type MutationRecord, type Poller,
} from "@papote/plugin/view";
import type { OllamaState } from "../shared/types.ts";
import { Region, failure, loading, serverBadge, serverProblem, small, startReading, type Source } from "./draw.ts";
import { columnsOf, processorText, sizeText, totalBytes } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let columns = 1;
let source: Source = { state: "loading" };
let poll: Poller | null = null;
let page: { root: ElementNode; summary: Region; loaded: Region } | null = null;

const narrow = () => columns <= 1;

function summary(): ElementNode {
  if (source.state === "loading") return loading(s);
  if (source.state === "failed") return failure(s.t("failed", { reason: source.reason }));
  const st = source.value;
  const head = el("ui-row", { gap: 2, wrap: true }, [serverBadge(st, s), ...(st.version ? [small(`v${st.version}`)] : [])]);
  if (st.server !== "up") return el("ui-stack", { gap: 2 }, [head, ...serverProblem(st, s, { short: true })]);
  const facts: ElementNode[] = [];
  if (st.models !== null) {
    const count = s.plural("modelCount", st.models.length);
    facts.push(el("ui-kv-item", { label: s.t("panelModels") }, [st.models.length === 0 ? count : `${count} · ${s.bytes(totalBytes(st.models))}`]));
  }
  const parts: ElementNode[] = [head];
  // Stacked at one column: inline, the value broke between the size's number and its unit.
  if (facts.length > 0) parts.push(el("ui-kv", { label: s.t("serverHeading"), layout: narrow() ? "stacked" : "inline" }, facts));
  else parts.push(small(s.t("modelsFailed", { reason: st.modelsError ?? s.t("unknown") })));
  return el("ui-stack", { gap: 2 }, parts);
}

function loadedList(st: OllamaState): ElementNode {
  // The default level: the Dashboard's slot shifts it by 2, an `h4` under the panel's `h3` title.
  const heading = el("ui-heading", {}, [s.t("panelLoaded")]);
  if (st.running === null) return el("ui-stack", { gap: 1 }, [heading, small(s.t("runningFailed", { reason: st.runningError ?? s.t("unknown") }))]);
  if (st.running.length === 0) return el("ui-stack", { gap: 1 }, [heading, small(s.t("panelNone"))]);
  return el("ui-stack", { gap: 1 }, [
    heading,
    ...st.running.map((m) => el("ui-row", { gap: 2, justify: "between", wrap: true }, [
      el("ui-text", {}, [m.name]),
      small(`${sizeText(m.size, s)} · ${processorText(m, s)}`),
    ])),
  ]);
}

/** The models loaded now; nothing while the server is not up (the summary says why). */
function loaded(): ElementNode {
  if (source.state !== "ok" || source.value.server !== "up") return el("ui-stack", { gap: 0 }, []);
  return loadedList(source.value);
}

function build(): NonNullable<typeof page> {
  const summaryBox = new Region({});
  const loadedBox = new Region({});
  const open = el("ui-link", { href: workspaceLink(["ollama"]) }, [s.t("openTab")]);
  const root = narrow()
    ? el("ui-stack", { gap: 3 }, [summaryBox.node, loadedBox.node, open])
    : el("ui-grid", { columns: 2, gap: 4, fold: false }, [el("ui-stack", { gap: 2 }, [summaryBox.node, open]), loadedBox.node]);
  return { root, summary: summaryBox, loaded: loadedBox };
}

const drawSource = (): MutationRecord[] => (page ? [...page.summary.fill(summary()), ...page.loaded.fill(loaded())] : []);

/** Draws the whole panel again (a new width or locale). */
function redraw(): void {
  const out: MutationRecord[] = page ? [remove(ROOT_ID, 0)] : [];
  page = build();
  out.push(insert(ROOT_ID, 0, page.root), ...drawSource());
  send(...out);
}

onContext((context) => {
  const next = columnsOf(context);
  if (next === columns) return;
  columns = next;
  redraw();
});

onEnvironmentChange(({ locale }, changed) => {
  if (!changed.includes("locale")) return;
  s = strings(locale);
  redraw();
});

onInit((context, init) => {
  s = strings(init.locale);
  columns = columnsOf(context);
  redraw();
  poll ??= startReading((next) => {
    source = next;
    send(...drawSource());
  });
});
