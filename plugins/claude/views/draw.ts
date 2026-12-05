// What the tab and the panel draw alike: a region that is redrawn whole, the reads of the three
// sources (each on its own, so one failing never hides the others), the overall line, a meter, a
// service and the sign-in help. Only `ui-*` components; the words come from strings.ts.

import {
  call, el, insert, remove, text, workspaceLink,
  type Child, type ElementNode, type MutationRecord,
} from "@papote/plugin/view";
import { isCli, isPlan, isStatusRead, type ClaudeCli, type PlanUsage, type Service, type StatusRead } from "../shared/types.ts";
import { meterFigure, meterName, meterReset, overallLook, overallText, serviceLook, type Meter } from "./model.ts";
import type { Strings } from "./strings.ts";

/** The address of Settings › Providers & models (the Claude Code provider's page). */
export const PROVIDERS = workspaceLink(["settings", "providers"]);

/** The status page's address, until a read says its own. */
export const STATUS_PAGE = "https://status.claude.com";

/** A source as last read: reading, read, or failed with the reason. */
export type Source<T> = { state: "loading" } | { state: "ok"; value: T } | { state: "failed"; reason: string };

const reasonOf = (error: unknown) => (error instanceof Error ? error.message : String(error));
const OTHER = "the plugin's backend answered something else";

async function read<T>(handler: string, args: Record<string, unknown>, pick: (v: unknown) => T | undefined): Promise<Source<T>> {
  try {
    const value = pick(await call<unknown>(handler, args));
    return value === undefined ? { state: "failed", reason: OTHER } : { state: "ok", value };
  } catch (error) {
    return { state: "failed", reason: reasonOf(error) };
  }
}

const field = (v: unknown, key: string): unknown => (typeof v === "object" && v !== null ? (v as Record<string, unknown>)[key] : undefined);

/** Claude Code's state; `refresh` runs the provider's Detect first (about 10 s). */
export const readCli = (refresh = false): Promise<Source<ClaudeCli>> =>
  read("cli.inspect", refresh ? { refresh: true } : {}, (v) => { const c = field(v, "cli"); return isCli(c) ? c : undefined; });

/** A report's `plan`: null when none, undefined when it is not a plan. */
function planOf(p: unknown): PlanUsage | null | undefined {
  if (p === null) return null;
  return isPlan(p) ? p : undefined;
}

/** The last plan report, `null` before any turn. */
export const readQuota = (): Promise<Source<PlanUsage | null>> =>
  read("quota.read", {}, (v) => planOf(field(v, "plan")));

/** The status page; `fresh` skips the answer the backend shares for a minute. */
export const readStatus = (fresh = false): Promise<Source<StatusRead>> =>
  read("status.read", fresh ? { fresh: true } : {}, (v) => (isStatusRead(v) ? v : undefined));

/** `statusRefreshMinutes`, or null when it could not be read. */
export async function readRefreshMinutes(): Promise<unknown> {
  try {
    return await call<unknown>("settings.read", {});
  } catch {
    return null;
  }
}

/** A box whose one child is drawn again whole. */
export class Region {
  readonly box: ElementNode<"ui-stack">;
  private filled = false;

  constructor(props: { gap?: 0 | 1 | 2 | 3 | 4 } = {}) {
    this.box = el("ui-stack", props, []);
  }

  fill(node: Child): MutationRecord[] {
    const out = this.filled ? [remove(this.box, 0)] : [];
    this.filled = true;
    out.push(insert(this.box, 0, typeof node === "string" || typeof node === "number" ? text(node) : node));
    return out;
  }
}

/** A line of small, quiet text. */
export const small = (line: string) => el("ui-text", { size: "small", emphasis: "low" }, [line]);

/** "Reading…" with a spinner. */
export const loading = (s: Strings) => el("ui-spinner", { label: s.t("reading") });

/** A failure in words, in danger. */
export const failure = (line: string) => el("ui-text", { tone: "danger", size: "small" }, [line]);

/** The overall line: a mark and words. */
export function overall(status: StatusRead["status"], s: Strings) {
  const look = overallLook(status.indicator);
  return el("ui-row", { gap: 2 }, [el("ui-badge", look, [overallText(status.indicator, status.description, s)])]);
}

/** One service and its state, in a mark and words. */
export function service(x: Service, s: Strings) {
  return el("ui-row", { gap: 2, justify: "between", wrap: true }, [
    el("ui-text", {}, [x.name]),
    el("ui-badge", serviceLook(x.status), [s.word("svc", x.status)]),
  ]);
}

/** The figure is red near the limit, amber when high, plain otherwise. */
function figureToneOf(m: Meter): "danger" | "warning" | undefined {
  if (m.near) return "danger";
  return m.tone === "warning" ? "warning" : undefined;
}

/** One window of the plan: its name and figure, the bar (none once reset), when it resets. */
export function meter(m: Meter, s: Strings, now: number, opts: { short: boolean; withTime: boolean }) {
  const name = meterName(m, s, opts.short);
  const figureTone = figureToneOf(m);
  const children: ElementNode[] = [
    el("ui-row", { gap: 2, justify: "between" }, [
      el("ui-text", { emphasis: "high" }, [name]),
      el("ui-text", figureTone ? { tone: figureTone } : {}, [meterFigure(m, s)]),
    ]),
  ];
  if (!m.reset) children.push(el("ui-progress", { label: name, value: Math.round(m.share * 100), max: 100, tone: m.tone }));
  const line = meterReset(m, s, now, opts.withTime);
  if (line) children.push(small(line));
  return el("ui-stack", { gap: 1 }, children);
}

/** "Run claude auth login in a terminal, then press Detect in Settings › Providers & models." */
export function signInHelp(s: Strings) {
  return el("ui-text", { size: "small" }, s.rich("signIn", {
    command: el("ui-code", {}, [s.t("signInCommand")]),
    providers: providersLink(s),
  }));
}

/** The link to Settings › Providers & models, where the Claude Code provider is set. */
export function providersLink(s: Strings) {
  return el("ui-link", { href: PROVIDERS }, [s.t("providers")]);
}
