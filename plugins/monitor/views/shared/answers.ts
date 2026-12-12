// The backend's answers as the views read them (plugins/monitor/README.md › What it answers), with
// a check per handler: an answer of another shape reads as null, so a view shows "not what the tab
// expects" instead of throwing while it draws. Times are Unix seconds, sizes bytes, CPU a percent
// of the whole computer. Only the fields the views use are checked and typed.

import { asConversations, asOwner, type ConversationUse, type Owner } from "./owner.ts";

export type Range = "10m" | "1h" | "24h";
export const RANGES: readonly Range[] = ["10m", "1h", "24h"];
/** Each range's length in seconds. */
export const RANGE_SECONDS: Record<Range, number> = { "10m": 600, "1h": 3600, "24h": 86400 };

export type Kind = "server" | "agent" | "lsp" | "plugin" | "terminal" | "other";
export const KINDS: readonly Kind[] = ["server", "agent", "lsp", "plugin", "terminal", "other"];

export interface Usage {
  processes: number;
  cpuPercent: number;
  rssBytes: number;
  /** In `totals.byKind`: false when the kind is unticked in `kinds` (left out of totals and charts). */
  counted?: boolean;
}

export interface Proc {
  pid: number;
  parentPid: number | null;
  depth: number;
  name: string;
  kind: Kind;
  /** Whether its kind is ticked in `kinds` (counted in totals). */
  counted: boolean;
  cpuPercent: number;
  rssBytes: number;
  peakCpuPercent: number;
  peakRssBytes: number;
  startedAt: number;
  /** What an interpreter runs (`tsserver.js`). */
  script?: string;
  /** A parent kept only to place a filtered process. */
  context?: boolean;
  command?: string[];
  exe?: string | null;
  /** Who owns it, as the core says (shared/owner.ts); null when unknown. */
  owner: Owner | null;
  /** A terminal session's shell: its working folder. */
  folder?: string;
}

/**
 * One of the computer's other processes (`others`, with `all: true`): not Papote's, so no kind,
 * and no command line (the backend never reads one: it may hold another program's token).
 */
export interface OtherProc {
  pid: number;
  parentPid: number | null;
  name: string;
  exe: string | null;
  startedAt: number;
  cpuPercent: number;
  rssBytes: number;
}

/** `processes`: the server, the machine, the totals of the counted kinds and the tree in draw order. */
export interface Processes {
  /** null before the first sample. */
  sampledAt: number | null;
  intervalSeconds: number;
  range: Range;
  server: { pid: number; startedAt: number; version: string | null } | null;
  machine: { cpus: number; memoryBytes: number };
  totals: Usage & { byKind: Partial<Record<Kind, Usage>> };
  processes: Proc[];
  /** Each conversation's processes now, most memory first (empty when the backend gave none). */
  byConversation: ConversationUse[];
  /** The slug of the workspace the backend serves; null when not known. */
  workspace: string | null;
  /** The computer's other processes, largest memory first; only when asked with `all: true`. */
  others?: OtherProc[];
  othersTotal?: { cpuPercent: number; rssBytes: number };
}

/** A history point: `[t, cpuPercent, rssBytes, peakCpuPercent, peakRssBytes]`. */
export type Point = readonly [number, number, number, number, number];
export const T = 0;
export const CPU = 1;
export const RSS = 2;
export const PEAK_CPU = 3;
export const PEAK_RSS = 4;

/** `history` without `pid`: the total of the counted kinds and each kind. */
export interface History {
  range: Range;
  total: Point[];
  kinds: Partial<Record<Kind, Point[]>>;
}

/** `history` with `pid`: one process. */
export interface ProcessHistory {
  range: Range;
  process: { pid: number; startedAt: number; name: string; kind: Kind; lastSeen: number };
  points: Point[];
}

export interface DiskCategory {
  key: string;
  inDataFolder: boolean;
  size: number;
  items: number;
  /** Bytes, signed, since `changeSince`; null with no earlier measurement. */
  change: number | null;
}

