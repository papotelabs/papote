// The conversation panels' pure part (wiki: Dashboard plugin › Conversation panels): the core's
// `conversation.list` answer checked before anything is drawn (bindings/ConversationList.ts; a
// core of another version may differ), what each panel asks for, and what it shows of the answer.
// Costs are in millionths of a US dollar; times in milliseconds since the epoch. A turn on a
// subscription plan carries `planMicros` instead: its use of the plan's 5-hour window in millionths
// of a percent point (5 % is 5_000_000), shown as a percent and never added to dollars (its
// `costMicros` is then only an estimate the plan covers).

import { isObject } from "@papote/plugin/view";
import { BY_TAG, NEEDS_YOU, SPEND, WORKING, type ConversationPanel } from "../shared/types.ts";

export type ConvState = "your-turn" | "working" | "needs-you" | "interrupted" | "done" | "ended";
export type WaitingOn = "approval" | "question" | "cap" | "other";

const STATES: readonly ConvState[] = ["your-turn", "working", "needs-you", "interrupted", "done", "ended"];
const WAITS: readonly WaitingOn[] = ["approval", "question", "cap", "other"];
/** The states of a conversation that is not over, as asked for: the core answers `needs-you` with the `interrupted` ones too. */
export const OPEN_STATES: readonly ConvState[] = ["needs-you", "your-turn", "working"];

/**
 * A turn in progress: its counters; an allowance of 0 is no cap. With `planMicros` the turn is on a
 * plan: that is its cost, and `costAllowanceMicros` is in the same unit (percent micros).
 */
export interface TurnNow {
  running: boolean;
  steps: number;
  stepAllowance: number;
  costMicros: number;
  costAllowanceMicros: number;
  planMicros?: number;
}

export interface TurnSpend {
  startedAt: number;
  costMicros: number;
  /** Present for a turn on a plan: its use of the 5-hour window, in place of `costMicros`. */
  planMicros?: number;
}

/** One row of the answer, checked. */
export interface Listed {
  id: string;
  title: string;
  state: ConvState;
  tags: string[];
  agent: string;
  lastActiveAt: number;
  costMicros: number;
  /** What its plan turns used of the 5-hour window; absent when none ran on a plan. */
  planMicros?: number;
  /** The dollar estimate of those turns, part of `costMicros`: the dollars spent are the rest. */
  planCostMicros?: number;
  turn?: TurnNow;
  waitingOn?: WaitingOn;
  spend?: TurnSpend[];
}

export interface ConvList {
  conversations: Listed[];
  /** How many matched, the limit aside. */
  total: number;
  /** The per-turn caps; 0 is no cap. `maxCostPerTurn` is dollars on a pay-per-token provider, percent of the plan's window on a subscription. */
  caps: { maxStepsPerTurn: number; maxCostPerTurn: number };
}

/** A count or an amount: a finite number from 0, else `fallback`. */
function amount(v: unknown, fallback = 0): number {
  return typeof v === "number" && Number.isFinite(v) && v >= 0 ? v : fallback;
}

const oneOf = <T extends string>(list: readonly T[], v: unknown): T | undefined => (list as readonly unknown[]).includes(v) ? (v as T) : undefined;

/** `{ key: n }` for a plan amount the answer holds (a number from 0), else nothing: absent is a turn in dollars. */
function planField<K extends string>(key: K, v: unknown): { [P in K]?: number } {
  return typeof v === "number" && Number.isFinite(v) && v >= 0 ? ({ [key]: v } as { [P in K]?: number }) : {};
}

function asTurn(v: unknown): TurnNow | undefined {
  if (!isObject(v)) return undefined;
  return { running: v.status === "running", steps: amount(v.steps), stepAllowance: amount(v.stepAllowance), costMicros: amount(v.costMicros), costAllowanceMicros: amount(v.costAllowanceMicros), ...planField("planMicros", v.planMicros) };
}

function asListed(v: unknown): Listed | null {
  if (!isObject(v) || typeof v.id !== "string" || v.id === "") return null;
  const state = oneOf(STATES, v.state);
  if (state === undefined) return null;
  const turn = asTurn(v.turn);
  const waitingOn = oneOf(WAITS, v.waitingOn);
  const spend = Array.isArray(v.spend) ? v.spend.filter(isObject).map((s) => ({ startedAt: amount(s.startedAt), costMicros: amount(s.costMicros), ...planField("planMicros", s.planMicros) })) : undefined;
  return {
    id: v.id,
    title: typeof v.title === "string" ? v.title : "",
    state,
    tags: Array.isArray(v.tags) ? v.tags.filter((t): t is string => typeof t === "string") : [],
    agent: typeof v.agent === "string" ? v.agent : "",
    lastActiveAt: amount(v.lastActiveAt),
    costMicros: amount(v.costMicros),
    ...planField("planMicros", v.planMicros),
    ...planField("planCostMicros", v.planCostMicros),
    ...(turn ? { turn } : {}),
    ...(waitingOn ? { waitingOn } : {}),
    ...(spend ? { spend } : {}),
  };
}

/** `conversations.list`'s answer, checked; rows of another shape left out; `null` when it is no list. */
export function asConversationList(v: unknown): ConvList | null {
  if (!isObject(v) || !Array.isArray(v.conversations)) return null;
  const conversations = v.conversations.map(asListed).filter((c): c is Listed => c !== null);
  const caps = isObject(v.caps) ? v.caps : {};
  return {
    conversations,
    total: Math.max(amount(v.total, conversations.length), conversations.length),
    caps: { maxStepsPerTurn: amount(caps.maxStepsPerTurn), maxCostPerTurn: amount(caps.maxCostPerTurn) },
  };
}

