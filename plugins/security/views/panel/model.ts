// What the Security plugin's Dashboard panel (`dashboard.panel` `findings`) reads from its backend's
// `summary`, checked before anything is drawn (an answer of an older or newer backend may differ),
// and the pure helpers its view draws with: the sections' rows, the scanners that have not looked at
// the repository as it is now, the links. Never a finding: the answer holds counts and states only.

import { isObject, workspaceLink, type StatusState, type Tone } from "@papote/plugin/view";
import { ALL, SECTIONS, claimsZero, type Section } from "../model.ts";
import type { PanelKey } from "./strings.ts";

export type Severity = "critical" | "high" | "medium" | "low";

/** One section: how many findings are open (not marked safe) and the worst severity among them. */
export interface SectionCount {
  section: Section;
  open: number;
  severity: Severity | null;
}

/** A scanner as the panel sees it. */
export interface ScanLine {
  id: string;
  label: string;
  on: boolean;
  state: string;
  /** Whether its last result is of the current commit; null when it has none. */
  fresh: boolean | null;
}

/** The built-in checks' state; `outOfDate`: they ended at another commit than HEAD's now. */
export type ChecksStateWord = "running" | "done" | "outOfDate" | "failed" | "interrupted" | "notRun";

/** What `summary` answers. */
export interface Summary {
  sections: SectionCount[];
  scans: ScanLine[];
  checks: ChecksStateWord;
  /** The scanners' Docker image while it is built, or when its last build failed. */
  image: "building" | "failed" | null;
  truncated: boolean;
}

const SEVERITIES: readonly Severity[] = ["critical", "high", "medium", "low"];
const CHECKS: readonly ChecksStateWord[] = ["running", "done", "outOfDate", "failed", "interrupted", "notRun"];

const count = (v: unknown): number => (typeof v === "number" && Number.isInteger(v) && v >= 0 ? v : 0);

/** The answer of `summary` as the panel can draw it; null when it is not one. */
export function asSummary(v: unknown): Summary | null {
  if (!isObject(v) || !Array.isArray(v.sections) || !Array.isArray(v.scans)) return null;
  const given = v.sections.filter(isObject);
  const sections = SECTIONS.map(({ key }): SectionCount => {
    const s = given.find((x) => x.section === key);
    const severity = SEVERITIES.find((x) => x === s?.severity) ?? null;
    return { section: key, open: count(s?.open), severity };
  });
  const scans = v.scans
    .filter(isObject)
    .filter((s) => typeof s.id === "string" && typeof s.label === "string" && typeof s.state === "string")
    .map((s): ScanLine => ({ id: s.id as string, label: s.label as string, on: s.on === true, state: s.state as string, fresh: typeof s.fresh === "boolean" ? s.fresh : null }));
  const c = isObject(v.checks) ? v.checks.state : undefined;
  // A state the panel does not know (or none) is no read: never "done", which would say "No open findings".
  const checks = CHECKS.find((x) => x === c) ?? "notRun";
  const i = isObject(v.image) ? v.image.state : undefined;
  const image = i === "building" || i === "failed" ? i : null;
  return { sections, scans, checks, image, truncated: v.truncated === true };
}

/** The open findings of every section. */
export function totalOpen(summary: Summary): number {
  return summary.sections.reduce((sum, s) => sum + s.open, 0);
}

/** A severity's tone: critical and high in red, medium in amber, low plain. */
export function severityTone(severity: Severity): Tone {
  if (severity === "critical" || severity === "high") return "danger";
  return severity === "medium" ? "warning" : "neutral";
}

/** Why a scanner that is on has not looked at the repository as it is now, as a word and a state. */
export interface NotLooked {
  id: string;
  label: string;
  word: PanelKey;
  state: StatusState;
}

/** The word and state of a scanner that is on, or null when it has read the current commit. */
function notLookedOf(scan: ScanLine): Pick<NotLooked, "word" | "state"> | null {
  switch (scan.state) {
    case "done":
      return scan.fresh === true ? null : { word: "outOfDate", state: "warning" };
    case "running":
      return { word: "running", state: "running" };
    case "queued":
      return { word: "starting", state: "pending" };
    case "notRun":
      return { word: "notRun", state: "idle" };
    case "stopped":
      return { word: "stopped", state: "stopped" };
    case "interrupted":
      return { word: "interrupted", state: "warning" };
    case "unavailable":
      return { word: "unavailable", state: "error" };
    default:
      return { word: "failed", state: "failed" };
  }
}

/** The scanners that are on but have not looked at the repository as it is now, in the backend's order. */
export function notLooked(summary: Summary): NotLooked[] {
  const lines: NotLooked[] = [];
  for (const scan of summary.scans) {
    if (!scan.on) continue;
    const why = notLookedOf(scan);
    if (why) lines.push({ id: scan.id, label: scan.label, ...why });
  }
  return lines;
}

/** The built-in checks when they have not read the repository: their word and state; null once read. */
export function checksLine(summary: Summary): Pick<NotLooked, "word" | "state"> | null {
  switch (summary.checks) {
    case "running":
      return { word: "running", state: "running" };
    case "notRun":
      return { word: "notRun", state: "idle" };
    case "failed":
      return { word: "failed", state: "failed" };
    case "interrupted":
      return { word: "interrupted", state: "warning" };
    case "outOfDate":
      return { word: "outOfDate", state: "warning" };
    default:
      return null;
  }
}

/** Whether any scanner is on. */
export function anyOn(summary: Summary): boolean {
  return summary.scans.some((s) => s.on);
}

/**
 * Whether "No open findings" may be said: the tab's one rule (`claimsZero`, ../model.ts) for All
 * scanners: the leak checks done, and every scanner that is on done at the current commit.
 */
export function allRead(summary: Summary): boolean {
  return claimsZero({ checks: { state: summary.checks }, scans: summary.scans }, ALL);
}

/** The Security tab; with `section`, on that section's findings (Secrets, the tab's first, needs none). */
export function securityLink(section?: string): string {
  return section === undefined || section === "secrets" ? workspaceLink(["security"]) : workspaceLink(["security"], { section });
}

/** The plugin's settings page, where the scanners are turned on. */
export function settingsLink(): string {
  return workspaceLink(["settings", "plugins", "plugin", "security"]);
}