export interface DiskItem {
  path: string;
  size: number;
  folder: boolean;
  category: string;
}

/** `disk`, measured: Papote's storage. */
export interface DiskMeasured {
  measuring?: false;
  measuredAt: number;
  nextAt: number;
  dataFolder: { path: string; from: string; found: boolean; size: number; change: number | null };
  logFolder: string | null;
  changeSince: number | null;
  categories: DiskCategory[];
  workspaces: { folder: string; workspace: string | null; worktrees: { size: number; items: number }; mockups: { size: number; items: number } }[];
  inWorkspaces: number;
  volume: { mount: string; total: number; free: number } | null;
  largestOver: number;
  largest: DiskItem[];
  unreadable: number;
}

/** `disk` before the first measurement. */
export interface DiskMeasuring {
  measuring: true;
  measuredAt: null;
}

export type Disk = DiskMeasured | DiskMeasuring;

export interface PublicIp {
  state: "on" | "off" | "unavailable";
  address?: string;
  checkedAt?: number;
  lastGoodAt?: number;
  error?: string;
}

/** `addresses`: the LAN address (null when none) and the public IP's lookup. */
export interface Addresses {
  lan: { address: string; interface: string | null } | null;
  publicIp: PublicIp;
}

type Obj = Record<string, unknown>;

const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const isNum = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v);
const isStr = (v: unknown): v is string => typeof v === "string";
const numOr = (v: unknown, or: number): number => (isNum(v) ? v : or);

export function isRange(v: unknown): v is Range {
  return isStr(v) && (RANGES as readonly string[]).includes(v);
}

export function isKind(v: unknown): v is Kind {
  return isStr(v) && (KINDS as readonly string[]).includes(v);
}

function usage(v: unknown): Usage | null {
  if (!isObj(v) || !isNum(v.processes) || !isNum(v.cpuPercent) || !isNum(v.rssBytes)) return null;
  const u: Usage = { processes: v.processes, cpuPercent: v.cpuPercent, rssBytes: v.rssBytes };
  if (v.counted === false) u.counted = false;
  return u;
}

function proc(v: unknown): Proc | null {
  if (!isObj(v) || !isNum(v.pid) || !isStr(v.name) || !isKind(v.kind) || !isNum(v.rssBytes) || !isNum(v.cpuPercent)) return null;
  const p: Proc = {
    pid: v.pid,
    parentPid: isNum(v.parentPid) ? v.parentPid : null,
    depth: numOr(v.depth, 0),
    name: v.name,
    kind: v.kind,
    counted: v.counted !== false,
    cpuPercent: v.cpuPercent,
    rssBytes: v.rssBytes,
    peakCpuPercent: numOr(v.peakCpuPercent, v.cpuPercent),
    peakRssBytes: numOr(v.peakRssBytes, v.rssBytes),
    startedAt: numOr(v.startedAt, 0),
    owner: asOwner(v.owner),
  };
  if (isStr(v.folder)) p.folder = v.folder;
  if (isStr(v.script)) p.script = v.script;
  if (v.context === true) p.context = true;
  if (Array.isArray(v.command)) p.command = v.command.filter(isStr);
  if (isStr(v.exe) || v.exe === null) p.exe = v.exe;
  return p;
}

function other(v: unknown): OtherProc | null {
  if (!isObj(v) || !isNum(v.pid) || !isStr(v.name) || !isNum(v.rssBytes) || !isNum(v.cpuPercent)) return null;
  return {
    pid: v.pid,
    parentPid: isNum(v.parentPid) ? v.parentPid : null,
    name: v.name,
    exe: isStr(v.exe) ? v.exe : null,
    startedAt: numOr(v.startedAt, 0),
    cpuPercent: v.cpuPercent,
    rssBytes: v.rssBytes,
  };
}

