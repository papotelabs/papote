// The Claude plugin's panel for the Dashboard (`dashboard.panel` `status`, titled Claude): the
// service status and the plan quota, in a view the Dashboard hosts in a `ui-slot`. It draws only
// its content (the Dashboard draws the frame and the title) and never sees the layout.
//
// One column (`context.columns` 1): the overall service line and both meters. Two or more: the
// services and the quota in a two-column `ui-grid` that keeps both columns at any width
// (`fold: false`), the services drawn compact (panelServices.ts: one overall badge beside the
// heading, the services that are not operational, the open incidents); from three columns the
// meters sit side by side in a two-column grid of their own. A quiet footer (the status page; no
// link to the Claude tab, hidden until the person shows it) closes the services column, or the
// panel at one column. Claude Code not set up or not signed in replaces the quota with what to do. `config` is not read: the panel has no
// setting. The services and the quota are `Region`s, each drawn again alone when its answer
// comes, so a focus elsewhere is kept. Bundled into dist/views/panel.js.

import { startPanel } from "@papote/plugin/provider";
import { ROOT_ID, el, insert, remove, send, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { ClaudeCli, PlanUsage, StatusRead } from "../shared/types.ts";
import { Region, cliAbsent, failure, loading, meter, naming, reader, sentence, signInHelp, small, type Source } from "./draw.ts";
import { cliState, meters, planMeters, planName } from "./model.ts";
import { footer, servicesColumn, statusPageOf } from "./panelServices.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let columns = 2;
let cli: Source<ClaudeCli> = { state: "loading" };
let quota: Source<PlanUsage | null> = { state: "loading" };
let status: Source<StatusRead> = { state: "loading" };
let page: { root: ElementNode; servicesBox: Region; planBox: Region; footBox: Region; footUrl: string | null } | null = null;

const now = () => Date.now();
const narrow = () => columns <= 1;

const services = (): ElementNode => servicesColumn(status, s, narrow());

/** Claude Code not installed or not signed in: what to do, in the quota's place. */
function cliBlock(c: ClaudeCli): ElementNode | null {
  const state = cliState(c);
  // Not set up, as the tab says it, in short.
  if (state === "missing") return el("ui-stack", { gap: 2 }, cliAbsent(s, true));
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
  if (quota.state === "loading") return loading(naming(s, "readingQuota"));
  if (quota.state === "failed") return failure(sentence(s.t("quotaFailed", { reason: quota.reason })));
  const head: ElementNode[] = [];
  // The default level: the Dashboard's slot shifts it by 2, an `h4` under the panel's `h3` title.
  if (!narrow()) head.push(el("ui-heading", {}, [planHeading()]));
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
  const footBox = new Region({});
  // Wide: the footer closes the services column, which is shorter than the quota, so it fills
  // the room under the services rather than adding a line under the quota's last one.
  const root = narrow()
    ? el("ui-stack", { gap: 3 }, [servicesBox.node, planBox.node, footBox.node])
    : el("ui-grid", { columns: 2, gap: 4, fold: false }, [el("ui-stack", { gap: 3 }, [servicesBox.node, footBox.node]), planBox.node]);
  return { root, servicesBox, planBox, footBox, footUrl: null };
}

/** The services, and the footer when the status page the last read names is another one. */
function drawServices(): MutationRecord[] {
  if (!page) return [];
  const out = page.servicesBox.fill(services());
  const url = statusPageOf(status);
  if (page.footUrl !== url) {
    page.footUrl = url;
    out.push(...page.footBox.fill(footer(s, url)));
  }
  return out;
}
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

startPanel({
  name: "claude",
  strings,
  setStrings: (next) => { s = next; },
  columns: () => columns,
  setColumns: (next) => { columns = next; },
  redraw,
  readAll,
});
