// The Anthropic API tab (`shell.tab` `anthropic`): where the key stands and the provider's state,
// the rate limits the API reports, the models it lists, and the API's status. Read-only, no tool.
// The two sources are read on their own (`api.read`, `status.read`) and drawn when each answer
// comes, so one failing never hides the other. Refresh reads both again, fresh. The key's value
// is never in any answer: only where it is. Bundled into dist/views/anthropic.js.

import { ROOT_ID, el, insert, onEnvironmentChange, onInit, remove, send, setProp, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { ApiRead, StatusRead } from "../shared/types.ts";
import {
  Region, STATUS_PAGE, advice, apiLine, failure, keyBadge, keyPlaced, limitMeter, loading, needKey, reader, refreshItems, sentence, serviceRow, small, startRefresh, stateBadge,
  updatedLine, type Source,
} from "./draw.ts";
import { httpsOnly, isoMs, keyAccepted, limitMeters, serviceLook } from "./model.ts";
import { strings, type Key, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let api: Source<ApiRead> = { state: "loading" };
let status: Source<StatusRead> = { state: "loading" };
let refreshing = false;
let page: ReturnType<typeof build> | null = null;

/** A section: a panel with its heading (level 3), what stands beside it, and its body. */
function section(label: string, beside: ElementNode[], body: Region) {
  return el("ui-panel", { label }, [
    el("ui-stack", { gap: 3, pad: 4 }, [
      el("ui-row", { gap: 2, justify: "between", wrap: true }, [el("ui-heading", { level: 3 }, [label]), ...beside]),
      body.node,
    ]),
  ]);
}

function build() {
  const provider = new Region({ gap: 3 });
  const limits = new Region({ gap: 3 });
  const models = new Region({ gap: 2 });
  const service = new Region({ gap: 3 });
  const readLine = new Region({});
  const toolbar = el("ui-page-toolbar", { label: s.t("actions"), overflowLabel: s.t("moreActions"), items: refreshItems(s, false) }, [], { press: () => void refreshNow() });
  const statusLink = el("ui-link", { href: STATUS_PAGE }, [s.t("svcLink")]);
  const root = el("ui-stack", { gap: 0 }, [
    el("ui-page-header", { title: s.t("title"), icon: "key-round", meta: s.t("intro") }, [el("ui-page-meta", {}, [readLine.node]), toolbar]),
    el("ui-stack", { gap: 4, pad: 3 }, [
      el("ui-grid", { columns: 2, gap: 4 }, [
        section(s.t("providerHeading"), [], provider),
        section(s.t("limitsHeading"), [], limits),
      ]),
      el("ui-grid", { columns: 2, gap: 4 }, [
        section(s.t("modelsHeading"), [], models),
        section(s.t("statusHeading"), [statusLink], service),
      ]),
    ]),
  ]);
  return { root, provider, limits, models, service, readLine, toolbar, statusLink };
}

function drawProvider(read: ApiRead): ElementNode {
  // "Key used" only when there is a key: with none, the state's badge says so alone.
  const facts = keyPlaced(read)
    ? [el("ui-kv", { label: s.t("providerHeading") }, [el("ui-kv-item", { label: s.t("factKey") }, [keyBadge(read, s)])])]
    : [];
  return el("ui-stack", { gap: 3 }, [stateBadge(read, s), ...facts, advice(read, s), small(s.t("keyUsed"))]);
}

function drawLimits(read: ApiRead): ElementNode {
  if (!keyAccepted(read) && read.limits.length === 0) return needKey(read, s);
  if (read.limits.length === 0) return small(s.t("limitsNone"));
  const parts = limitMeters(read.limits).map((m) => limitMeter(m, s));
  if (read.httpStatus === 429 && read.problem) parts.push(small(s.t("limitsFoot", { problem: read.problem })));
  return el("ui-stack", { gap: 3 }, parts);
}

function drawModels(read: ApiRead): ElementNode {
  if (read.models === null) return needKey(read, s);
  if (read.models.length === 0) return el("ui-empty", { title: s.t("modelsNone"), icon: "boxes" });
  const items = read.models.map((m) => el("ui-kv-item", { label: m.name, mono: true }, [m.id]));
  const parts: ElementNode[] = [el("ui-kv", { label: s.t("modelsHeading") }, items)];
  if (read.modelsMore) parts.push(small(s.t("modelsMore")));
  return el("ui-stack", { gap: 2 }, parts);
}

function drawStatus(read: StatusRead): ElementNode {
  const st = read.status;
  const parts: ElementNode[] = [apiLine(st, s)];
  if (st.api.length === 0) parts.push(small(s.t("noApiService")));
  for (const x of st.api) parts.push(serviceRow(x, s, serviceLook));
  if (st.incidents.length === 0) parts.push(small(s.t("noIncident")));
  else parts.push(el("ui-heading", { level: 4 }, [s.t("incidents")]));
  for (const i of st.incidents) {
    const at = isoMs(i.updatedAt);
    const url = httpsOnly(i.url);
    parts.push(el("ui-stack", { gap: 1 }, [
      url ? el("ui-link", { href: url }, [i.name]) : el("ui-text", { emphasis: "high" }, [i.name]),
      small(s.t("incidentMeta", { status: s.word("inc", i.status), impact: i.impact || "–", time: at === null ? "–" : s.time(at) })),
      ...(i.latestUpdate ? [el("ui-text", { size: "small" }, [i.latestUpdate])] : []),
    ]));
  }
  return el("ui-stack", { gap: 3 }, parts);
}

function fill<T>(region: Region, source: Source<T>, ok: (v: T) => ElementNode, failed: (reason: string) => ElementNode, reading: Key = "reading"): MutationRecord[] {
  if (source.state === "loading") return region.fill(loading({ t: () => s.t(reading) }));
  if (source.state === "failed") return region.fill(failed(source.reason));
  return region.fill(ok(source.value));
}

function drawApi(): MutationRecord[] {
  if (!page) return [];
  // A failed read says so once, in the Provider card; the cards that need it say when they show.
  const later = () => small(s.t("needApi"));
  return [
    ...fill(page.provider, api, drawProvider, (r) => failure(sentence(s.t("apiFailed", { reason: r })))),
    ...fill(page.limits, api, drawLimits, later),
    ...fill(page.models, api, drawModels, later),
    ...page.readLine.fill(updatedLine(s.locale, api.state === "ok" ? api.value.readAt : null)),
  ];
}

function drawService(): MutationRecord[] {
  if (!page) return [];
  const out = fill(page.service, status, drawStatus, (r) => failure(sentence(s.t("svcFailed", { reason: r }))), "readingStatus");
  if (status.state === "ok") out.push(setProp(page.statusLink, "href", httpsOnly(status.value.status.url) ?? STATUS_PAGE));
  return out;
}

function drawPage(): MutationRecord[] {
  const out: MutationRecord[] = page ? [remove(ROOT_ID, 0)] : [];
  page = build();
  out.push(insert(ROOT_ID, 0, page.root), ...drawApi(), ...drawService());
  return out;
}

const reads = reader({
  api: (v) => { api = v; send(...drawApi()); },
  status: (v) => { status = v; send(...drawService()); },
});

/** Refresh: reads both sources again, fresh, the button disabled until they answer. */
async function refreshNow(): Promise<void> {
  if (refreshing || !page) return;
  refreshing = true;
  send(setProp(page.toolbar, "items", refreshItems(s, true)));
  try {
    await reads.all(true);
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

onInit(async (_context, init) => {
  s = strings(init.locale);
  send(...drawPage());
  startRefresh(() => reads.all(false), () => reads.api(true));
  await reads.all(false);
});
