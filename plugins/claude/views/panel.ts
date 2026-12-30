// The Claude plugin's panel for the Dashboard (`dashboard.panel` `status`, titled Claude): the
// service status and the plan quota, in a view the Dashboard hosts in a `ui-slot`. It draws only
// its content (the Dashboard draws the frame and the title) and never sees the layout.
//
// One column (`context.columns` 1): the overall service line and both meters. Two or more: the
// services and the quota in a two-column `ui-grid` that keeps both columns at any width
// (`fold: false`), the services in the block every provider panel draws (`servicesPart`: the
// heading, the overall pill, the services that are not operational, the open incidents and the
// status page's link); from three columns the meters sit side by side in a two-column grid of
// their own. No link to the Claude tab, hidden until the person shows it. Claude Code not set up
// or not signed in replaces the quota with what to do. `config` is not read: the panel has no
// setting. The services and the quota are `Region`s, each drawn again alone when its answer
// comes, so a focus elsewhere is kept. Bundled into dist/views/panel.js.

import { panelHeading, servicesPanelPage, servicesPart, sourcePart, startPanel, swapPage, type ServicesPanelPage } from "@papote/plugin/provider";
import { el, onDispose, onVisibilityChange, send, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { ClaudeCli, StatusRead } from "../shared/types.ts";
import {
  STATUS_PAGE, cliAbsent, followQuota, loading, meter, naming, overall, quotaPlace, reader, sentence, signInHelp, slowQuota, small, updatingLine,
  type Quota, type Source,
} from "./draw.ts";
import { cliState, meters, planMeters, planName, serviceLook } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let columns = 2;
let cli: Source<ClaudeCli> = { state: "loading" };
let quota: Source<Quota> = { state: "loading" };
let status: Source<StatusRead> = { state: "loading" };
let page: ServicesPanelPage | null = null;

const now = () => Date.now();
const narrow = () => columns <= 1;

const services = (): ElementNode => servicesPart(status, naming(s, "readingStatus"), { narrow: narrow(), overall: (st) => overall(st, s), look: serviceLook, statusPage: STATUS_PAGE });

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

function planOf(q: Quota): ElementNode {
  const head: ElementNode[] = [];
  // The default level: the Dashboard's slot shifts it by 2, an `h4` under the panel's `h3` title.
  if (!narrow()) head.push(panelHeading(planHeading()));
  const slow = slowQuota(q, s);
  if (slow) return el("ui-stack", { gap: 2 }, [...head, slow]);
  const p = q.plan;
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
  if (q.pending) parts.push(updatingLine(s));
  return el("ui-stack", { gap: 2 }, parts);
}

/** The quota's column; a failed read is the toast and the muted "not loaded" with Retry, as in the tab. */
function plan(): ElementNode {
  const blocked = cli.state === "ok" ? cliBlock(cli.value) : null;
  if (blocked) return blocked;
  return sourcePart(quota, quotaPlace(s), {
    loading: () => loading(naming(s, "readingQuota")), ok: planOf, failed: (reason) => sentence(s.t("quotaFailed", { reason })),
  });
}

const drawServices = (): MutationRecord[] => (page ? page.servicesBox.fill(services()) : []);
const drawPlan = (): MutationRecord[] => (page ? page.cliBox.fill(plan()) : []);

/** Draws the whole panel again (a new width or locale). */
function redraw(): void {
  const next = servicesPanelPage(narrow());
  const out = swapPage(page, next);
  page = next;
  send(...out, ...drawServices(), ...drawPlan());
}

/** The three sources, each drawn as its answer comes, an overtaken answer dropped. */
const reads = reader({
  cli: (v) => { cli = v; send(...drawPlan()); },
  quota: (v) => { quota = follow.seen(v); send(...drawPlan()); },
  status: (v) => { status = v; send(...drawServices()); },
});
/** A quota whose reading still runs, asked again by itself while the panel is shown (pending.ts). */
const follow = followQuota(() => void reads.quota(), () => s);
onVisibilityChange((shown) => { follow.setVisible(shown); });
onDispose(() => { follow.dispose(); });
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
