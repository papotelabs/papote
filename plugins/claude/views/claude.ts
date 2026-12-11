// The Claude tab (`shell.tab` `claude`): Claude Code as Papote's provider detected it, the plan
// quota of the last Claude Code turn, and the status of Claude's services. Read-only, no tool.
// Each section is read on its own (`cli.inspect`, `quota.read`, `status.read`) and drawn when its
// answer comes, so one failing never hides the others. Refresh reads all three again; Look again
// asks the core to detect Claude Code again (about 10 s). Bundled into dist/views/claude.js.

import { ROOT_ID, el, insert, onEnvironmentChange, onInit, remove, send, setProp, type ElementNode, type MutationRecord, type ToolbarItem } from "@papote/plugin/view";
import { DEFAULT_REFRESH_MINUTES, type ClaudeCli, type PlanUsage, type StatusRead } from "../shared/types.ts";
import {
  Region, failure, loading, meter, overall, reader, service, signInHelp, small, providersLink, STATUS_PAGE, type Source,
} from "./draw.ts";
import { cliState, httpsOnly, isoMs, meters, planName } from "./model.ts";
import { startRefresher } from "./refresher.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let cli: Source<ClaudeCli> = { state: "loading" };
let quota: Source<PlanUsage | null> = { state: "loading" };
let status: Source<StatusRead> = { state: "loading" };
let every = DEFAULT_REFRESH_MINUTES;
let looking = false;
let refreshing = false;
let page: ReturnType<typeof build> | null = null;

const now = () => Date.now();

/** A section of the page: a panel with its heading (level 3, under the page's title), what stands beside it, and its body. */
function section(label: string, beside: ReturnType<typeof el>[], body: Region) {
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
  const cliBody = new Region({ gap: 2 });
  const quotaBody = new Region({ gap: 3 });
  const statusBody = new Region({ gap: 3 });
  const readLine = new Region({});
  const toolbar = el("ui-page-toolbar", { label: s.t("actions"), overflowLabel: s.t("moreActions"), items: refreshItems(false) }, [], { press: () => void refreshNow() });
  const statusLink = el("ui-link", { href: STATUS_PAGE }, [s.t("svcLink")]);
  const lookAgain = el("ui-button", { icon: "refresh-cw", size: "small", emphasis: "low" }, [s.t("lookAgain")], { press: () => void detect() });
  const root = el("ui-stack", { gap: 0 }, [
    el("ui-page-header", { title: s.t("title"), icon: "bot", meta: s.t("intro") }, [el("ui-page-meta", {}, [readLine.node]), toolbar]),
    el("ui-stack", { gap: 4, pad: 3 }, [
      section(s.t("cliHeading"), [lookAgain], cliBody),
      el("ui-grid", { columns: 2, gap: 4 }, [
        section(s.t("quotaHeading"), [], quotaBody),
        section(s.t("svcHeading"), [statusLink], statusBody),
      ]),
    ]),
  ]);
  return { root, cliBody, quotaBody, statusBody, readLine, lookAgain, toolbar, statusLink };
}

function cliBadges(c: ClaudeCli, state: ReturnType<typeof cliState>): ElementNode[] {
  const badges = [
    c.found ? el("ui-status", { state: "succeeded" }, [s.t("found")]) : el("ui-status", { state: "failed" }, [s.t("notFound")]),
  ];
  if (c.found) {
    badges.push(c.signedIn
      ? el("ui-status", { state: "succeeded" }, [s.t("signedIn")])
      : el("ui-status", { state: "failed", icon: "lock" }, [s.t("notSignedIn")]));
  }
  if (state === "problem") badges.push(el("ui-status", { state: "warning" }, [s.t("unusable")]));
  return badges;
}

/** The account signed in, its organization after it when said. Only drawn: never sent or logged. */
function account(c: ClaudeCli): string {
  if (!c.email) return s.t("unknown");
  return c.orgName ? s.t("accountOrg", { email: c.email, org: c.orgName }) : c.email;
}

function cliFacts(c: ClaudeCli): ElementNode {
  const fact = (label: string, value: string, mono = false) => el("ui-kv-item", { label, ...(mono ? { mono } : {}) }, [value]);
  const facts = [
    fact(s.t("factVersion"), c.version ?? s.t("unknown"), Boolean(c.version)),
    fact(s.t("factProgram"), c.path ?? s.t("unknown"), Boolean(c.path)),
  ];
  if (c.signedIn) {
    facts.push(fact(s.t("factPlan"), planName(c.subscription) ?? s.t("unknown")));
    if (c.signInMethod) facts.push(fact(s.t("factMethod"), c.signInMethod));
    facts.push(fact(s.t("factAccount"), account(c)));
  }
  if (typeof c.detectedAt === "number") facts.push(fact(s.t("factDetected"), s.ago(c.detectedAt, now())));
  return el("ui-kv", { label: s.t("cliHeading") }, facts);
}

