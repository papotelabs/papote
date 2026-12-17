// The OpenAI tab (`shell.tab` `openai`): Papote's OpenAI provider (its state, where its key comes
// from, its models) and the status of OpenAI's services. Read-only, no tool. Each source is read on
// its own (`provider.inspect`, `status.read`) and drawn when its answer comes, so one failing never
// hides the other. Refresh reads both again; Look again asks Papote to look at the provider again.
// Bundled into dist/views/openai.js.

import { ROOT_ID, el, insert, onEnvironmentChange, onInit, remove, send, setProp, type ElementNode, type MutationRecord, type ToolbarItem } from "@papote/plugin/view";
import { DEFAULT_REFRESH_MINUTES, type ProviderRead, type ProviderRow, type StatusRead } from "../shared/types.ts";
import {
  Region, STATUS_PAGE, failure, keyHelp, keyText, loading, overall, providerBadge, providersLink, reader, service, small, type Source,
} from "./draw.ts";
import { httpsOnly, isoMs, providerState } from "./model.ts";
import { startRefresher } from "./refresher.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let provider: Source<ProviderRead> = { state: "loading" };
let status: Source<StatusRead> = { state: "loading" };
let every = DEFAULT_REFRESH_MINUTES;
let looking = false;
let refreshing = false;
let page: ReturnType<typeof build> | null = null;

/** A section of the page: a panel with its heading (level 3), what stands beside it, and its body. */
function section(label: string, beside: ElementNode[], body: Region) {
  return el("ui-panel", { label }, [
    el("ui-stack", { gap: 3, pad: 4 }, [
      el("ui-row", { gap: 2, justify: "between", wrap: true }, [el("ui-heading", { level: 3 }, [label]), ...beside]),
      body.node,
    ]),
  ]);
}

/** The header's one action, Refresh, disabled while a refresh runs. */
const refreshItems = (busy: boolean): ToolbarItem[] => [{ key: "refresh", label: s.t("refresh"), icon: "refresh-cw", ...(busy ? { disabled: true } : {}) }];

function build() {
  const providerBody = new Region({ gap: 2 });
  const modelsBody = new Region({ gap: 2 });
  const statusBody = new Region({ gap: 3 });
  const readLine = new Region({});
  const toolbar = el("ui-page-toolbar", { label: s.t("actions"), overflowLabel: s.t("moreActions"), items: refreshItems(false) }, [], { press: () => void refreshNow() });
  const statusLink = el("ui-link", { href: STATUS_PAGE }, [s.t("svcLink")]);
  const lookAgain = el("ui-button", { icon: "refresh-cw", size: "small", emphasis: "low" }, [s.t("lookAgain")], { press: () => void lookAgainNow() });
  const root = el("ui-stack", { gap: 0 }, [
    el("ui-page-header", { title: s.t("title"), icon: "hexagon", meta: s.t("intro") }, [el("ui-page-meta", {}, [readLine.node]), toolbar]),
    el("ui-stack", { gap: 4, pad: 3 }, [
      section(s.t("providerHeading"), [lookAgain], providerBody),
      el("ui-grid", { columns: 2, gap: 4 }, [
        section(s.t("modelsHeading"), [], modelsBody),
        section(s.t("svcHeading"), [statusLink], statusBody),
      ]),
    ]),
  ]);
  return { root, providerBody, modelsBody, statusBody, readLine, lookAgain, toolbar, statusLink };
}

/** The facts of a row: the key's source (never the key) and how Papote found the provider. */
function facts(row: ProviderRow): ElementNode {
  const items = [el("ui-kv-item", { label: s.t("factKey") }, [row.key ? keyText(row.key, s) : s.t("key.none", {})])];
  if (row.detail) items.push(el("ui-kv-item", { label: s.t("factDetail") }, [row.detail]));
  return el("ui-kv", { label: s.t("providerHeading") }, items);
}

/** What the person should read under the facts, by the provider's state. */
function advice(row: ProviderRow, state: ReturnType<typeof providerState>): ElementNode {
  if ((state === "noKey" || state === "keyLocked") && row.key) return keyHelp(row.key, s);
  if (state === "unsupported") return el("ui-text", { tone: "warning" }, [s.t("unsupported")]);
  if (state === "problem") return el("ui-text", { tone: "warning" }, [s.t("problem", { detail: row.detail || (row.problem ?? "") })]);
  return el("ui-text", { size: "small", emphasis: "low" }, s.rich("providerSub", { providers: providersLink(s) }));
}

function drawProvider(read: ProviderRead): ElementNode {
  const state = providerState(read);
  const parts: ElementNode[] = [el("ui-row", { gap: 2, wrap: true }, [providerBadge(state, s)])];
  if (read.provider === null) {
    parts.push(el("ui-text", {}, s.rich("absent", { providers: providersLink(s) })));
  } else {
    parts.push(facts(read.provider), advice(read.provider, state));
  }
  if (looking) parts.push(el("ui-spinner", { label: s.t("lookingAgain") }));
  return el("ui-stack", { gap: 3 }, parts);
}

