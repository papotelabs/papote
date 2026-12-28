// The Anthropic API tab (`shell.tab` `anthropic`): where the key stands and the provider's state,
// the rate limits the API reports, the models it lists, and the API's status. Read-only, no tool.
// The two sources are read on their own (`api.read`, `status.read`) and drawn when each answer
// comes, so one failing never hides the other. Refresh reads both again, fresh. The key's value
// is never in any answer: only where it is. Bundled into dist/views/anthropic.js.

import { drawSource, httpsOnly, incidentItems, refreshItems, section, serviceLook, startTab, swapPage } from "@papote/plugin/provider";
import { el, send, setProp, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { ApiRead, StatusRead } from "../shared/types.ts";
import { Region, STATUS_PAGE, advice, apiLine, limitMeter, needKey, reader, small, startRefresh, stateBadge, type Source } from "./draw.ts";
import { keyAccepted, keyLook, limitMeters } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let api: Source<ApiRead> = { state: "loading" };
let status: Source<StatusRead> = { state: "loading" };
let refreshing = false;
let page: ReturnType<typeof build> | null = null;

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
        section(s.t("providerHeading"), [], provider.node),
        section(s.t("svcHeading"), [statusLink], service.node),
      ]),
      el("ui-grid", { columns: 2, gap: 4 }, [
        section(s.t("limitsHeading"), [], limits.node),
        section(s.t("modelsHeading"), [], models.node),
      ]),
    ]),
  ]);
  return { root, provider, limits, models, service, readLine, toolbar, statusLink };
}

function drawProvider(read: ApiRead): ElementNode {
  const facts = el("ui-kv", { label: s.t("providerHeading") }, [
    el("ui-kv-item", { label: s.t("factKey") }, [el("ui-status", keyLook(read.apiKey), [s.word("found", read.apiKey)])]),
  ]);
  return el("ui-stack", { gap: 3 }, [stateBadge(read, s), facts, advice(read, s), small(s.t("keyUsed"))]);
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
  for (const x of st.api) {
    parts.push(el("ui-row", { gap: 2, justify: "between", wrap: true }, [el("ui-text", {}, [x.name]), el("ui-status", serviceLook(x.status), [s.word("svc", x.status)])]));
  }
  if (st.incidents.length === 0) parts.push(small(s.t("noIncident")));
  parts.push(...incidentItems(st.incidents, s));
  return el("ui-stack", { gap: 3 }, parts);
}

function drawApi(): MutationRecord[] {
  if (!page) return [];
  const failed = (r: string) => s.t("apiFailed", { reason: r });
  const out = [
    ...drawSource(page.provider, api, s, drawProvider, failed),
    ...drawSource(page.limits, api, s, drawLimits, failed),
    ...drawSource(page.models, api, s, drawModels, failed),
  ];
  if (api.state === "ok") out.push(...page.readLine.fill(small(s.t("readAt", { time: s.time(api.value.readAt) }))));
  return out;
}

function drawService(): MutationRecord[] {
  if (!page) return [];
  const out = drawSource(page.service, status, s, drawStatus, (r) => s.t("svcFailed", { reason: r }));
  if (status.state === "ok") out.push(setProp(page.statusLink, "href", httpsOnly(status.value.status.url) ?? STATUS_PAGE));
  return out;
}

function drawPage(): MutationRecord[] {
  const next = build();
  const out = swapPage(page, next);
  page = next;
  out.push(...drawApi(), ...drawService());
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

startTab({
  name: "anthropic",
  strings,
  setStrings: (next) => { s = next; },
  drawPage,
  readAll: (fresh) => reads.all(fresh),
  startReads: (read) => startRefresh(read, () => reads.api(true)),
});
