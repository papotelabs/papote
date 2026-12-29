// The tab of a key-based provider plugin (`shell.tab`, its id the plugin's): Papote's provider
// as it last detected it (its state and detail, where its API key comes from or that the
// provider refused it, its models with their prices, its tiers) and a link to a page of the
// provider's own. Read-only, no tool. `status.read` is read on start, every minute while the tab
// is shown (what the core holds: no network), and with `refresh` on Refresh, which runs the
// providers' Detect again. A plugin's `views/<id>.ts` calls `startTab` with what it is.

import { ROOT_ID, el, insert, onEnvironmentChange, onInit, poller, remove, send, setProp, type ElementNode, type MutationRecord, type ToolbarItem } from "@papote/plugin/view";
import { askedAgain, providerLink, section as providerSection } from "@papote/plugin/provider";
import type { KeyedProvider } from "./plugin.ts";
import type { ModelPriceUsd, ProviderModel, ProviderPluginStatus, TierRow } from "./types.ts";
import {
  Region, failedPlace, inOrder, keyAdvice, keyBadge, loading, providersLink, readStatus, readWorked, sentence, small, stateBadge, updatedLine, type Source,
} from "./draw.ts";
import { chosenBy, modelLabel, pricedCount } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

/** How often the tab reads the core's state again while shown. */
const EVERY_MS = 60_000;

/** The page as drawn: its root, the two parts drawn again, and the toolbar. */
interface Page {
  root: ElementNode;
  body: Region;
  meta: Region;
  toolbar: ElementNode<"ui-page-toolbar">;
}

/** One tab's state. */
interface Tab {
  s: Strings;
  status: Source<ProviderPluginStatus>;
  detecting: boolean;
  page: Page | null;
  /** Retry of a failed read: the state read again. */
  retry: () => void;
}

/** A section of the page: the provider tabs' one section, its heading level 3 under the page's title. */
const section = (label: string, body: ElementNode) => providerSection(label, [], body);

/** The header's one action, Refresh, disabled while a Detect runs. */
const refreshItems = (s: Strings, busy: boolean): ToolbarItem[] => [{ key: "refresh", label: s.t("refresh"), icon: "refresh-cw", ...(busy ? { disabled: true } : {}) }];

function build(tab: Tab, refresh: () => void): Page {
  const { s } = tab;
  const body = new Region({ gap: 4, pad: 3 });
  const meta = new Region({});
  const toolbar = el("ui-page-toolbar", { label: s.t("actions"), overflowLabel: s.t("moreActions"), items: refreshItems(s, tab.detecting) }, [], { press: refresh });
  const root = el("ui-stack", { gap: 0 }, [
    el("ui-page-header", { title: s.t("title"), icon: s.plugin.icon, meta: s.t("intro") }, [el("ui-page-meta", {}, [meta.node]), toolbar]),
    body.node,
  ]);
  return { root, body, meta, toolbar };
}

function provider(st: ProviderPluginStatus, s: Strings): ElementNode {
  const badges = [
    stateBadge(st, s),
    st.isDefault ? el("ui-status", { state: "succeeded", icon: "star" }, [s.t("isDefault")]) : el("ui-status", { state: "idle" }, [s.t("notDefault")]),
  ];
  const parts: ElementNode[] = [el("ui-row", { gap: 2, wrap: true }, badges)];
  // The backend's sentence, but for a missing key: the badge says it, and the API key card what to do.
  if (st.detail && st.problem !== "no-key") parts.push(el("ui-text", st.problem ? { tone: "warning" } : {}, [sentence(st.detail)]));
  parts.push(el("ui-text", { size: "small", emphasis: "low" }, s.rich("providerSub", { providers: providersLink(s) })));
  return el("ui-stack", { gap: 3 }, parts);
}

function key(st: ProviderPluginStatus, s: Strings): ElementNode {
  const badge = keyBadge(st, s);
  return el("ui-stack", { gap: 3 }, [...(badge ? [el("ui-row", { gap: 2, wrap: true }, [badge])] : []), ...keyAdvice(st, s)]);
}

