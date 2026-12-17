// The OpenAI plugin's panel for the Dashboard (`dashboard.panel` `status`, titled Status): the
// service status and the provider's state, in a view the Dashboard hosts in a `ui-slot`. It draws
// only its content (the Dashboard draws the frame and the title) and never sees the layout.
//
// One column (`context.columns` 1): the overall service line and the provider's badge. Two or
// more: the services and the provider in a two-column `ui-grid` that keeps both columns at any
// width (`fold: false`), the services listing only those that are not operational (else "All
// systems operational") and the open incidents, the provider with where its key comes from (never
// the key). `config` is not read: the panel has no setting. Each column is a `Region`, drawn again
// alone when its answer comes. Bundled into dist/views/panel.js.

import {
  ROOT_ID, el, insert, onContext, onEnvironmentChange, onInit, remove, send, workspaceLink, type ElementNode, type MutationRecord,
} from "@papote/plugin/view";
import type { ProviderRead, StatusRead } from "../shared/types.ts";
import { Region, STATUS_PAGE, failure, keyText, loading, overall, providerBadge, reader, service, small, type Source } from "./draw.ts";
import { columnsOf, httpsOnly, providerState, troubled } from "./model.ts";
import { startRefresher } from "./refresher.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let columns = 2;
let provider: Source<ProviderRead> = { state: "loading" };
let status: Source<StatusRead> = { state: "loading" };
let page: { root: ElementNode; servicesBox: Region; providerBox: Region } | null = null;

const narrow = () => columns <= 1;

function services(): ElementNode {
  if (status.state === "loading") return loading(s);
  if (status.state === "failed") return failure(s.t("svcFailed", { reason: status.reason }));
  const st = status.value.status;
  if (narrow()) return overall(st, s);
  const parts: ElementNode[] = [el("ui-heading", { level: 3 }, [s.t("servicesHeading")]), overall(st, s)];
  const bad = troubled(st.components);
  if (bad.length > 0) parts.push(el("ui-stack", { gap: 1 }, bad.map((x) => service(x, s))));
  for (const i of st.incidents) {
    const url = httpsOnly(i.url);
    parts.push(url ? el("ui-link", { href: url }, [i.name]) : el("ui-text", { size: "small" }, [i.name]));
  }
  parts.push(el("ui-link", { href: httpsOnly(st.url) ?? STATUS_PAGE }, [s.t("svcLink")]));
  return el("ui-stack", { gap: 2 }, parts);
}

function providerPart(): ElementNode {
  if (provider.state === "loading") return loading(s);
  if (provider.state === "failed") return failure(s.t("providerFailed", { reason: provider.reason }));
  const read = provider.value;
  const badge = providerBadge(providerState(read), s);
  if (narrow()) return el("ui-row", { gap: 2, wrap: true }, [badge]);
  const parts: ElementNode[] = [el("ui-heading", { level: 3 }, [s.t("providerHeading")]), el("ui-row", { gap: 2, wrap: true }, [badge])];
  const row = read.provider;
  if (row?.key) parts.push(small(s.t("keyLine", { source: keyText(row.key, s) })));
  return el("ui-stack", { gap: 2 }, parts);
}

function build(): NonNullable<typeof page> {
  const servicesBox = new Region({});
  const providerBox = new Region({});
  const open = el("ui-link", { href: workspaceLink(["openai"]) }, [s.t("openTab")]);
  const root = narrow()
    ? el("ui-stack", { gap: 3 }, [servicesBox.node, providerBox.node, open])
    : el("ui-grid", { columns: 2, gap: 4, fold: false }, [el("ui-stack", { gap: 2 }, [servicesBox.node, open]), providerBox.node]);
  return { root, servicesBox, providerBox };
}

const drawServices = (): MutationRecord[] => (page ? page.servicesBox.fill(services()) : []);
const drawProvider = (): MutationRecord[] => (page ? page.providerBox.fill(providerPart()) : []);

/** Draws the whole panel again (a new width or locale). */
function redraw(): void {
  const out: MutationRecord[] = page ? [remove(ROOT_ID, 0)] : [];
  page = build();
  out.push(insert(ROOT_ID, 0, page.root), ...drawServices(), ...drawProvider());
  send(...out);
}

/** The two sources, each drawn as its answer comes, an overtaken answer dropped. */
const reads = reader({
  provider: (v) => { provider = v; send(...drawProvider()); },
  status: (v) => { status = v; send(...drawServices()); },
});
const readAll = (): Promise<void> => reads.all(false);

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

onInit(async (context, init) => {
  s = strings(init.locale);
  columns = columnsOf(context);
  redraw();
  startRefresher(readAll, () => undefined);
  await readAll();
});
