// What the tab and the panel draw alike: the reads of the three sources (each on its own, so one
// failing never hides the others), the overall line, a meter, a service and the sign-in help. Only
// `ui-*` components; the words come from strings.ts. What every provider plugin shares is in
// `@papote/plugin/provider`.

import {
  createReader, field, notSetUp, notSetUpBadge, overallLine, providersLink, readSource, readStatusAs, serviceRow, small,
  type FailedPlace, type ProviderReader, type Source,
} from "@papote/plugin/provider";
import { el, visible, type ElementNode } from "@papote/plugin/view";
import { cliOf, isPlan, isStatusRead, type ClaudeCli, type PlanUsage, type Service, type StatusRead } from "../shared/types.ts";
import { meterFigure, meterName, meterReset, serviceLook, type Meter } from "./model.ts";
import { quotaFollow, type Quota } from "./pending.ts";
import type { Key, Strings } from "./strings.ts";

export { Region, loading, providersLink, readRefreshMinutes, sentence, small, type Source } from "@papote/plugin/provider";
export type { Quota } from "./pending.ts";

/** The status page's address, until a read says its own. */
export const STATUS_PAGE = "https://status.claude.com";

/** `s` whose "Reading…" names what is read: the words of `key`. */
export const naming = (s: Strings, key: Key): Strings => ({ ...s, t: (k, vars) => s.t(k === "reading" ? key : k, vars) });

/**
 * Papote's Claude Code provider found no `claude`: not set up, never a failure, with the one
 * thing to do and where. `short` is the panel's: the badge and one line.
 */
export function cliAbsent(s: Strings, short = false): ElementNode[] {
  const todo = s.rich("missing", { providers: providersLink(s.locale) });
  return short ? [notSetUpBadge(s.locale), el("ui-text", { size: "small" }, todo)] : [notSetUp({ title: s.t("noCli"), icon: "bot" }, todo)];
}

/** Claude Code's state; `refresh` runs the provider's Detect first (about 10 s). */
export const readCli = (refresh = false): Promise<Source<ClaudeCli>> =>
  readSource("cli.inspect", refresh ? { refresh: true } : {}, (v) => cliOf(field(v, "cli")));

/** A report's `plan`: null when none, undefined when it is not a plan. */
function planOf(p: unknown): PlanUsage | null | undefined {
  if (p === null) return null;
  return isPlan(p) ? p : undefined;
}

/** `quota.read`'s answer checked: the plan, and `pending` only when the backend says `planPending: true`. */
export function quotaOf(v: unknown): Quota | undefined {
  const plan = planOf(field(v, "plan"));
  return plan === undefined ? undefined : { plan, pending: field(v, "planPending") === true };
}

/** The last plan report (`null` before any turn), and whether a reading of it still runs. */
export const readQuota = (): Promise<Source<Quota>> => readSource("quota.read", {}, quotaOf);

/**
 * A reading still running (`pending`, pending.ts): with no plan known, a spinner saying plainly
 * that Claude Code is slow and the quota still read; with one, null (the plan is drawn, and
 * `updatingLine` under it).
 */
export const slowQuota = (q: Quota, s: Strings): ElementNode | null => (q.pending && q.plan === null ? el("ui-spinner", { label: s.t("quotaSlow") }) : null);

/** Under a plan known while a reading of it runs: quietly, that it is being updated. */
export const updatingLine = (s: Strings): ElementNode => small(s.t("quotaUpdating"));

/** The view's follow of a pending reading (pending.ts), asking through `ask`, in `s`'s words as of now. */
export const followQuota = (ask: () => void, s: () => Strings, isShown: () => boolean = visible) =>
  quotaFollow({ ask, visible: isShown, reasons: () => ({ slow: s().t("quotaTooSlow"), empty: s().t("quotaNone") }) });

/** The status page; `fresh` skips the answer the backend shares for a minute. */
export const readStatus = (fresh = false): Promise<Source<StatusRead>> => readStatusAs(isStatusRead, fresh);

/** What a view does with each source's answer. */
export interface Sinks {
  cli(value: Source<ClaudeCli>): void;
  quota(value: Source<Quota>): void;
  status(value: Source<StatusRead>): void;
}

export interface Reader extends Omit<ProviderReader, "extra"> {
  quota(): Promise<void>;
}

export function reader(sinks: Sinks): Reader {
  const reads = createReader(
    { cli: readCli, extra: readQuota, status: readStatus },
    { cli: sinks.cli, extra: sinks.quota, status: sinks.status },
  );
  return { all: reads.all, cli: reads.cli, quota: reads.extra };
}

/** The overall line: the status pill every provider draws. */
export const overall = (status: StatusRead["status"], s: Strings) => overallLine(status, s.t("allOk"));

/** Where a failed read is told, in the tab and the panel alike: one toast for both. */
export const quotaPlace = (s: Strings): FailedPlace => ({ id: "read:quota", what: s.t("quotaNotLoaded"), locale: s.locale });
export const cliPlace = (s: Strings): FailedPlace => ({ id: "read:cli", what: s.t("cliNotLoaded"), locale: s.locale });

/** One service and its state, in a mark and words. */
export const service = (x: Service, s: Strings) => serviceRow(x, s, serviceLook);

/** The figure is red near the limit, amber when high, plain otherwise. */
function figureToneOf(m: Meter): "danger" | "warning" | undefined {
  if (m.near) return "danger";
  return m.tone === "warning" ? "warning" : undefined;
}

/** One window of the plan: its name and figure, the bar (none once reset), when it resets. */
export function meter(m: Meter, s: Strings, now: number, opts: { short: boolean; withTime: boolean }) {
  const name = meterName(m, s, opts.short);
  const figureTone = figureToneOf(m);
  // A window already reset has no bar: its name and "Reset" stay on one line. Otherwise the library's meter draws the name, the figure and the bar.
  const children: ElementNode[] = [
    m.reset
      ? el("ui-row", { gap: 2, justify: "between" }, [
          el("ui-text", { emphasis: "high" }, [name]),
          el("ui-text", figureTone ? { tone: figureTone } : {}, [meterFigure(m, s)]),
        ])
      : el("ui-meter", { label: name, value: Math.round(m.share * 100), max: 100, tone: m.tone, text: meterFigure(m, s) }),
  ];
  const line = meterReset(m, s, now, opts.withTime);
  if (line) children.push(small(line));
  return el("ui-stack", { gap: 1 }, children);
}

/** "Run claude auth login in a terminal, then press Detect in Settings › Agents & models › Providers." */
export function signInHelp(s: Strings) {
  return el("ui-text", { size: "small" }, s.rich("signIn", {
    command: el("ui-code", {}, [s.t("signInCommand")]),
    providers: providersLink(s.locale),
  }));
}