/** A price cell: the amount in US dollars, or "Not known" when Papote's table has none. */
function priceCell(s: Strings, price: ModelPriceUsd | null, side: "input" | "output"): ElementNode {
  return price === null ? el("ui-text", { emphasis: "low" }, [s.t("noPrice")]) : el("ui-text", {}, [s.usd(price[side])]);
}

function modelRow(s: Strings, m: ProviderModel): ElementNode {
  return el("ui-table-row", { key: m.id }, [el("ui-text", {}, [m.label]), el("ui-code", {}, [m.id]), priceCell(s, m.price, "input"), priceCell(s, m.price, "output")]);
}

/** Where the list comes from: the API, the built-in list as asked, or the built-in list after the API failed. */
function source(st: ProviderPluginStatus): "fromApi" | "fromBuiltIn" | "fromBuiltInFailed" {
  if (st.modelsFrom === "api") return "fromApi";
  return st.listFailed ? "fromBuiltInFailed" : "fromBuiltIn";
}

function models(st: ProviderPluginStatus, s: Strings): ElementNode {
  const count = s.plural("models", st.models.length);
  const parts: ElementNode[] = [el("ui-text", {}, [s.t(source(st), { models: count })])];
  if (st.listFailed) parts.push(el("ui-text", { tone: "warning", size: "small" }, [s.t("listFailed", { reason: st.listFailed })]));
  if (st.models.length === 0) {
    parts.push(small(s.t("noModels")));
    return el("ui-stack", { gap: 3 }, parts);
  }
  const columns = [
    { label: s.t("colModel") },
    { label: s.t("colId") },
    { label: s.t("colInput"), align: "end" as const },
    { label: s.t("colOutput"), align: "end" as const },
  ];
  parts.push(el("ui-table", { label: s.t("modelsHeading"), columns }, st.models.map((m) => modelRow(s, m))));
  parts.push(small(s.t(pricedCount(st) === 0 ? "noPrices" : "pricesNote")));
  return el("ui-stack", { gap: 3 }, parts);
}

function tierModel(st: ProviderPluginStatus, s: Strings, row: TierRow): ElementNode {
  if (row.model === null) {
    return el("ui-text", { tone: "warning" }, [row.standsIn ? s.t("standsIn", { tier: s.word("tier", row.standsIn) }) : s.t("unmapped")]);
  }
  const label = modelLabel(st, row.model);
  return label === row.model ? el("ui-code", {}, [row.model]) : el("ui-text", {}, [label]);
}

function tierChosen(s: Strings, row: TierRow): ElementNode {
  const chosen = chosenBy(row);
  if (chosen === "gone") return el("ui-text", { tone: "warning", size: "small" }, [s.t("chosenGone", { model: row.saved ?? "" })]);
  return el("ui-text", { size: "small", emphasis: "low" }, [s.t(chosen === "you" ? "chosenYou" : "chosenPapote")]);
}

function tiers(st: ProviderPluginStatus, s: Strings): ElementNode {
  const parts: ElementNode[] = [];
  if (st.tiers.length === 0) {
    parts.push(small(s.t("noTiers")));
  } else {
    parts.push(el("ui-table", { label: s.t("tiersHeading"), columns: [{ label: s.t("colTier") }, { label: s.t("colModel") }, { label: s.t("colChosen") }] },
      st.tiers.map((row) => el("ui-table-row", { key: row.tier }, [el("ui-text", {}, [s.word("tier", row.tier)]), tierModel(st, s, row), tierChosen(s, row)]))));
  }
  parts.push(el("ui-text", { size: "small", emphasis: "low" }, s.rich("tiersSub", { providers: providersLink(s) })));
  return el("ui-stack", { gap: 3 }, parts);
}

/** The last section: the page of the provider's own, a plain link opened outside. */
function outside(s: Strings): ElementNode {
  const body = el("ui-stack", { gap: 2 }, [small(s.t("outsideText")), providerLink(s.plugin.outside, s.t("outsideLink"))]);
  return section(s.t("outsideHeading"), body);
}

