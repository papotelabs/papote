// The Mammouth tab (`shell.tab` `mammouth`): Papote's Mammouth provider as it last detected it
// (its state and detail, where its API key comes from, its models with their prices, its tiers)
// and a link to Mammouth's API documentation. No status page: Papote knows of no public one for
// Mammouth. Read-only, no tool. `status.read` is read on start, every minute while the tab is
// shown (what the core holds: no network), and with `refresh` on Refresh, which runs the
// providers' Detect again. Bundled into dist/views/mammouth.js.

import { ROOT_ID, el, insert, onEnvironmentChange, onInit, poller, remove, send, setProp, type ElementNode, type MutationRecord, type ToolbarItem } from "@papote/plugin/view";
import type { ModelPriceUsd, ProviderModel, ProviderPluginStatus, TierRow } from "../shared/types.ts";
import {
  DOCS, Region, failure, inOrder, keyAdvice, keyBadge, loading, providersLink, readStatus, small, stateBadge, type Source,
} from "./draw.ts";
import { chosenBy, modelLabel, pricedCount } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

/** How often the tab reads the core's state again while shown. */
const EVERY_MS = 60_000;

let s: Strings = strings("en");
let status: Source<ProviderPluginStatus> = { state: "loading" };
let detecting = false;
let page: ReturnType<typeof build> | null = null;

const now = () => Date.now();

/** A section of the page: a panel with its heading (level 3, under the page's title) and its body. */
function section(label: string, body: ElementNode) {
  return el("ui-panel", { label }, [
    el("ui-stack", { gap: 3, pad: 4 }, [el("ui-heading", { level: 3 }, [label]), body]),
  ]);
}

/** The header's one action, Refresh, disabled while a Detect runs. */
const refreshItems = (busy: boolean): ToolbarItem[] => [{ key: "refresh", label: s.t("refresh"), icon: "refresh-cw", ...(busy ? { disabled: true } : {}) }];

function build() {
  const body = new Region({ gap: 4, pad: 3 });
  const meta = new Region({});
  const toolbar = el("ui-page-toolbar", { label: s.t("actions"), overflowLabel: s.t("moreActions"), items: refreshItems(detecting) }, [], { press: () => void detect() });
  const root = el("ui-stack", { gap: 0 }, [
    el("ui-page-header", { title: s.t("title"), icon: "layers", meta: s.t("intro") }, [el("ui-page-meta", {}, [meta.node]), toolbar]),
    body.node,
  ]);
  return { root, body, meta, toolbar };
}

function provider(st: ProviderPluginStatus): ElementNode {
  const badges = [
    stateBadge(st, s),
    st.isDefault ? el("ui-status", { state: "succeeded", icon: "star" }, [s.t("isDefault")]) : el("ui-status", { state: "idle" }, [s.t("notDefault")]),
  ];
  const parts: ElementNode[] = [el("ui-row", { gap: 2, wrap: true }, badges)];
  if (st.detail) parts.push(el("ui-text", st.problem ? { tone: "warning" } : {}, [st.detail]));
  parts.push(el("ui-text", { size: "small", emphasis: "low" }, s.rich("providerSub", { providers: providersLink(s) })));
  return el("ui-stack", { gap: 3 }, parts);
}

function key(st: ProviderPluginStatus): ElementNode {
  return el("ui-stack", { gap: 3 }, [el("ui-row", { gap: 2, wrap: true }, [keyBadge(st, s)]), ...keyAdvice(st, s)]);
}

/** A price cell: the amount in US dollars, or "Not known" when Papote's table has none. */
function priceCell(price: ModelPriceUsd | null, side: "input" | "output"): ElementNode {
  return price === null ? el("ui-text", { emphasis: "low" }, [s.t("noPrice")]) : el("ui-text", {}, [s.usd(price[side])]);
}

function modelRow(m: ProviderModel): ElementNode {
  return el("ui-table-row", { key: m.id }, [el("ui-text", {}, [m.label]), el("ui-code", {}, [m.id]), priceCell(m.price, "input"), priceCell(m.price, "output")]);
}

/** Where the list comes from: the API, the built-in list as asked, or the built-in list after the API failed. */
function source(st: ProviderPluginStatus): "fromApi" | "fromBuiltIn" | "fromBuiltInFailed" {
  if (st.modelsFrom === "api") return "fromApi";
  return st.listFailed ? "fromBuiltInFailed" : "fromBuiltIn";
}

