// What the Security tab reads from its backend (wiki: Security plugin › The tab): the shapes of
// `findings` and `scans`, checked before anything is drawn (an answer of an older or newer backend
// may differ), and the pure helpers the parts share.

import { isObject } from "@papote/plugin/view";
import type { Key } from "./strings.ts";

export interface Finding {
  id: string;
  kind: string;
  path: string;
  line?: number;
  commit?: string;
  what: string;
  severity?: string;
  foundBy: string[];
  pushed?: boolean;
  verified?: boolean;
  fix?: string;
  link?: string;
  accepted?: { rule: string; reason: string; by?: string; at?: string; path?: string };
}

export interface ScanState {
  id: string;
  label: string;
  on: boolean;
  state: string;
  says?: string;
  step?: string | null;
  commit?: string;
  fresh?: boolean;
  findings?: number;
  finishedAt?: number;
  message?: string;
  via?: string;
}

/** The scanners' Docker image while it is built, or when its last build failed. */
export interface ImageState {
  state: "building" | "failed";
  step?: string;
  message?: string;
}

/** The built-in checks and the history, read by the backend's timer. */
export interface ChecksState {
  state: "running" | "done" | "failed" | "interrupted" | "notRun";
  finishedAt?: number;
  message?: string;
  history?: { read: number; total: number };
}

/** What `scans` answers: the states alone. */
export interface States {
  scans: ScanState[];
  image?: ImageState;
  checks: ChecksState;
}

/** What `findings` answers. */
export interface Answer extends States {
  findings: Finding[];
  truncated: boolean;
  notes: string[];
}

export type Section = "secrets" | "dependencies" | "code" | "infrastructure";

export const SECTIONS: { key: Section; label: Key; kinds: string[] }[] = [
  { key: "secrets", label: "secrets", kinds: ["committed", "unignored", "token", "staged", "uncommitted", "history", "remote", "credentialStore", "literal", "secret"] },
  { key: "dependencies", label: "dependencies", kinds: ["dependency"] },
  { key: "code", label: "code", kinds: ["code"] },
  { key: "infrastructure", label: "infrastructure", kinds: ["misconfiguration", "imageVulnerability"] },
];

/** How far a leak has gone, in words, for its card. */
export const REACH: Record<string, Key> = {
  staged: "reachStaged",
  uncommitted: "reachUncommitted",
  unignored: "reachUnignored",
  history: "reachHistory",
  token: "reachCommitted",
  committed: "reachCommitted",
};

const isString = (v: unknown): v is string => typeof v === "string";
const list = (x: unknown): unknown[] => (Array.isArray(x) ? x : []);
const CHECK_STATES = new Set(["running", "done", "failed", "interrupted", "notRun"]);

/** The states of an answer as the tab can draw them: what is not the shape it expects is left out. */
export function asStates(v: unknown): States {
  const o = isObject(v) ? v : {};
  const scans = list(o.scans)
    .filter(isObject)
    .filter((x) => isString(x.id) && isString(x.label) && isString(x.state))
    .map((x) => ({ ...x, on: x.on === true }) as unknown as ScanState);
  const image = isObject(o.image) && (o.image.state === "building" || o.image.state === "failed") ? (o.image as unknown as ImageState) : undefined;
  const c = isObject(o.checks) ? o.checks : {};
  const checks: ChecksState = { state: CHECK_STATES.has(c.state as string) ? (c.state as ChecksState["state"]) : "done" };
  if (typeof c.finishedAt === "number") checks.finishedAt = c.finishedAt;
  if (isString(c.message)) checks.message = c.message;
  if (isObject(c.history) && typeof c.history.read === "number" && typeof c.history.total === "number") checks.history = { read: c.history.read, total: c.history.total };
  return { scans, checks, ...(image ? { image } : {}) };
}

