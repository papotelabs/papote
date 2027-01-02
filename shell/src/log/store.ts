// The shell's log store (wiki: Log widget, "The shape"): one buffer per workspace, plugin and
// `log` id, in memory only. It outlives the node: a tab switched away and back finds its lines,
// and a log named by a `feed` keeps taking output while hidden. The caps are the person's
// (Settings › General › Logs); a view may ask for fewer lines, never more. Over all logs, 64 MiB
// at most: past it, the longest-idle log is emptied from the top. The logs of a removed workspace
// or plugin are forgotten, and past {@link LOGS_KEPT} logs the empty ones no node shows go first.

import { LOG_LINES, type LogTimestamps } from "@papote/plugin";
import { LogFilter, NO_FILTER, type FilterState } from "./filter";
import { FIND_CLOSED, LogFinder, type FindState } from "./finder";
import { appendOpOf, type AppendOp, type AppendRefusal } from "./args";
import { LogBuffer, type BufferCaps } from "./buffer";
import type { LogPrefs } from "../state/logPrefs";

/** The ceiling over every log, a constant until measured (Decided 12). */
export const TOTAL_MAX_BYTES = 64 * 1024 * 1024;
/** Feed notices kept for a log no node has drawn yet, and how many such logs. */
export const FEED_WAITING_PER_LOG = 32;
export const FEED_WAITING_LOGS = 16;
/** Logs kept before the empty ones no node shows are forgotten, the longest idle first. */
export const LOGS_KEPT = 200;

/**
 * What the person chose for a log, kept with it so a tab switched away and back finds it: null
 * until a node first draws the log (its props give the first values).
 */
export interface LogUi {
  wrap: boolean;
  timestamps: LogTimestamps;
  find: FindState;
  filter: FilterState;
}

export interface LogEntry {
  readonly key: string;
  readonly buffer: LogBuffer;
  /** The shown lines when a filter is set, and find's matches; both kept as lines arrive. */
  readonly filter: LogFilter;
  readonly finder: LogFinder;
  ui: LogUi | null;
  /** The node's `ansi`: what find and the filter match is the text as shown. */
  ansi: boolean;
  /** The node that shows it now tells its view through this; null while none does. */
  emit: ((name: string, payload: unknown) => void) | null;
  /** The view's `maxLines`, already clamped to the Settings range; null for none. */
  viewMax: number | null;
  /** Told after each change of `ui`: the node showing it keeps it past a reload (keptLog.ts). */
  keep?: (() => void) | null;
}

/** Workspace slugs, plugin ids and log ids are joined by a newline, which slugs and ids lack. */
export function logKey(workspace: string, plugin: string, log: string): string {
  return `${workspace}\n${plugin}\n${log}`;
}

/** The line cap of a log: the view's ask, never above the person's setting, never under 100. */
export function linesCap(viewMax: number | null, setting: number): number {
  if (viewMax === null || Number.isNaN(viewMax)) return setting;
  return Math.min(setting, Math.max(LOG_LINES.min, Math.floor(viewMax)));
}

/** A `maxLines` prop as a number, or null when it is not one. */
export function maxLinesOf(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) && value > 0 ? value : null;
}

export class LogStore {
  private readonly logs = new Map<string, LogEntry>();
  private readonly waiting = new Map<string, unknown[]>();

  constructor(private readonly prefs: () => LogPrefs, private readonly now: () => number = Date.now) {}

  /** The log `key`, made empty on first use; feed notices that waited for it are applied. */
  open(key: string): LogEntry {
    let entry = this.logs.get(key);
    if (!entry) {
      const ansi = () => made.ansi;
      const made: LogEntry = {
        key,
        buffer: new LogBuffer(this.capsOf(null), this.now),
        filter: new LogFilter(ansi),
        finder: new LogFinder(ansi),
        ui: null,
        ansi: true,
        emit: null,
        viewMax: null,
      };
      entry = made;
      this.logs.set(key, entry);
      const held = this.waiting.get(key);
      this.waiting.delete(key);
      for (const data of held ?? []) this.applyData(entry, data);
      this.evictIdle();
    }
    return entry;
  }

  /**
   * Forgets the logs, and the feed notices waiting, of each workspace and plugin `gone` answers
   * true for (a workspace deleted, a plugin uninstalled); a log a node shows stays.
   */
  forget(gone: (workspace: string, plugin: string) => boolean): void {
    const isGone = (key: string) => {
      const [workspace = "", plugin = ""] = key.split("\n");
      return gone(workspace, plugin);
    };
    for (const [key, entry] of this.logs) if (entry.emit === null && isGone(key)) this.logs.delete(key);
    for (const key of this.waiting.keys()) if (isGone(key)) this.waiting.delete(key);
  }

