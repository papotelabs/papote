// The Claude tab (`shell.tab` `claude`): Claude Code as Papote's provider detected it, how it is
// signed in, the plan quota of the last Claude Code turn, and the status of Claude's services.
// Read-only, no tool. Each source is read on its own (`cli.inspect`, `quota.read`, `status.read`)
// and drawn when its answer comes, so one failing never hides the others. Refresh, the header's
// one action, asks the core to detect Claude Code again (about 10 s) and reads all three again.
// Bundled into dist/views/claude.js.

import { drawSource, refreshItems, startTab, statusAside, tabActions } from "@papote/plugin/provider";
import { ROOT_ID, el, insert, remove, send, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { ClaudeCli, PlanUsage, StatusRead } from "../shared/types.ts";
import {
  Region, cliAbsent, meter, naming, overall, reader, sentence, service, signInHelp, small, providersLink, STATUS_PAGE, type Source,
} from "./draw.ts";
import { cliState, httpsOnly, isoMs, meters, planName } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let cli: Source<ClaudeCli> = { state: "loading" };
let quota: Source<PlanUsage | null> = { state: "loading" };
let status: Source<StatusRead> = { state: "loading" };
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

function build() {
  const cliBody = new Region({ gap: 2 });
  const authBody = new Region({ gap: 2 });
  const quotaBody = new Region({ gap: 3 });
  const statusBody = new Region({ gap: 3 });
  const readLine = new Region({});
  const toolbar = el("ui-page-toolbar", { label: s.t("actions"), overflowLabel: s.t("moreActions"), items: refreshItems(s, false) }, [], { press: () => void refreshNow() });
  const statusLink = el("ui-link", { href: STATUS_PAGE }, [s.t("svcLink")]);
  const root = el("ui-stack", { gap: 0 }, [
    el("ui-page-header", { title: s.t("title"), icon: "bot", meta: s.t("intro") }, [el("ui-page-meta", {}, [readLine.node]), toolbar]),
    el("ui-stack", { gap: 4, pad: 3 }, [
      section(s.t("cliHeading"), [], cliBody),
      el("ui-grid", { columns: 2, gap: 4 }, [
        section(s.t("authHeading"), [], authBody),
        section(s.t("quotaHeading"), [], quotaBody),
      ]),
      section(s.t("svcHeading"), [statusLink], statusBody),
    ]),
  ]);
  return { root, cliBody, authBody, quotaBody, statusBody, readLine, toolbar, statusLink };
}

const fact = (label: string, value: string, mono = false) => el("ui-kv-item", { label, ...(mono ? { mono } : {}) }, [value]);

/** The account signed in, its organization after it when said. Only drawn: never sent or logged. */
function account(c: ClaudeCli): string {
  if (!c.email) return s.t("unknown");
  return c.orgName ? s.t("accountOrg", { email: c.email, org: c.orgName }) : c.email;
}

function drawCli(c: ClaudeCli) {
  const state = cliState(c);
  // Not set up, with the one thing to do: no badge, no fact, no failure.
  if (state === "missing") return el("ui-stack", { gap: 3 }, cliAbsent(s));
  const badges = [el("ui-status", { state: "succeeded" }, [s.t("found")])];
  if (state === "problem") badges.push(el("ui-status", { state: "warning" }, [s.t("unusable")]));
  const parts: ElementNode[] = [
    el("ui-row", { gap: 2, wrap: true }, badges),
    el("ui-kv", { label: s.t("cliHeading") }, [
      fact(s.t("factVersion"), c.version ?? s.t("unknown"), Boolean(c.version)),
      fact(s.t("factProgram"), c.path ?? s.t("unknown"), Boolean(c.path)),
    ]),
  ];
  if (looking()) parts.push(el("ui-spinner", { label: s.t("lookingAgain") }));
  parts.push(state === "problem"
    ? el("ui-text", { tone: "warning" }, [sentence(s.t("problem", { problem: c.problem ?? "" }))])
    : el("ui-text", { size: "small", emphasis: "low" }, s.rich("cliSub", { providers: providersLink(s.locale) })));
  return el("ui-stack", { gap: 3 }, parts);
}

/** The sign-in, which only a Claude Code that is found has: the plan and the account, or what to run. */
function drawSignIn(): ElementNode {
  if (cli.state !== "ok" || !cli.value.found) return small(s.t("authLater"));
  const c = cli.value;
  if (!c.signedIn) {
    return el("ui-stack", { gap: 3 }, [
      el("ui-row", {}, [el("ui-status", { state: "failed", icon: "lock" }, [s.t("notSignedIn")])]),
      el("ui-text", { tone: "danger" }, [s.t("signedOut")]),
      signInHelp(s),
    ]);
  }
  const facts = [fact(s.t("factPlan"), planName(c.subscription) ?? s.t("unknown"))];
  if (c.signInMethod) facts.push(fact(s.t("factMethod"), c.signInMethod));
  facts.push(fact(s.t("factAccount"), account(c)));
  return el("ui-stack", { gap: 3 }, [el("ui-row", {}, [el("ui-status", { state: "succeeded" }, [s.t("signedIn")])]), el("ui-kv", { label: s.t("authHeading") }, facts)]);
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
  return el("ui-stack", { gap: 3 }, parts);
}

/** Claude Code's card and the sign-in's, which the same answer draws. */
const drawCliRegion = (): MutationRecord[] => (page
  ? [...drawSource(page.cliBody, cli, s, drawCli, (r) => sentence(s.t("cliFailed", { reason: r }))), ...page.authBody.fill(drawSignIn())]
  : []);
const drawQuotaRegion = () => (page ? drawSource(page.quotaBody, quota, naming(s, "readingQuota"), drawQuota, (r) => sentence(s.t("quotaFailed", { reason: r }))) : []);
const drawStatusRegion = (): MutationRecord[] => (page
  ? [...drawSource(page.statusBody, status, naming(s, "readingStatus"), drawStatus, (r) => s.t("svcFailed", { reason: r })), ...statusAside(page, status, s, STATUS_PAGE)]
  : []);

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

/** Refresh has the core detect Claude Code again and reads the three sources again, the quota once more when Claude Code is known. */
const { looking, readAll, refreshNow } = tabActions({ page: () => page, strings: () => s, reads, readExtra: reads.quota, drawCli: () => drawCliRegion() });

startTab({ name: "claude", strings, setStrings: (next) => { s = next; }, drawPage, readAll, setEvery: () => undefined });
