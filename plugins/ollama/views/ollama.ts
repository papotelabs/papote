// The Ollama tab (`shell.tab` `ollama`): whether the Ollama server on this computer answers, its
// version, the models loaded now and the local models. Read-only, no tool. One read of the
// backend's `state.read` draws the whole page; the reads come again every 30 s while the tab is
// shown, and at once on Refresh, the header's one action. Bundled into dist/views/ollama.js.

import { askedAgain, refreshItems, section } from "@papote/plugin/provider";
import { ROOT_ID, el, insert, onEnvironmentChange, onInit, remove, send, setProp, type ElementNode, type MutationRecord, type Poller } from "@papote/plugin/view";
import type { LocalModel, OllamaState, RunningModel } from "../shared/types.ts";
import { Region, failedPart, loading, partPlace, readPart, serverBadge, serverProblem, small, startReading, updatedLine, type Part, type Source } from "./draw.ts";
import { detailOf, expiryOf, isoMs, processorText, sizeText, totalBytes } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let source: Source = { state: "loading" };
let refreshing = false;
let poll: Poller | null = null;
let page: ReturnType<typeof build> | null = null;

const now = () => Date.now();

function build() {
  const serverBody = new Region({ gap: 3 });
  const runningBody = new Region({ gap: 3 });
  const modelsBody = new Region({ gap: 3 });
  const modelsCount = new Region({});
  const readLine = new Region({});
  const toolbar = el("ui-page-toolbar", { label: s.t("actions"), overflowLabel: s.t("moreActions"), items: refreshItems(s, false) }, [], { press: () => void refreshNow() });
  const root = el("ui-stack", { gap: 0 }, [
    el("ui-page-header", { title: s.t("title"), icon: "cpu", meta: s.t("intro") }, [el("ui-page-meta", {}, [readLine.node]), toolbar]),
    el("ui-stack", { gap: 4, pad: 3 }, [
      el("ui-grid", { columns: 2, gap: 4 }, [
        section(s.t("serverHeading"), [], serverBody.node),
        section(s.t("runningHeading"), [], runningBody.node),
      ]),
      section(s.t("modelsHeading"), [modelsCount.node], modelsBody.node),
    ]),
  ]);
  return { root, serverBody, runningBody, modelsBody, modelsCount, readLine, toolbar };
}

function drawServer(st: OllamaState): ElementNode {
  // Nothing answers: not set up, with how to start it, in place of the badge and the facts.
  if (st.server === "down") return el("ui-stack", { gap: 3 }, serverProblem(st, s, { short: false }));
  const fact = (label: string, value: string, mono: boolean) => el("ui-kv-item", { label, ...(mono ? { mono } : {}) }, [value]);
  const facts = el("ui-kv", { label: s.t("serverHeading") }, [
    fact(s.t("factAddress"), st.url, true),
    fact(s.t("factVersion"), st.version ?? s.t("unknown"), st.version !== null),
  ]);
  return el("ui-stack", { gap: 3 }, [el("ui-row", { gap: 2 }, [serverBadge(st, s)]), facts, ...serverProblem(st, s, { short: false })]);
}

function runningRow(m: RunningModel, t: number): ElementNode {
  const expiry = expiryOf(m.expiresAt, t);
  let unloads: ElementNode;
  if (expiry.kind === "at") unloads = el("ui-time", { at: expiry.ms, mode: "relative", precision: "minute" });
  else if (expiry.kind === "never") unloads = el("ui-text", {}, [s.t("staysLoaded")]);
  else if (expiry.kind === "past") unloads = el("ui-text", {}, [s.t("unloading")]);
  else unloads = el("ui-text", {}, ["–"]);
  return el("ui-table-row", { key: m.name }, [
    el("ui-stack", { gap: 0 }, [el("ui-text", { emphasis: "high" }, [m.name]), ...(detailOf(m) ? [small(detailOf(m))] : [])]),
    el("ui-text", {}, [sizeText(m.size, s)]),
    el("ui-text", {}, [processorText(m, s)]),
    unloads,
  ]);
}

/** Where the read of `part` is told; Retry reads Ollama again. */
const place = (part: Part) => partPlace(s, part, () => { void poll?.now(); });