/** `processes`'s answer, or null. A malformed process row is dropped, not the whole answer. */
export function asProcesses(v: unknown): Processes | null {
  if (!isObj(v) || !isObj(v.machine) || !isObj(v.totals) || !Array.isArray(v.processes)) return null;
  const total = usage(v.totals);
  if (!total) return null;
  const answer: Processes = {
    sampledAt: isNum(v.sampledAt) ? v.sampledAt : null,
    intervalSeconds: numOr(v.intervalSeconds, 10),
    range: isRange(v.range) ? v.range : "1h",
    server: serverOf(v.server),
    machine: { cpus: numOr(v.machine.cpus, 0), memoryBytes: numOr(v.machine.memoryBytes, 0) },
    totals: { ...total, byKind: byKindOf(v.totals.byKind) },
    processes: v.processes.map(proc).filter((p): p is Proc => p !== null),
    byConversation: asConversations(v.byConversation),
    workspace: isStr(v.workspace) ? v.workspace : null,
  };
  if (Array.isArray(v.others)) {
    const others = v.others.map(other).filter((p): p is OtherProc => p !== null);
    answer.others = others;
    answer.othersTotal = othersTotalOf(v.othersTotal, others);
  }
  return answer;
}

function byKindOf(v: unknown): Partial<Record<Kind, Usage>> {
  const byKind: Partial<Record<Kind, Usage>> = {};
  if (!isObj(v)) return byKind;
  for (const k of KINDS) {
    const u = usage(v[k]);
    if (u) byKind[k] = u;
  }
  return byKind;
}

function serverOf(s: unknown): Processes["server"] {
  if (!isObj(s) || !isNum(s.pid)) return null;
  return { pid: s.pid, startedAt: numOr(s.startedAt, 0), version: isStr(s.version) ? s.version : null };
}

function othersTotalOf(t: unknown, others: readonly OtherProc[]): { cpuPercent: number; rssBytes: number } {
  if (isObj(t) && isNum(t.cpuPercent) && isNum(t.rssBytes)) return { cpuPercent: t.cpuPercent, rssBytes: t.rssBytes };
  return { cpuPercent: others.reduce((n, p) => n + p.cpuPercent, 0), rssBytes: others.reduce((n, p) => n + p.rssBytes, 0) };
}

function points(v: unknown): Point[] {
  if (!Array.isArray(v)) return [];
  const out: Point[] = [];
  for (const p of v) {
    if (Array.isArray(p) && p.length >= 5 && p.slice(0, 5).every(isNum)) out.push([p[0], p[1], p[2], p[3], p[4]] as Point);
  }
  return out;
}

/** `history`'s answer without `pid`, or null. */
export function asHistory(v: unknown): History | null {
  if (!isObj(v) || !Array.isArray(v.total)) return null;
  const kinds: Partial<Record<Kind, Point[]>> = {};
  if (isObj(v.kinds)) for (const k of KINDS) kinds[k] = points(v.kinds[k]);
  return { range: isRange(v.range) ? v.range : "1h", total: points(v.total), kinds };
}

/** `history`'s answer with `pid`, or null. */
export function asProcessHistory(v: unknown): ProcessHistory | null {
  if (!isObj(v) || !isObj(v.process) || !Array.isArray(v.points)) return null;
  const p = v.process;
  if (!isNum(p.pid) || !isStr(p.name) || !isKind(p.kind)) return null;
  return {
    range: isRange(v.range) ? v.range : "1h",
    process: { pid: p.pid, startedAt: numOr(p.startedAt, 0), name: p.name, kind: p.kind, lastSeen: numOr(p.lastSeen, 0) },
    points: points(v.points),
  };
}

function part(v: unknown): { size: number; items: number } {
  return isObj(v) ? { size: numOr(v.size, 0), items: numOr(v.items, 0) } : { size: 0, items: 0 };
}