/** Local midnight of the day of `ms`. */
export function dayStart(ms: number): number {
  const d = new Date(ms);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}

/** Local midnight six days before the day of `now`: the last 7 days, today included. */
export function weekStart(now: number): number {
  const d = new Date(dayStart(now));
  d.setDate(d.getDate() - 6);
  return d.getTime();
}

/** How a Spend panel ranks: by conversation (the default) or by agent. */
export type SpendBy = "conversation" | "agent";

export function spendBy(config: Record<string, unknown>): SpendBy {
  return config.by === "agent" ? "agent" : "conversation";
}

/** The longest tag a By tag panel keeps: a plugin's own is `<plugin id>:<tag>`. */
export const MAX_TAG = 64;

/** A tag as the core keeps it: trimmed, lower case, each run of white space one `-`. */
export function normalTag(raw: string): string {
  return raw.trim().split(/\s+/u).join("-").toLowerCase().slice(0, MAX_TAG);
}

/** A By tag panel's tag; `""` when none is set. */
export function panelTag(config: Record<string, unknown>): string {
  return typeof config.tag === "string" ? normalTag(config.tag) : "";
}

/** What a panel asks `conversation.list` for, at `now`; `null`: nothing to ask (no tag set). */
export function paramsOf(panel: ConversationPanel, config: Record<string, unknown>, now: number): Record<string, unknown> | null {
  switch (panel) {
    case NEEDS_YOU:
      return { states: ["needs-you", "your-turn"], limit: 50 };
    case WORKING:
      return { states: ["working"], limit: 50 };
    case SPEND:
      return { since: weekStart(now), limit: 200 };
    case BY_TAG: {
      const tag = panelTag(config);
      return tag === "" ? null : { tag, states: [...OPEN_STATES], limit: 50 };
    }
  }
}

/** The key panels asking the same share one answer by. */
export function queryKey(panel: ConversationPanel, config: Record<string, unknown>): string {
  return panel === BY_TAG ? `${panel}:${panelTag(config)}` : panel;
}

/** The most rows a list panel shows; the rest are counted. */
export const MAX_ROWS = 8;

/** The rows a list panel shows, last active first, and how many more matched. */
export function rowsOf(list: ConvList, keep: (c: Listed) => boolean): { rows: Listed[]; more: number } {
  const kept = list.conversations.filter(keep).sort((a, b) => b.lastActiveAt - a.lastActiveAt);
  const rows = kept.slice(0, MAX_ROWS);
  const left = kept.length - rows.length + (list.total - list.conversations.length);
  return { rows, more: Math.max(0, left) };
}

/** What was spent, in the two units that are never added: dollars, and the plan's 5-hour window. */
export interface Spent {
  /** Dollars, in millionths, of the turns that ran pay-per-token. */
  todayMicros: number;
  weekMicros: number;
  /** Use of the plan's window, in millionths of a percent point, of the turns that ran on a plan. */
  todayPlanMicros: number;
  weekPlanMicros: number;
}

const SPENT_KEYS = ["todayMicros", "weekMicros", "todayPlanMicros", "weekPlanMicros"] as const;

/** One line of a Spend panel's top: a conversation or an agent. */
export interface SpendLine extends Spent {
  key: string;
  /** The conversation's title (`""`: untitled) or the agent's name. */
  label: string;
  /** The conversation's id, for its link; none for an agent. */
  conversation?: string;
}

export interface SpendSummary extends Spent {
  /** The five that spent most over the 7 days, the most dollars first, then the most of the plan. */
  top: SpendLine[];
  /** The answer held only the most recently active: the totals count those. */
  partial: boolean;
}

/**
 * The spend of the last 7 days and of today, from an answer asked with `since` ({@link paramsOf}).
 * A turn with `planMicros` counts in the plan's unit, one without in dollars: its `costMicros` is
 * an estimate the plan covers when it has both.
 */
export function spendOf(list: ConvList, by: SpendBy, now: number): SpendSummary {
  const today = dayStart(now);
  const lines = new Map<string, SpendLine>();
  const total: Spent = { todayMicros: 0, weekMicros: 0, todayPlanMicros: 0, weekPlanMicros: 0 };
  for (const c of list.conversations) {
    const mine: Spent = { todayMicros: 0, weekMicros: 0, todayPlanMicros: 0, weekPlanMicros: 0 };
    for (const t of c.spend ?? []) {
      const onPlan = t.planMicros !== undefined;
      const used = t.planMicros ?? t.costMicros;
      mine[onPlan ? "weekPlanMicros" : "weekMicros"] += used;
      if (t.startedAt >= today) mine[onPlan ? "todayPlanMicros" : "todayMicros"] += used;
    }
    if (mine.weekMicros === 0 && mine.weekPlanMicros === 0) continue;
    const key = by === "agent" ? `agent:${c.agent}` : c.id;
    const line = lines.get(key) ?? { key, label: by === "agent" ? c.agent : c.title, ...(by === "agent" ? {} : { conversation: c.id }), todayMicros: 0, weekMicros: 0, todayPlanMicros: 0, weekPlanMicros: 0 };
    for (const k of SPENT_KEYS) {
      total[k] += mine[k];
      line[k] += mine[k];
    }
    lines.set(key, line);
  }
  const top = [...lines.values()]
    .sort((a, b) => b.weekMicros - a.weekMicros || b.weekPlanMicros - a.weekPlanMicros || b.todayMicros - a.todayMicros || b.todayPlanMicros - a.todayPlanMicros || a.key.localeCompare(b.key))
    .slice(0, 5);
  return { ...total, top, partial: list.total > list.conversations.length };
}