/** What the person should read under the badges, by the CLI's state. */
function cliAdvice(c: ClaudeCli, state: ReturnType<typeof cliState>): ElementNode[] {
  if (state === "missing") {
    return [el("ui-text", { size: "small" }, s.rich("missing", { providers: providersLink(s) }))];
  }
  if (state === "signedOut") return [el("ui-text", { tone: "danger" }, [s.t("signedOut")]), signInHelp(s)];
  if (state === "problem") return [el("ui-text", { tone: "warning" }, [s.t("problem", { problem: c.problem ?? "" })])];
  return [el("ui-text", { size: "small", emphasis: "low" }, s.rich("cliSub", { providers: providersLink(s) }))];
}

function drawCli(c: ClaudeCli) {
  const state = cliState(c);
  const parts: ElementNode[] = [el("ui-row", { gap: 2, wrap: true }, cliBadges(c, state))];
  if (c.found) parts.push(cliFacts(c));
  if (looking) parts.push(el("ui-spinner", { label: s.t("lookingAgain") }));
  parts.push(...cliAdvice(c, state));
  return el("ui-stack", { gap: 3 }, parts);
}

function drawQuota(plan: PlanUsage | null) {
  if (plan === null) return el("ui-empty", { title: s.t("noTurn"), text: s.t("noTurnText"), icon: "bot" });
  const t = now();
  const parts: ElementNode[] = [];
  if (typeof plan.reportedAt === "number") parts.push(el("ui-text", { emphasis: "low" }, [s.t("asOf", { age: s.ago(plan.reportedAt, t) })]));
  const list = meters(plan, t);
  for (const m of list) parts.push(meter(m, s, t, { short: false, withTime: true }));
  if (list.length === 0) parts.push(small(s.t("noWindow")));
  if (plan.status === "rejected") parts.push(el("ui-text", { tone: "danger" }, [s.t("limitReached")]));
  if (plan.usingOverage) parts.push(small(s.t("overage")));
  return el("ui-stack", { gap: 3 }, parts);
}

function drawStatus(read: StatusRead) {
  const st = read.status;
  const parts: ElementNode[] = [
    overall(st, s),
    el("ui-stack", { gap: 1 }, st.components.map((x) => service(x, s))),
  ];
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

function draw<T>(region: Region, source: Source<T>, ok: (v: T) => ReturnType<typeof el>, failed: (reason: string) => string): MutationRecord[] {
  if (source.state === "loading") return region.fill(loading(s));
  if (source.state === "failed") return region.fill(failure(failed(source.reason)));
  return region.fill(ok(source.value));
}

const drawCliRegion = () => (page ? draw(page.cliBody, cli, drawCli, (r) => s.t("cliFailed", { reason: r })) : []);
const drawQuotaRegion = () => (page ? draw(page.quotaBody, quota, drawQuota, (r) => s.t("quotaFailed", { reason: r })) : []);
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
  out.push(insert(ROOT_ID, 0, page.root), ...drawCliRegion(), ...drawQuotaRegion(), ...drawStatusRegion());
  return out;
}

/** The three sources, each drawn as its answer comes, an overtaken answer dropped. */
const reads = reader({
  cli: (v) => { cli = v; send(...drawCliRegion()); },
  quota: (v) => { quota = v; send(...drawQuotaRegion()); },
  status: (v) => { status = v; send(...drawStatusRegion()); },
});

/** Reads the three sources; Claude Code is left to a Detect that runs. */
const readAll = (fresh: boolean): Promise<void> => reads.all(fresh, !looking);

/** Refresh: reads the three sources again, the button disabled until they answer. */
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

/** Look again: the core detects Claude Code again, then the quota is read again. */
async function detect(): Promise<void> {
  if (looking || !page) return;
  looking = true;
  send(setProp(page.lookAgain, "disabled", true), ...drawCliRegion());
  await reads.cli(true);
  looking = false;
  if (page) send(setProp(page.lookAgain, "disabled", null), ...drawCliRegion());
  await reads.quota();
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