/** `disk`'s answer, or null. */
export function asDisk(v: unknown): Disk | null {
  if (!isObj(v)) return null;
  if (v.measuring === true) return { measuring: true, measuredAt: null };
  const d = v.dataFolder;
  if (!isNum(v.measuredAt) || !isObj(d) || !isNum(d.size) || !Array.isArray(v.categories)) return null;
  const vol = v.volume;
  return {
    measuredAt: v.measuredAt,
    nextAt: numOr(v.nextAt, v.measuredAt + 600),
    dataFolder: { path: isStr(d.path) ? d.path : "", from: isStr(d.from) ? d.from : "", found: d.found !== false, size: d.size, change: isNum(d.change) ? d.change : null },
    logFolder: isStr(v.logFolder) ? v.logFolder : null,
    changeSince: isNum(v.changeSince) ? v.changeSince : null,
    categories: v.categories.filter(isObj).filter((c) => isStr(c.key) && isNum(c.size)).map((c) => ({
      key: c.key as string,
      inDataFolder: c.inDataFolder !== false,
      size: c.size as number,
      items: numOr(c.items, 0),
      change: isNum(c.change) ? c.change : null,
    })),
    workspaces: (Array.isArray(v.workspaces) ? v.workspaces : []).filter(isObj).filter((w) => isStr(w.folder)).map((w) => ({
      folder: w.folder as string,
      workspace: isStr(w.workspace) ? w.workspace : null,
      worktrees: part(w.worktrees),
      mockups: part(w.mockups),
    })),
    inWorkspaces: numOr(v.inWorkspaces, 0),
    volume: isObj(vol) && isNum(vol.total) && isNum(vol.free) ? { mount: isStr(vol.mount) ? vol.mount : "", total: vol.total, free: vol.free } : null,
    largestOver: numOr(v.largestOver, 0),
    largest: (Array.isArray(v.largest) ? v.largest : []).filter(isObj).filter((i) => isStr(i.path) && isNum(i.size)).map((i) => ({
      path: i.path as string,
      size: i.size as number,
      folder: i.folder === true,
      category: isStr(i.category) ? i.category : "other",
    })),
    unreadable: numOr(v.unreadable, 0),
  };
}

/** `addresses`'s answer, or null. */
export function asAddresses(v: unknown): Addresses | null {
  if (!isObj(v) || !isObj(v.publicIp)) return null;
  const ip = v.publicIp;
  if (ip.state !== "on" && ip.state !== "off" && ip.state !== "unavailable") return null;
  const publicIp: PublicIp = { state: ip.state };
  if (isStr(ip.address)) publicIp.address = ip.address;
  if (isNum(ip.checkedAt)) publicIp.checkedAt = ip.checkedAt;
  if (isNum(ip.lastGoodAt)) publicIp.lastGoodAt = ip.lastGoodAt;
  if (isStr(ip.error)) publicIp.error = ip.error;
  const lan = isObj(v.lan) && isStr(v.lan.address) ? { address: v.lan.address, interface: isStr(v.lan.interface) ? v.lan.interface : null } : null;
  return { lan, publicIp };
}

/** Which alert (wiki: Monitor plugin › Settings and alerts). */
export type AlertId = "memory" | "process" | "cpu" | "disk";
export const ALERT_IDS: readonly AlertId[] = ["memory", "process", "cpu", "disk"];

/** The process an alert names. */
export interface Culprit {
  pid: number;
  startedAt: number;
  name: string;
  kind: Kind;
  rssBytes: number;
  cpuPercent: number;
}

/** An alert that holds. */
export interface ActiveAlert {
  id: AlertId;
  /** When it started (its bar crossed for its minutes), Unix seconds. */
  since: number;
  /** When its value first crossed the bar, before the minutes it had to hold. */
  overSince: number;
  /** Its value now: bytes for memory and process, free bytes for disk, a percent for cpu. */
  value: number;
  /** Its bar, in the value's unit. */
  bar: number;
  /** Whether its start was told (false when it came back within 5 min of clearing). */
  notified: boolean;
  /** The biggest contributor (memory), the busiest since the crossing (cpu), the process (process); null for disk. */
  culprit: Culprit | null;
}

/** An alert's start or clearing in the last day. */
export interface AlertEvent {
  id: AlertId;
  state: "started" | "cleared";
  at: number;
}

