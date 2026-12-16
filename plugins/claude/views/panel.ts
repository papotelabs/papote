// The Claude plugin's panel for the Dashboard (`dashboard.panel` `status`, titled Status): the
// service status and the plan quota, in a view the Dashboard hosts in a `ui-slot`. It draws only
// its content (the Dashboard draws the frame and the title) and never sees the layout.
//
// One column (`context.columns` 1): the overall service line and both meters. Two or more: the
// services and the quota in a two-column `ui-grid` that keeps both columns at any width
// (`fold: false`), the services listing only those that are not operational (else "All systems
// operational") and the open incidents; from three columns the meters sit side by side in a
// two-column grid of their own. Claude Code not installed or not signed in replaces the quota
// with what to do. `config` is not read: the panel has no setting. The services and the quota are
// `Region`s, each drawn again alone when its answer comes, so a focus elsewhere is kept.
// Bundled into dist/views/panel.js.

import {
  ROOT_ID, el, insert, onContext, onEnvironmentChange, onInit, remove, send, workspaceLink, type ElementNode, type MutationRecord,
} from "@papote/plugin/view";
import type { ClaudeCli, PlanUsage, StatusRead } from "../shared/types.ts";
import {
  Region, STATUS_PAGE, failure, loading, meter, overall, reader, service, signInHelp, small, providersLink, type Source,
} from "./draw.ts";
import { cliState, columnsOf, httpsOnly, meters, planMeters, planName, troubled } from "./model.ts";
import { startRefresher } from "./refresher.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let columns = 2;
let cli: Source<ClaudeCli> = { state: "loading" };
let quota: Source<PlanUsage | null> = { state: "loading" };
let status: Source<StatusRead> = { state: "loading" };
let page: { root: ElementNode; servicesBox: Region; planBox: Region } | null = null;

const now = () => Date.now();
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

/** Claude Code not installed or not signed in: what to do, in the quota's place. */
function cliBlock(c: ClaudeCli): ElementNode | null {
  const state = cliState(c);
  if (state === "missing") {
    return el("ui-stack", { gap: 1 }, [
      el("ui-text", { tone: "danger" }, [s.t("notInstalled")]),
      providersLink(s),
    ]);
  }
  if (state === "signedOut") return el("ui-stack", { gap: 1 }, [el("ui-text", { tone: "danger" }, [s.t("signedOut")]), signInHelp(s)]);
  return null;
}

/** The plan panel's heading: with the plan's name when the CLI says it. */
function planHeading(): string {
  const name = cli.state === "ok" && cli.value.signedIn ? planName(cli.value.subscription) : null;
  return name ? s.t("quotaHeadingPlan", { plan: name }) : s.t("quotaHeading");
}

function plan(): ElementNode {
  const blocked = cli.state === "ok" ? cliBlock(cli.value) : null;
  if (blocked) return blocked;
  if (quota.state === "loading") return loading(s);
  if (quota.state === "failed") return failure(s.t("quotaFailed", { reason: quota.reason }));
  const head: ElementNode[] = [];
  if (!narrow()) head.push(el("ui-heading", { level: 3 }, [planHeading()]));
  const p = quota.value;
  if (p === null) return el("ui-stack", { gap: 2 }, [...head, el("ui-text", { size: "small" }, [s.t("noTurn")])]);
  const t = now();
  // One column shows the plan's two windows only; each model's week waits for a wider panel.
  const list = narrow() ? planMeters(meters(p, t)) : meters(p, t);
  const meterNodes = list.map((m) => meter(m, s, t, { short: narrow(), withTime: !narrow() }));
  const parts: ElementNode[] = [...head];
  if (columns >= 3 && meterNodes.length > 0) parts.push(el("ui-grid", { columns: 2, gap: 3, fold: false }, meterNodes));
  else parts.push(...meterNodes);
  if (list.length === 0) parts.push(small(s.t("noWindow")));
  if (p.status === "rejected") parts.push(el("ui-text", { tone: "danger", size: "small" }, [s.t("limitReached")]));
  if (typeof p.reportedAt === "number") parts.push(small(s.t("asOf", { age: s.ago(p.reportedAt, t) })));
  return el("ui-stack", { gap: 2 }, parts);
}

function build(): NonNullable<typeof page> {
  const servicesBox = new Region({});
  const planBox = new Region({});
  const open = el("ui-link", { href: workspaceLink(["claude"]) }, [s.t("openTab")]);
  // Wide: the link closes the services column, which is shorter than the quota, so it sits
  // right under the status page's link rather than under the quota's last line.
  const root = narrow()
    ? el("ui-stack", { gap: 3 }, [servicesBox.node, planBox.node, open])
    : el("ui-grid", { columns: 2, gap: 4, fold: false }, [el("ui-stack", { gap: 2 }, [servicesBox.node, open]), planBox.node]);
  return { root, servicesBox, planBox };
}

const drawServices = (): MutationRecord[] => (page ? page.servicesBox.fill(services()) : []);
const drawPlan = (): MutationRecord[] => (page ? page.planBox.fill(plan()) : []);

/** Draws the whole panel again (a new width or locale). */
function redraw(): void {
  const out: MutationRecord[] = page ? [remove(ROOT_ID, 0)] : [];
  page = build();
  out.push(insert(ROOT_ID, 0, page.root), ...drawServices(), ...drawPlan());
  send(...out);
}

/** The three sources, each drawn as its answer comes, an overtaken answer dropped. */
const reads = reader({
  cli: (v) => { cli = v; send(...drawPlan()); },
  quota: (v) => { quota = v; send(...drawPlan()); },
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