function drawModels(read: ProviderRead): ElementNode {
  const models = read.provider?.models ?? [];
  if (models.length === 0) return small(s.t("noModels"));
  return el("ui-stack", { gap: 1 }, models.map((m) => el("ui-row", { gap: 2, justify: "between", wrap: true }, [
    el("ui-text", {}, [m.label]),
    ...(m.label === m.id ? [] : [el("ui-code", {}, [m.id])]),
  ])));
}

function drawStatus(read: StatusRead): ElementNode {
  const st = read.status;
  const parts: ElementNode[] = [overall(st, s), el("ui-stack", { gap: 1 }, st.components.map((x) => service(x, s)))];
  if (st.incidents.length > 0) {
    parts.push(el("ui-heading", { level: 4 }, [s.t("incidents")]));
    for (const i of st.incidents) {
      const at = isoMs(i.updatedAt);
      const url = httpsOnly(i.url);
      parts.push(el("ui-stack", { gap: 1 }, [
        url ? el("ui-link", { href: url }, [i.name]) : el("ui-text", { emphasis: "high" }, [i.name]),
        small(s.t("incidentMeta", { status: s.word("inc", i.status), impact: i.impact || "–", time: at === null ? "–" : s.time(at) })),
        ...(i.latestUpdate ? [el("ui-text", { size: "small" }, [i.latestUpdate])] : []),
      ]));
    }
  }
  const updated = isoMs(st.updatedAt);
  const asked = s.plural("every", every);
  const foot = updated === null ? asked : s.t("statusFoot", { time: s.time(updated), every: asked });
  parts.push(small(st.incidents.length === 0 ? s.t("footNoIncident", { foot }) : foot));
  return el("ui-stack", { gap: 3 }, parts);
}

function draw<T>(region: Region, source: Source<T>, ok: (v: T) => ElementNode, failed: (reason: string) => string): MutationRecord[] {
  if (source.state === "loading") return region.fill(loading(s));
  if (source.state === "failed") return region.fill(failure(failed(source.reason)));
  return region.fill(ok(source.value));
}

function drawProviderRegions(): MutationRecord[] {
  if (!page) return [];
  const failed = (r: string) => s.t("providerFailed", { reason: r });
  return [...draw(page.providerBody, provider, drawProvider, failed), ...draw(page.modelsBody, provider, drawModels, failed)];
}

function drawStatusRegion(): MutationRecord[] {
  if (!page) return [];
  const out = draw(page.statusBody, status, drawStatus, (r) => s.t("svcFailed", { reason: r }));
  if (status.state === "ok") {
    out.push(
      ...page.readLine.fill(small(s.t("readAt", { time: s.time(status.value.readAt) }))),
      setProp(page.statusLink, "href", httpsOnly(status.value.status.url) ?? STATUS_PAGE),
    );
  }
  return out;
}

function drawPage(): MutationRecord[] {
  const out: MutationRecord[] = page ? [remove(ROOT_ID, 0)] : [];
  page = build();
  out.push(insert(ROOT_ID, 0, page.root), ...drawProviderRegions(), ...drawStatusRegion());
  return out;
}

/** The two sources, each drawn as its answer comes, an overtaken answer dropped. */
const reads = reader({
  provider: (v) => { provider = v; send(...drawProviderRegions()); },
  status: (v) => { status = v; send(...drawStatusRegion()); },
});

/** Reads both sources; the provider is left to a Look again that runs. */
const readAll = (fresh: boolean): Promise<void> => reads.all(fresh, !looking);

/** Refresh: reads both sources again, the button disabled until they answer. */
async function refreshNow(): Promise<void> {
  if (refreshing || !page) return;
  refreshing = true;
  send(setProp(page.toolbar, "items", refreshItems(true)));
  try {
    await readAll(true);
  } finally {
    refreshing = false;
    if (page) send(setProp(page.toolbar, "items", refreshItems(false)));
  }
}

/** Look again: Papote looks at the provider again (its key, its models). */
async function lookAgainNow(): Promise<void> {
  if (looking || !page) return;
  looking = true;
  send(setProp(page.lookAgain, "disabled", true), ...drawProviderRegions());
  await reads.provider(true);
  looking = false;
  if (page) send(setProp(page.lookAgain, "disabled", null), ...drawProviderRegions());
}

onEnvironmentChange(({ locale }, changed) => {
  if (!changed.includes("locale")) return;
  s = strings(locale);
  send(...drawPage());
});

onInit(async (_context, init) => {
  s = strings(init.locale);
  send(...drawPage());
  startRefresher(() => readAll(false), (m) => {
    every = m;
    send(...drawStatusRegion());
  });
  await readAll(false);
});
