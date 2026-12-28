// What the shell says about the kind of provider that runs a conversation (wiki: Claude Code
// provider › What the person sees, and its As built note): the demo announced, an outside agent's
// model and notice, its costs marked as estimates, the plan's usage, a provider's wait. Pure: the
// options come from choices.ts, the conversation from its topic.

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { OutsideSession } from "@bindings/OutsideSession";
import type { PlanUsage } from "@bindings/PlanUsage";
import type { PlanWindow } from "@bindings/PlanWindow";
import type { ProviderKind } from "@bindings/ProviderKind";
import type { ProviderOption } from "@bindings/ProviderOption";
import { providerLabel } from "./pame";
import { pt } from "./providerStrings";

/** What these helpers read of a conversation's header. */
export interface ProviderOf {
  provider: string;
  outsideSession?: OutsideSession;
}

/**
 * A provider's kind: as offered; before the options are known (or for one no longer offered), by
 * its id, so the demo is never drawn as a real provider while they load.
 */
export function kindOf(options: ChoiceOptions | null, id: string): ProviderKind {
  const offered = options?.providers.find((p) => p.id === id);
  if (offered) return offered.kind;
  if (id === "demo") return "demo";
  return id === "claude-code" ? "outside-agent" : "api";
}

/** The default provider: the one the server gives a reason for, else the first offered. */
export function defaultProvider(options: ChoiceOptions | null): ProviderOption | undefined {
  return options?.providers.find((p) => p.reason !== null) ?? options?.providers[0];
}

/** What the demo strip says, or null when `provider` is not the demo. */
export interface DemoNotice {
  /** Why the demo is the default, as the app logged it; null when it is not the default. */
  reason: string | null;
  /** The demo is the default: no real provider is configured, so the strip says how to get one. */
  isDefault: boolean;
}

export function demoNotice(options: ChoiceOptions | null, provider: string): DemoNotice | null {
  if (kindOf(options, provider) !== "demo") return null;
  const fallback = defaultProvider(options);
  // While the options load, nothing says another provider exists: say how to get one.
  const isDefault = fallback === undefined || fallback.id === provider;
  const reason = options?.providers.find((p) => p.id === provider)?.reason ?? null;
  return { reason: isDefault ? reason : null, isDefault };
}

/**
 * Whether a conversation's cost is (partly) an estimate at list price: it runs on an outside
 * agent, or one ran some of it (its session is kept when it moves to another provider).
 */
export function costEstimated(options: ChoiceOptions | null, conversation: ProviderOf): boolean {
  return conversation.outsideSession !== undefined || kindOf(options, conversation.provider) === "outside-agent";
}

/** The session of the outside agent that runs the conversation now; none after a move away. */
export function liveSession(conversation: ProviderOf): OutsideSession | null {
  const session = conversation.outsideSession;
  return session?.provider === conversation.provider ? session : null;
}

/** "Claude Code ran Opus 5.5", or null before the agent named its model. */
export function ranLine(options: ChoiceOptions | null, conversation: ProviderOf): string | null {
  const session = liveSession(conversation);
  if (!session?.model) return null;
  return pt("ran", { provider: providerLabel(options, session.provider), model: namedModel(options, session.provider, session.model) });
}

/**
 * A model a run or a card names by its id, in words: its label where its provider offers it, else
 * where another provider offers that id (Claude Code names the model an API provider lists), else
 * the id made readable ({@link readableModelId}).
 */
export function namedModel(options: ChoiceOptions | null, provider: string, model: string): string {
  const providers = options?.providers ?? [];
  const own = providers.find((p) => p.id === provider)?.models.find((m) => m.id === model);
  if (own) return own.label;
  for (const p of providers) {
    const found = p.models.find((m) => m.id === model);
    if (found) return found.label;
  }
  return readableModelId(model);
}

/**
 * A Claude model id as words: "claude-opus-5-5" → "Opus 5.5", "claude-sonnet-4-5-20250929" →
 * "Sonnet 4.5" (the date dropped), "claude-3-5-haiku" → "3.5 Haiku"; any other id as it is.
 */
export function readableModelId(id: string): string {
  const match = /^claude-(.+?)(?:-\d{8})?$/.exec(id);
  const rest = match?.[1];
  if (rest === undefined) return id;
  const groups: string[] = [];
  let numeric = false;
  for (const token of rest.split("-")) {
    const isNumber = /^\d+$/.test(token);
    const at = groups.length - 1;
    if (isNumber && numeric && at >= 0) groups[at] = `${groups[at] ?? ""}.${token}`;
    else groups.push(isNumber ? token : token.charAt(0).toUpperCase() + token.slice(1));
    numeric = isNumber;
  }
  return groups.join(" ");
}

/** The turn's notice line while it is set ("Claude Code is retrying: overloaded"). */
export function noticeLine(conversation: ProviderOf): string | null {
  const notice = liveSession(conversation)?.notice ?? null;
  return notice === null || notice.trim() === "" ? null : notice;
}