  /** Past {@link LOGS_KEPT} logs, the empty ones no node shows are forgotten, the longest idle first. */
  private evictIdle(): void {
    if (this.logs.size <= LOGS_KEPT) return;
    const empty = [...this.logs.values()].filter((e) => e.emit === null && e.buffer.held === 0);
    empty.sort((a, b) => a.buffer.lastActive - b.buffer.lastActive);
    for (const e of empty) {
      if (this.logs.size <= LOGS_KEPT) return;
      this.logs.delete(e.key);
    }
  }

  get(key: string): LogEntry | undefined {
    return this.logs.get(key);
  }

  /** The view's `maxLines` changed. */
  setViewMax(entry: LogEntry, viewMax: number | null): void {
    if (entry.viewMax === viewMax) return;
    entry.viewMax = viewMax;
    entry.buffer.setCaps(this.capsOf(viewMax));
  }

  /** The person's caps changed: applied at once to every log held. */
  prefsChanged(): void {
    for (const entry of this.logs.values()) entry.buffer.setCaps(this.capsOf(entry.viewMax));
  }

  /** Applies an `append` to the log; answers why it was refused, or null. */
  append(entry: LogEntry, args: unknown): AppendRefusal | null {
    const op = appendOpOf(args);
    if ("code" in op) return op;
    this.apply(entry, op);
    return null;
  }

  /**
   * A feed notice of `workspace`'s `plugin`: its `data.log` names the log. A log no node opened
   * yet keeps the notice until one does (a few, the oldest dropped).
   */
  feed(workspace: string, plugin: string, data: unknown): void {
    if (typeof data !== "object" || data === null) return;
    const log = (data as { log?: unknown }).log;
    if (typeof log !== "string" || log === "") return;
    const key = logKey(workspace, plugin, log);
    const entry = this.logs.get(key);
    if (entry) {
      this.applyData(entry, data);
      return;
    }
    let held = this.waiting.get(key);
    if (!held) {
      if (this.waiting.size >= FEED_WAITING_LOGS) {
        const oldest = this.waiting.keys().next().value;
        if (oldest !== undefined) this.waiting.delete(oldest);
      }
      held = [];
      this.waiting.set(key, held);
    }
    if (held.length < FEED_WAITING_PER_LOG) held.push(data);
  }

  /** Bytes held over all logs. */
  totalBytes(): number {
    let n = 0;
    for (const e of this.logs.values()) n += e.buffer.bytes;
    return n;
  }

  private applyData(entry: LogEntry, data: unknown): void {
    const refused = this.append(entry, data);
    if (refused) entry.emit?.("error", refused);
  }

  private apply(entry: LogEntry, op: AppendOp): void {
    const b = entry.buffer;
    if (op.kind === "chunk") b.appendChunk(op.text, op);
    else if (op.kind === "lines") b.appendLines(op.lines);
    else b.close(op.stream);
    this.ceiling(entry);
  }

  /**
   * Over the ceiling: the longest-idle logs (the one just fed last) are emptied from the top. Each
   * is found by a scan, not a sort: at the ceiling, every append of a flood comes here.
   */
  private ceiling(fed: LogEntry): void {
    let over = this.totalBytes() - TOTAL_MAX_BYTES;
    const tried = new Set<LogEntry>();
    while (over > 0) {
      const e = this.longestIdle(fed, tried) ?? fed;
      tried.add(e);
      const before = e.buffer.bytes;
      e.buffer.shrinkTo(Math.max(0, before - over));
      over -= before - e.buffer.bytes;
      if (e === fed) return;
    }
  }

  /** The log other than `fed` and those `tried` that holds bytes and took text longest ago. */
  private longestIdle(fed: LogEntry, tried: ReadonlySet<LogEntry>): LogEntry | null {
    let best: LogEntry | null = null;
    for (const e of this.logs.values()) {
      if (e === fed || tried.has(e) || e.buffer.bytes === 0) continue;
      if (best === null || e.buffer.lastActive < best.buffer.lastActive) best = e;
    }
    return best;
  }

  private capsOf(viewMax: number | null): BufferCaps {
    const p = this.prefs();
    return { lines: linesCap(viewMax, p.maxLines), bytes: p.maxMib * 1024 * 1024 };
  }
}

/** The first state of a log's choices: the node's props, find closed, no filter. */
export function initialUi(wrap: boolean, timestamps: LogTimestamps): LogUi {
  return { wrap, timestamps, find: FIND_CLOSED, filter: NO_FILTER };
}