/** The sections of a read status: side by side in twos, the models alone on their row: four columns need the width, or a price breaks in two. */
function sections(st: ProviderPluginStatus, s: Strings): ElementNode[] {
  const pair = (a: ElementNode, b: ElementNode) => el("ui-grid", { columns: 2, gap: 4 }, [a, b]);
  const top = pair(section(s.t("providerHeading"), provider(st, s)), section(s.t("keyHeading"), key(st, s)));
  const modelList = section(s.t("modelsHeading"), models(st, s));
  const tierList = section(s.t("tiersHeading"), tiers(st, s));
  return [top, modelList, pair(tierList, outside(s))];
}

function content(tab: Tab): ElementNode[] {
  const { s, status } = tab;
  const head: ElementNode[] = tab.detecting ? [el("ui-spinner", { label: s.t("detecting") })] : [];
  if (status.state === "loading") return [...head, loading(s)];
  // A failed read: the toast, and in its place the empty state "not loaded" with Retry.
  if (status.state === "failed") return [...head, failedPlace(s, status.reason, tab.retry, true), outside(s)];
  readWorked(s);
  return [...head, ...sections(status.value, s)];
}

/** The header's one time: when the providers were last detected. */
function drawMeta(tab: Tab): MutationRecord[] {
  if (!tab.page) return [];
  const { s, status } = tab;
  return tab.page.meta.fill(updatedLine(s.locale, status.state === "ok" ? status.value.detectedAt : null));
}

function drawBody(tab: Tab): MutationRecord[] {
  if (!tab.page) return [];
  return [...tab.page.body.fill(el("ui-stack", { gap: 4 }, content(tab))), ...drawMeta(tab)];
}

/** Starts `plugin`'s tab: to call once, from the view's module. */
export function startTab(plugin: KeyedProvider): void {
  const tab: Tab = { s: strings(plugin, "en"), status: { state: "loading" }, detecting: false, page: null, retry: () => undefined };

  /** Each answer drawn; one the same as the last only moves the age line, so a focus is kept. */
  const take = inOrder((v: Source<ProviderPluginStatus>) => {
    // A failure is drawn again whole, so a Retry that fails alike tells it again.
    const same = v.state !== "failed" && JSON.stringify(v) === JSON.stringify(tab.status);
    tab.status = v;
    send(...(same ? drawMeta(tab) : drawBody(tab)));
  });
  tab.retry = () => { void take(readStatus(plugin, false)); };

  /** Refresh: the providers' Detect, then the answer; the button disabled until it comes. */
  async function detect(): Promise<void> {
    if (tab.detecting || !tab.page) return;
    tab.detecting = true;
    // Asked by the person: a failure that stays is told again.
    askedAgain();
    send(setProp(tab.page.toolbar, "items", refreshItems(tab.s, true)), ...drawBody(tab));
    try {
      await take(readStatus(plugin, true));
    } finally {
      tab.detecting = false;
      if (tab.page) send(setProp(tab.page.toolbar, "items", refreshItems(tab.s, false)), ...drawBody(tab));
    }
  }

  function drawPage(): MutationRecord[] {
    const out: MutationRecord[] = tab.page ? [remove(ROOT_ID, 0)] : [];
    tab.page = build(tab, () => void detect());
    out.push(insert(ROOT_ID, 0, tab.page.root), ...drawBody(tab));
    return out;
  }

  onEnvironmentChange(({ locale }, changed) => {
    if (!changed.includes("locale")) return;
    tab.s = strings(plugin, locale);
    send(...drawPage());
  });

  onInit(async (_context, init) => {
    tab.s = strings(plugin, init.locale);
    send(...drawPage());
    const poll = poller<void>({
      read: async () => { if (!tab.detecting) await take(readStatus(plugin, false)); },
      onAnswer: () => undefined,
      onError: (e) => { console.error("%s: the read failed", plugin.id, e); },
      everyMs: EVERY_MS,
      readOnStart: false,
    });
    poll.start();
    await take(readStatus(plugin, false));
  });
}