/** The alert settings, as the settings page has them; the bars in bytes where they are sizes. */
export interface AlertSettings {
  notify: boolean;
  /** `bytes`: the percent of this computer's memory; null before the machine is read. */
  memory: { on: boolean; percent: number; minutes: number; bytes: number | null };
  cpu: { on: boolean; percent: number; minutes: number };
  /** `bytes`: free space under it rings. */
  disk: { on: boolean; freeGb: number; bytes: number };
  process: { on: boolean; gb: number; bytes: number };
}

/** `alerts`: the settings the charts draw thresholds with, the alerts that hold (memory, process, cpu, disk order) and the last day's events, oldest first. */
export interface Alerts {
  settings: AlertSettings;
  active: ActiveAlert[];
  events: AlertEvent[];
}

const isBool = (v: unknown): v is boolean => typeof v === "boolean";

function isAlertId(v: unknown): v is AlertId {
  return isStr(v) && (ALERT_IDS as readonly string[]).includes(v);
}

function culprit(v: unknown): Culprit | null {
  if (!isObj(v) || !isNum(v.pid) || !isStr(v.name) || !isKind(v.kind)) return null;
  return { pid: v.pid, startedAt: numOr(v.startedAt, 0), name: v.name, kind: v.kind, rssBytes: numOr(v.rssBytes, 0), cpuPercent: numOr(v.cpuPercent, 0) };
}

function activeAlert(v: unknown): ActiveAlert | null {
  if (!isObj(v) || !isAlertId(v.id) || !isNum(v.since) || !isNum(v.value) || !isNum(v.bar)) return null;
  return { id: v.id, since: v.since, overSince: numOr(v.overSince, v.since), value: v.value, bar: v.bar, notified: v.notified !== false, culprit: culprit(v.culprit) };
}

function alertEvent(v: unknown): AlertEvent | null {
  if (!isObj(v) || !isAlertId(v.id) || !isNum(v.at) || (v.state !== "started" && v.state !== "cleared")) return null;
  return { id: v.id, state: v.state, at: v.at };
}

/** `alerts`'s answer, or null. A malformed alert or event is dropped, not the whole answer. */
export function asAlerts(v: unknown): Alerts | null {
  if (!isObj(v) || !isObj(v.settings) || !Array.isArray(v.active)) return null;
  const s = v.settings;
  const { memory: m, cpu: c, disk: d, process: p } = s;
  if (!isObj(m) || !isObj(c) || !isObj(d) || !isObj(p)) return null;
  if (!isNum(m.percent) || !isNum(c.percent) || !isNum(d.bytes) || !isNum(p.bytes)) return null;
  return {
    settings: {
      notify: s.notify !== false,
      memory: { on: isBool(m.on) && m.on, percent: m.percent, minutes: numOr(m.minutes, 1), bytes: isNum(m.bytes) ? m.bytes : null },
      cpu: { on: isBool(c.on) && c.on, percent: c.percent, minutes: numOr(c.minutes, 2) },
      disk: { on: isBool(d.on) && d.on, freeGb: numOr(d.freeGb, 20), bytes: d.bytes },
      process: { on: isBool(p.on) && p.on, gb: numOr(p.gb, 4), bytes: p.bytes },
    },
    active: v.active.map(activeAlert).filter((a): a is ActiveAlert => a !== null),
    events: (Array.isArray(v.events) ? v.events : []).map(alertEvent).filter((e): e is AlertEvent => e !== null),
  };
}

/** The alert of `id` that holds, if any. */
export function alertOf(alerts: Alerts | null, id: AlertId): ActiveAlert | null {
  return alerts?.active.find((a) => a.id === id) ?? null;
}

/** Where an alert's culprit is shown: Processes filtered to it, as the status item opens (`env.href("processes", path, query)`). */
export function culpritTarget(alert: ActiveAlert): { page: "processes"; path: string[]; query: Record<string, string> } | null {
  if (!alert.culprit) return null;
  const pid = String(alert.culprit.pid);
  return { page: "processes", path: [pid], query: { filter: `pid:${pid}` } };
}