function drawRunning(st: OllamaState): ElementNode {
  if (st.running === null) return failedPart(place("running"), s.t("runningFailed", { reason: st.runningError ?? s.t("unknown") }));
  readPart(place("running"));
  if (st.running.length === 0) return el("ui-text", { size: "small", emphasis: "low" }, [s.t("noneRunning")]);
  const t = now();
  const columns = [
    { label: s.t("colModel") },
    { label: s.t("colMemory"), align: "end" as const },
    { label: s.t("colProcessor") },
    { label: s.t("colUnloads") },
  ];
  return el("ui-table", { label: s.t("runningTable"), columns }, st.running.map((m) => runningRow(m, t)));
}

function modelRow(m: LocalModel, t: number): ElementNode {
  const modified = isoMs(m.modifiedAt);
  return el("ui-table-row", { key: m.name }, [
    el("ui-text", { emphasis: "high" }, [m.name]),
    el("ui-text", {}, [m.parameterSize ?? "–"]),
    el("ui-text", {}, [m.quantization ?? "–"]),
    el("ui-text", {}, [sizeText(m.size, s)]),
    el("ui-text", {}, [modified === null ? "–" : s.ago(modified, t)]),
  ]);
}

function drawModels(st: OllamaState): ElementNode {
  if (st.models === null) return failedPart(place("models"), s.t("modelsFailed", { reason: st.modelsError ?? s.t("unknown") }));
  readPart(place("models"));
  if (st.models.length === 0) {
    return el("ui-empty", { title: s.t("noModels"), icon: "package" }, [
      el("ui-text", { size: "small" }, s.rich("noModelsText", { command: el("ui-code", {}, [s.t("pullCommand")]) })),
    ]);
  }
  const t = now();
  const columns = [
    { label: s.t("colModel") },
    { label: s.t("colParameters"), hideBelow: "regular" as const },
    { label: s.t("colQuantization"), hideBelow: "regular" as const },
    { label: s.t("colSize"), align: "end" as const },
    { label: s.t("colModified"), hideBelow: "regular" as const },
  ];
  return el("ui-table", { label: s.t("modelsTable"), columns }, st.models.map((m) => modelRow(m, t)));
}

/** The page's sections for the source: the lists only once the server is up. */
function drawSource(): MutationRecord[] {
  if (!page) return [];
  const p = page;
  if (source.state === "loading") {
    return [...p.serverBody.fill(loading(s, "readingServer")), ...p.runningBody.fill(loading(s, "readingRunning")), ...p.modelsBody.fill(loading(s, "readingModels"))];
  }
  if (source.state === "failed") {
    const failed = failedPart(place("state"), s.t("failed", { reason: source.reason }), source.reason);
    return [...p.serverBody.fill(failed), ...p.runningBody.fill(small("–")), ...p.modelsBody.fill(small("–")), ...p.modelsCount.fill(small(""))];
  }
  readPart(place("state"));
  const st = source.value;
  // The header's one time: when Ollama was last read.
  const out = [...p.serverBody.fill(drawServer(st)), ...p.readLine.fill(updatedLine(s.locale, st.readAt))];
  if (st.server !== "up") {
    out.push(...p.runningBody.fill(small("–")), ...p.modelsBody.fill(small("–")), ...p.modelsCount.fill(small("")));
    return out;
  }
  const count = st.models === null ? "" : s.t("modelsTotal", { count: s.plural("modelCount", st.models.length), size: s.bytes(totalBytes(st.models)) });
  out.push(...p.runningBody.fill(drawRunning(st)), ...p.modelsBody.fill(drawModels(st)), ...p.modelsCount.fill(small(count)));
  return out;
}

function drawPage(): MutationRecord[] {
  const out: MutationRecord[] = page ? [remove(ROOT_ID, 0)] : [];
  page = build();
  out.push(insert(ROOT_ID, 0, page.root), ...drawSource());
  return out;
}

function take(next: Source): void {
  source = next;
  send(...drawSource());
}

/** Refresh: reads again now, the button disabled until the answer comes. */
async function refreshNow(): Promise<void> {
  if (refreshing || !page || !poll) return;
  refreshing = true;
  // Asked by the person: a failure that stays is told again.
  askedAgain();
  send(setProp(page.toolbar, "items", refreshItems(s, true)));
  try {
    await poll.now();
  } finally {
    refreshing = false;
    if (page) send(setProp(page.toolbar, "items", refreshItems(s, false)));
  }
}

onEnvironmentChange(({ locale }, changed) => {
  if (!changed.includes("locale")) return;
  s = strings(locale);
  send(...drawPage());
});

onInit((_context, init) => {
  s = strings(init.locale);
  send(...drawPage());
  poll ??= startReading(take);
});