function models(st: ProviderPluginStatus): ElementNode {
  const count = s.plural("models", st.models.length);
  const parts: ElementNode[] = [el("ui-text", {}, [s.t(source(st), { models: count })])];
  if (st.listFailed) parts.push(el("ui-text", { tone: "warning", size: "small" }, [s.t("listFailed", { reason: st.listFailed })]));
  if (st.models.length === 0) {
    parts.push(small(s.t("noModels")));
    return el("ui-stack", { gap: 3 }, parts);
  }
  const columns = [
    { label: s.t("colModel") },
    { label: s.t("colId"), hideBelow: "regular" as const },
    { label: s.t("colInput"), align: "end" as const },
    { label: s.t("colOutput"), align: "end" as const },
  ];
  parts.push(el("ui-table", { label: s.t("modelsHeading"), columns }, st.models.map(modelRow)));
  parts.push(small(s.t(pricedCount(st) === 0 ? "noPrices" : "pricesNote")));
  return el("ui-stack", { gap: 3 }, parts);
}

function tierModel(st: ProviderPluginStatus, row: TierRow): ElementNode {
  if (row.model === null) {
    return el("ui-text", { tone: "warning" }, [row.standsIn ? s.t("standsIn", { tier: s.word("tier", row.standsIn) }) : s.t("unmapped")]);
  }
  const label = modelLabel(st, row.model);
  return label === row.model ? el("ui-code", {}, [row.model]) : el("ui-text", {}, [label]);
}

function tierChosen(row: TierRow): ElementNode {
  const chosen = chosenBy(row);
  if (chosen === "gone") return el("ui-text", { tone: "warning", size: "small" }, [s.t("chosenGone", { model: row.saved ?? "" })]);
  return el("ui-text", { size: "small", emphasis: "low" }, [s.t(chosen === "you" ? "chosenYou" : "chosenPapote")]);
}

function tiers(st: ProviderPluginStatus): ElementNode {
  const parts: ElementNode[] = [];
  if (st.tiers.length === 0) {
    parts.push(small(s.t("noTiers")));
  } else {
    parts.push(el("ui-table", { label: s.t("tiersHeading"), columns: [{ label: s.t("colTier") }, { label: s.t("colModel") }, { label: s.t("colChosen") }] },
      st.tiers.map((row) => el("ui-table-row", { key: row.tier }, [el("ui-text", {}, [s.word("tier", row.tier)]), tierModel(st, row), tierChosen(row)]))));
  }
  parts.push(el("ui-text", { size: "small", emphasis: "low" }, s.rich("tiersSub", { providers: providersLink(s) })));
  return el("ui-stack", { gap: 3 }, parts);
}

function docs(): ElementNode {
  return el("ui-stack", { gap: 2 }, [small(s.t("docsText")), el("ui-link", { href: DOCS }, [s.t("docsLink")])]);
}

function content(): ElementNode[] {
  const head: ElementNode[] = detecting ? [el("ui-spinner", { label: s.t("detecting") })] : [];
  if (status.state === "loading") return [...head, loading(s)];
  if (status.state === "failed") return [...head, failure(s.t("failed", { reason: status.reason })), section(s.t("docsHeading"), docs())];
  const st = status.value;
  return [
    ...head,
    el("ui-grid", { columns: 2, gap: 4 }, [section(s.t("providerHeading"), provider(st)), section(s.t("keyHeading"), key(st))]),
    section(s.t("modelsHeading"), models(st)),
    el("ui-grid", { columns: 2, gap: 4 }, [section(s.t("tiersHeading"), tiers(st)), section(s.t("docsHeading"), docs())]),
  ];
}

function drawMeta(): MutationRecord[] {
  if (!page) return [];
  const at = status.state === "ok" ? status.value.detectedAt : null;
  let line = "";
  if (status.state === "ok") line = at === null ? s.t("notDetected") : s.t("detected", { age: s.ago(at, now()) });
  return page.meta.fill(small(line));
}

function drawBody(): MutationRecord[] {
  if (!page) return [];
  return [...page.body.fill(el("ui-stack", { gap: 4 }, content())), ...drawMeta()];
}

function drawPage(): MutationRecord[] {
  const out: MutationRecord[] = page ? [remove(ROOT_ID, 0)] : [];
  page = build();
  out.push(insert(ROOT_ID, 0, page.root), ...drawBody());
  return out;
}

/** Each answer drawn; one the same as the last only moves the age line, so a focus is kept. */
const take = inOrder((v: Source<ProviderPluginStatus>) => {
  const same = JSON.stringify(v) === JSON.stringify(status);
  status = v;
  send(...(same ? drawMeta() : drawBody()));
});

/** Refresh: the providers' Detect, then the answer; the button disabled until it comes. */
async function detect(): Promise<void> {
  if (detecting || !page) return;
  detecting = true;
  send(setProp(page.toolbar, "items", refreshItems(true)), ...drawBody());
  try {
    await take(readStatus(true));
  } finally {
    detecting = false;
    if (page) send(setProp(page.toolbar, "items", refreshItems(false)), ...drawBody());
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
  const poll = poller<void>({
    read: async () => { if (!detecting) await take(readStatus(false)); },
    onAnswer: () => undefined,
    onError: (e) => { console.error("mammouth: the read failed", e); },
    everyMs: EVERY_MS,
    readOnStart: false,
  });
  poll.start();
  await take(readStatus(false));
});
