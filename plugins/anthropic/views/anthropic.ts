// The Anthropic API tab (`shell.tab` `anthropic`): where the key stands and the provider's state,
// the rate limits the API reports, the models it lists, and the API's status. Read-only, no tool.
// The two sources are read on their own (`api.read`, `status.read`) and drawn when each answer
// comes, so one failing never hides the other. Refresh reads both again, fresh. The key's value
// is never in any answer: only where it is. Bundled into dist/views/anthropic.js.

import {
  askedAgain, drawSource, httpsOnly, incidentItems, refreshItems, section, sentence, serviceLook, serviceRow, startTab, swapPage, updatedLine,
} from "@papote/plugin/provider";
import { el, send, setProp, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { ApiRead, StatusRead } from "../shared/types.ts";
import {
  Region, STATUS_PAGE, advice, apiLine, apiPlace, keyBadge, keyPlaced, limitMeter, needKey, reader, small, startRefresh, stateBadge, statusPlace, type Source,
} from "./draw.ts";
import { keyAccepted, limitMeters } from "./model.ts";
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
        section(s.t("limitsHeading"), [], limits.node),
      ]),
      el("ui-grid", { columns: 2, gap: 4 }, [
        section(s.t("modelsHeading"), [], models.node),
        section(s.t("statusHeading"), [statusLink], service.node),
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
  parts.push(...incidentItems(st.incidents, s));
  return el("ui-stack", { gap: 3 }, parts);
}

/** A card that needs the API's answer: a failed read says so once, in the Provider card, and this one says when it shows. */
const needsApi = (region: Region, ok: (read: ApiRead) => ElementNode): MutationRecord[] =>
  (api.state === "failed" ? region.fill(small(s.t("needApi"))) : drawSource(region, api, s, ok, (r) => r));

function drawApi(): MutationRecord[] {
  if (!page) return [];
  return [
    ...drawSource(page.provider, api, s, drawProvider, (r) => sentence(s.t("apiFailed", { reason: r })), apiPlace(s)),
    ...needsApi(page.limits, drawLimits),
    ...needsApi(page.models, drawModels),
    ...page.readLine.fill(updatedLine(s.locale, api.state === "ok" ? api.value.readAt : null)),
  ];
}

function drawService(): MutationRecord[] {
  if (!page) return [];
  const out = drawSource(page.service, status, { t: () => s.t("readingStatus") }, drawStatus, (r) => sentence(s.t("svcFailed", { reason: r })), statusPlace(s));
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
  // Asked by the person: a failure that stays is told again.
  askedAgain();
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
