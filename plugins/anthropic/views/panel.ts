// The Anthropic plugin's panel for the Dashboard (`dashboard.panel` `api`, titled Anthropic API):
// the essentials in small. The provider's state, where its key is (Papote, the environment) and,
// when none is found, where to set one; the API's status as every provider panel draws its
// services (the heading "API status", the pill, the status page's link); and what is left of each
// rate limit, or a sentence saying when the rate limits show. It draws only its content (the
// Dashboard draws the frame and the title). One column stacks everything; two or more put the
// state and status beside the limits. `config` is not read: the panel has no setting. Bundled
// into dist/views/panel.js.

import { httpsOnly, panelHeading, providerLink, sourcePart, startPanel, swapPage } from "@papote/plugin/provider";
import { el, send, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { ApiRead, StatusRead } from "../shared/types.ts";
import {
  Region, STATUS_PAGE, apiLine, apiPlace, keyPlaced, limitMeter, loading, panelNeedKey, reader, sentence, setKeyLine, small, startRefresh, stateBadge,
  statusPlace, type Source,
} from "./draw.ts";
import { limitMeters } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let columns = 1;
let api: Source<ApiRead> = { state: "loading" };
let status: Source<StatusRead> = { state: "loading" };
let page: { root: ElementNode; head: Region; limits: Region; service: Region } | null = null;

function provider(read: ApiRead): ElementNode {
  const parts: ElementNode[] = [stateBadge(read, s)];
  if (keyPlaced(read)) parts.push(small(s.t("keyLine", { where: s.word("found", read.apiKey) })));
  if (read.state === "notConfigured") parts.push(setKeyLine(s));
  return el("ui-stack", { gap: 1 }, parts);
}

/** The provider's state; a failed read is the toast and the muted "not loaded" with Retry, as in the tab. */
const head = (): ElementNode => sourcePart(api, apiPlace(s), {
  loading: () => loading(s), ok: provider, failed: (reason) => sentence(s.t("apiFailed", { reason })),
});

/** The API's status as every provider panel draws its services: the heading (the default level, under the panel's title), the pill, the status page. */
function apiStatus(read: StatusRead): ElementNode {
  const page = httpsOnly(read.status.url) ?? STATUS_PAGE;
  return el("ui-stack", { gap: 2 }, [panelHeading(s.t("svcHeading")), apiLine(read.status, s), providerLink(page, s.t("svcLink"))]);
}

const service = (): ElementNode => sourcePart(status, statusPlace(s), {
  // One loading state in the panel: the provider's, above.
  loading: () => el("ui-stack", { gap: 0 }, []), ok: apiStatus, failed: (reason) => sentence(s.t("svcFailed", { reason })),
});

function limits(): ElementNode {
  if (api.state !== "ok") return el("ui-stack", { gap: 0 }, []);
  const list = limitMeters(api.value.limits);
  if (list.length === 0) return api.value.state === "configured" ? small(s.t("limitsNone")) : panelNeedKey(api.value, s);
  return el("ui-stack", { gap: 2 }, list.map((m) => limitMeter(m, s)));
}

function build(): NonNullable<typeof page> {
  const h = new Region({});
  const l = new Region({});
  const v = new Region({});
  const root = columns <= 1
    ? el("ui-stack", { gap: 3 }, [h.node, v.node, l.node])
    : el("ui-grid", { columns: 2, gap: 4, fold: false }, [el("ui-stack", { gap: 2 }, [h.node, v.node]), l.node]);
  return { root, head: h, limits: l, service: v };
}

const drawApi = (): MutationRecord[] => (page ? [...page.head.fill(head()), ...page.limits.fill(limits())] : []);
const drawService = (): MutationRecord[] => (page ? page.service.fill(service()) : []);

function redraw(): void {
  const next = build();
  const out = swapPage(page, next);
  page = next;
  send(...out, ...drawApi(), ...drawService());
}

const reads = reader({
  api: (v) => { api = v; send(...drawApi()); },
  status: (v) => { status = v; send(...drawService()); },
});

startPanel({
  name: "anthropic",
  strings,
  setStrings: (next) => { s = next; },
  columns: () => columns,
  setColumns: (next) => { columns = next; },
  defaultColumns: 1,
  redraw,
  readAll: () => reads.all(false),
  startReads: (read) => startRefresh(read, () => reads.api(true)),
});
