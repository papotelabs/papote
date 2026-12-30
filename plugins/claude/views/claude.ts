// The Claude tab (`shell.tab` `claude`): Claude Code as Papote's provider detected it, how it is
// signed in, the plan quota of the last Claude Code turn, and the status of Claude's services.
// Read-only, no tool. Each source is read on its own (`cli.inspect`, `quota.read`, `status.read`)
// and drawn when its answer comes, so one failing never hides the others. Refresh, the header's
// one action, asks the core to detect Claude Code again (about 10 s) and reads all three again.
// A quota whose reading still runs is asked again by itself while the tab is shown (pending.ts).
// Bundled into dist/views/claude.js.

import { drawSource, drawStatusSource, fact, foundCli, refreshItems, section, startTab, statusDetail, swapPage, tabActions } from "@papote/plugin/provider";
import { el, onDispose, onVisibilityChange, send, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { ClaudeCli, StatusRead } from "../shared/types.ts";
import {
  Region, cliAbsent, cliPlace, followQuota, meter, naming, overall, quotaPlace, reader, sentence, service, signInHelp, slowQuota, small, STATUS_PAGE,
  updatingLine, type Quota, type Source,
} from "./draw.ts";
import { cliState, meters, planName } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let cli: Source<ClaudeCli> = { state: "loading" };
let quota: Source<Quota> = { state: "loading" };
let status: Source<StatusRead> = { state: "loading" };
let page: ReturnType<typeof build> | null = null;

const now = () => Date.now();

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
      section(s.t("cliHeading"), [], cliBody.node),
      el("ui-grid", { columns: 2, gap: 4 }, [
        section(s.t("authHeading"), [], authBody.node),
        section(s.t("quotaHeading"), [], quotaBody.node),
      ]),
      section(s.t("svcHeading"), [statusLink], statusBody.node),
    ]),
  ]);
  return { root, cliBody, authBody, quotaBody, statusBody, readLine, toolbar, statusLink };
}

/** The account signed in, its organization after it when said. Only drawn: never sent or logged. */
function account(c: ClaudeCli): string {
  if (!c.email) return s.t("unknown");
  return c.orgName ? s.t("accountOrg", { email: c.email, org: c.orgName }) : c.email;
}

function drawCli(c: ClaudeCli) {
  const state = cliState(c);
  // Not set up, with the one thing to do: no badge, no fact, no failure.
  if (state === "missing") return el("ui-stack", { gap: 3 }, cliAbsent(s));
  const facts = [
    fact(s.t("factVersion"), c.version ?? s.t("unknown"), Boolean(c.version)),
    fact(s.t("factProgram"), c.path ?? s.t("unknown"), Boolean(c.path)),
  ];
  return foundCli(s, facts, { problem: state === "problem" ? c.problem ?? "" : null, looking: looking() });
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

function drawQuota(q: Quota) {
  const slow = slowQuota(q, s);
  if (slow) return slow;
  const plan = q.plan;
  if (plan === null) return el("ui-empty", { title: s.t("noTurn"), text: s.t("noTurnText"), icon: "bot" });
  const t = now();
  const parts: ElementNode[] = [];
  if (typeof plan.reportedAt === "number") parts.push(el("ui-text", { emphasis: "low" }, [s.t("asOf", { age: s.ago(plan.reportedAt, t) })]));
  if (q.pending) parts.push(updatingLine(s));
  const list = meters(plan, t);
  for (const m of list) parts.push(meter(m, s, t, { short: false, withTime: true }));
  if (list.length === 0) parts.push(small(s.t("noWindow")));
  if (plan.status === "rejected") parts.push(el("ui-text", { tone: "danger" }, [s.t("limitReached")]));
  if (plan.usingOverage) parts.push(small(s.t("overage")));
  return el("ui-stack", { gap: 3 }, parts);
}

const drawStatus = (read: StatusRead) =>
  statusDetail(read.status, s, { overall: overall(read.status, s), service: (x) => service(x, s) });

/** Claude Code's card and the sign-in's, which the same answer draws. */
const drawCliRegion = (): MutationRecord[] => (page
  ? [...drawSource(page.cliBody, cli, s, drawCli, (r) => sentence(s.t("cliFailed", { reason: r })), cliPlace(s)), ...page.authBody.fill(drawSignIn())]
  : []);
const drawQuotaRegion = () => (page ? drawSource(page.quotaBody, quota, naming(s, "readingQuota"), drawQuota, (r) => sentence(s.t("quotaFailed", { reason: r })), quotaPlace(s)) : []);
const drawStatusRegion = () => (page ? drawStatusSource(page, status, naming(s, "readingStatus"), drawStatus, STATUS_PAGE) : []);

function drawPage(): MutationRecord[] {
  const next = build();
  const out = swapPage(page, next);
  page = next;
  out.push(...drawCliRegion(), ...drawQuotaRegion(), ...drawStatusRegion());
  return out;
}

/** The three sources, each drawn as its answer comes, an overtaken answer dropped; a quota still read is asked again (pending.ts). */
const reads = reader({
  cli: (v) => { cli = v; send(...drawCliRegion()); },
  quota: (v) => { quota = follow.seen(v); send(...drawQuotaRegion()); },
  status: (v) => { status = v; send(...drawStatusRegion()); },
});
const follow = followQuota(() => void reads.quota(), () => s);
onVisibilityChange((shown) => { follow.setVisible(shown); });
onDispose(() => { follow.dispose(); });

/** Refresh has the core detect Claude Code again and reads the three sources again, the quota once more when Claude Code is known. */
const { looking, readAll, refreshNow } = tabActions({ page: () => page, strings: () => s, reads, readExtra: reads.quota, drawCli: () => drawCliRegion() });

startTab({ name: "claude", strings, setStrings: (next) => { s = next; }, drawPage, readAll });