/* ---------- Times and durations ---------- */

const DAY_MS = 86_400_000;

// `locale` below: the active one when left out; tests name one.

/** A reset time as the person reads it: the clock today, the weekday and clock this week, else the date. */
export function formatReset(unixSeconds: number, now: number = Date.now(), locale?: string): string {
  const at = new Date(unixSeconds * 1000);
  const today = new Date(now);
  const sameDay = at.toDateString() === today.toDateString();
  if (sameDay) return new Intl.DateTimeFormat(locale, { hour: "2-digit", minute: "2-digit" }).format(at);
  if (at.getTime() - now < 6 * DAY_MS) {
    return new Intl.DateTimeFormat(locale, { weekday: "short", hour: "2-digit", minute: "2-digit" }).format(at);
  }
  return new Intl.DateTimeFormat(locale, { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" }).format(at);
}

/**
 * A past time as the person reads it: the clock today, the weekday and clock within the last six
 * days, else the date (with the year when it is not this one) and clock.
 */
export function formatPast(ms: number, now: number = Date.now(), locale?: string): string {
  const at = new Date(ms);
  const today = new Date(now);
  if (at.toDateString() === today.toDateString()) {
    return new Intl.DateTimeFormat(locale, { hour: "2-digit", minute: "2-digit" }).format(at);
  }
  if (now - ms < 6 * DAY_MS && ms <= now) {
    return new Intl.DateTimeFormat(locale, { weekday: "short", hour: "2-digit", minute: "2-digit" }).format(at);
  }
  const year = at.getFullYear() === today.getFullYear() ? {} : { year: "numeric" as const };
  return new Intl.DateTimeFormat(locale, { day: "numeric", month: "short", ...year, hour: "2-digit", minute: "2-digit" }).format(at);
}

function unit(value: number, name: "day" | "hour" | "minute" | "second", locale: string | undefined): string {
  return new Intl.NumberFormat(locale, { style: "unit", unit: name, unitDisplay: "short" }).format(value);
}

/**
 * A wait in the locale's units, to the two largest that are not zero: `45 sec`, `12 min 5 sec`,
 * `4 hr 12 min`, `2 days 3 hr`. A subscription's limit can be hours or days away.
 */
export function formatDuration(totalSeconds: number, locale?: string): string {
  const s = Math.max(0, Math.ceil(totalSeconds));
  const parts: [number, "day" | "hour" | "minute" | "second"][] = [
    [Math.floor(s / 86_400), "day"],
    [Math.floor((s % 86_400) / 3600), "hour"],
    [Math.floor((s % 3600) / 60), "minute"],
    [s % 60, "second"],
  ];
  const first = parts.findIndex(([n]) => n > 0);
  if (first < 0) return unit(0, "second", locale);
  const shown = parts.slice(first, first + 2).filter(([n]) => n > 0).map(([n, u]) => unit(n, u, locale));
  return new Intl.ListFormat(locale, { style: "narrow", type: "unit" }).format(shown);
}

/** Waits longer than this name the clock time they end at, as well as their length. */
export const LONG_WAIT_SECONDS = 3600;

/* ---------- The plan's usage ---------- */

function percent(share: number, locale: string | undefined): string {
  return new Intl.NumberFormat(locale, { style: "percent", maximumFractionDigits: 0 }).format(Math.min(1, Math.max(0, share)));
}

function windowPart(window: PlanWindow, key: "plan.fiveHour" | "plan.sevenDay", now: number, locale: string | undefined): string {
  // The report is older than the window: what it said is no longer the usage.
  if (window.resetsAt !== null && window.resetsAt * 1000 <= now) return pt("plan.resetSince", { window: pt(key) });
  const used = pt("plan.used", { window: pt(key), used: percent(window.utilization, locale) });
  return window.resetsAt === null ? used : pt("plan.resets", { window: used, when: formatReset(window.resetsAt, now, locale) });
}

/**
 * The plan line's parts, in order: a limit reached, the 5-hour window, the 7-day one, overage.
 * "5-hour window 53%, resets 18:30 · 7-day 15%, resets Fri 09:00".
 */
export function planParts(plan: PlanUsage, now: number = Date.now(), locale?: string): string[] {
  const parts: string[] = [];
  if (plan.status === "rejected") {
    const until = plan.resetsAt !== null && plan.resetsAt * 1000 > now ? plan.resetsAt : null;
    parts.push(until === null ? pt("plan.limited") : pt("plan.limitedUntil", { when: formatReset(until, now, locale) }));
  }
  if (plan.fiveHour) parts.push(windowPart(plan.fiveHour, "plan.fiveHour", now, locale));
  if (plan.sevenDay) parts.push(windowPart(plan.sevenDay, "plan.sevenDay", now, locale));
  if (plan.usingOverage) parts.push(pt("plan.overage"));
  return parts;
}