/** The answer of `findings` as the tab can draw it. */
export function asAnswer(v: unknown): Answer {
  const o = isObject(v) ? v : {};
  const findings = list(o.findings)
    .filter(isObject)
    .filter((f) => isString(f.id) && isString(f.kind) && isString(f.path) && isString(f.what))
    .map((f) => ({ ...f, foundBy: list(f.foundBy).filter(isString) }) as unknown as Finding);
  return { ...asStates(v), findings, notes: list(o.notes).filter(isString), truncated: o.checksTruncated === true };
}

/** Whether work is under way that the tab should poll for. */
export function busy(states: States): boolean {
  return states.scans.some((s) => s.state === "running" || s.state === "queued") || states.image?.state === "building" || states.checks.state === "running";
}

/** What changes the findings: each scanner's state and result, and the checks' state. */
export function resultKey(states: States): string {
  return JSON.stringify([states.scans.map((s) => [s.id, s.state, s.finishedAt ?? null, s.findings ?? null, s.on]), states.checks.state, states.checks.finishedAt ?? null]);
}

/** The folder a file is in, ending in `/`; the file itself at the top. */
export function folderOf(path: string): string {
  const cut = path.lastIndexOf("/");
  return cut < 0 ? path : path.slice(0, cut + 1);
}

export function sectionOf(kind: string): Section {
  return SECTIONS.find((s) => s.kinds.includes(kind))?.key ?? "secrets";
}

/** Whether a finding's path is a file of the repository: not absolute, not a drive or URL, not leaving it with `..`. */
export function isRepoPath(path: string): boolean {
  return !path.startsWith("/") && !path.includes(":") && !path.split(/[\\/]/).includes("..");
}

/** `path:line`, or the path alone. */
export function placeOf(finding: Pick<Finding, "path" | "line">): string {
  return finding.line ? `${finding.path}:${finding.line}` : finding.path;
}

/** The longest a scanner's one-line summary gets. */
const SUMMARY_MAX = 140;

/** The first sentence of a message, on one line, at most SUMMARY_MAX characters, with an ellipsis when cut. */
export function summaryOf(text: string): string {
  const flat = text.trim().split(/\r?\n/)[0] ?? "";
  const sentence = flat.split(/(?<=[.!?])\s/)[0] ?? flat;
  return sentence.length > SUMMARY_MAX ? `${sentence.slice(0, SUMMARY_MAX - 1).trimEnd()}…` : sentence;
}

/** A note, or several notes with one message for different files. */
export interface NoteLine {
  /** The note as it is, or the message several files share. */
  text: string;
  files: string[];
}

/** Notes of the form `<path>: <message>` with the same message become one line with the files; the others pass as they are. */
export function groupNotes(notes: string[]): NoteLine[] {
  const parsed = notes.map((note) => {
    const m = /^(\S+): ([\s\S]+)$/.exec(note);
    return m?.[1] !== undefined && m[2] !== undefined ? { path: m[1], message: m[2] } : null;
  });
  const byMessage = new Map<string, string[]>();
  for (const p of parsed) if (p) byMessage.set(p.message, [...(byMessage.get(p.message) ?? []), p.path]);
  const lines: NoteLine[] = [];
  const done = new Set<string>();
  notes.forEach((note, i) => {
    const p = parsed[i];
    const files = p ? (byMessage.get(p.message) ?? []) : [];
    if (!p || files.length < 2) lines.push({ text: note, files: [] });
    else if (!done.has(p.message)) {
      done.add(p.message);
      lines.push({ text: p.message, files });
    }
  });
  return lines;
}

/** The notes that start with a scanner's label and ": " go to that scanner, without it; the rest are left over. */
export function splitNotes(notes: string[], scans: ScanState[]): { byScan: Map<string, string[]>; rest: string[] } {
  const byScan = new Map<string, string[]>();
  const rest: string[] = [];
  const longestFirst = [...scans].sort((a, b) => b.label.length - a.label.length);
  for (const note of notes) {
    const owner = longestFirst.find((s) => note.startsWith(`${s.label}: `));
    if (!owner) {
      rest.push(note);
      continue;
    }
    byScan.set(owner.id, [...(byScan.get(owner.id) ?? []), note.slice(owner.label.length + 2)]);
  }
  return { byScan, rest };
}
