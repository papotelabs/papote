// An automated note's pure decisions, apart from drawing (wiki: Automated notes › Settings of an
// automated note, › Panel states): reading `config.automation`, the form's draft and its checks,
// the core's state checked before it is drawn, and the one status line a panel shows for it.

import { agentChipValueOf, isObject, workspaceLink, type AgentChipValue, type AutomationState, type StatusState } from "@papote/plugin/view";
import { daysApart, type Key, type Words } from "./strings.ts";

/** The longest prompt, in characters (`MAX_PROMPT` in backend/src/model/automation.rs). */
export const MAX_PROMPT = 4000;
/** The longest period of "every N hours": a week. */
export const MAX_HOURS = 168;

export type Trigger = { kind: "manual" } | { kind: "every"; hours: number } | { kind: "start" } | { kind: "daily"; at: string };

/** A Note's `config.automation`: the prompt each run sends, the agent chip's choice and the trigger. */
export interface Automation {
  prompt: string;
  agent: string;
  provider?: string;
  model?: string;
  effort?: string;
  trigger: Trigger;
}

/** `HH:MM`, 24-hour, both parts two digits (`is_time` in the backend). */
export function isTime(at: string): boolean {
  return /^([01]\d|2[0-3]):[0-5]\d$/.test(at);
}

const isHours = (v: unknown): v is number => typeof v === "number" && Number.isInteger(v) && v >= 1 && v <= MAX_HOURS;

function asTrigger(v: unknown): Trigger | null {
  if (!isObject(v)) return null;
  if (v.kind === "manual" || v.kind === "start") return { kind: v.kind };
  if (v.kind === "every") return isHours(v.hours) ? { kind: "every", hours: v.hours } : null;
  if (v.kind === "daily") return typeof v.at === "string" && isTime(v.at) ? { kind: "daily", at: v.at } : null;
  return null;
}

/** The automation of a Note's config; `null` for a plain note, or for one the backend would not have read. */
export function automationOf(config: Record<string, unknown>): Automation | null {
  const a = config.automation;
  if (!isObject(a) || typeof a.prompt !== "string" || typeof a.agent !== "string" || a.agent.trim() === "") return null;
  const trigger = asTrigger(a.trigger);
  if (!trigger) return null;
  const out: Automation = { prompt: a.prompt, agent: a.agent, trigger };
  for (const key of ["provider", "model", "effort"] as const) {
    const v = a[key];
    if (typeof v === "string" && v !== "") out[key] = v;
  }
  return out;
}

/** The agent as a line of read-only text: `assistant · anthropic · balanced · low`. */
export function agentLine(a: Automation): string {
  return [a.agent, a.provider, a.model, a.effort].filter((s) => s !== undefined).join(" · ");
}

/** What the form holds while the person edits. */
export interface Draft {
  title: string;
  prompt: string;
  chip: AgentChipValue;
  kind: Trigger["kind"];
  hours: number | null;
  at: string;
}

/** The form's first values: the automation's, else a manual trigger run by the Assistant. */
export function draftOf(title: string, a: Automation | null): Draft {
  const chip = (a && agentChipValueOf({ agent: a.agent, provider: a.provider, model: a.model, effort: a.effort })) ?? { agent: a?.agent ?? "assistant" };
  const t = a?.trigger ?? { kind: "manual" };
  return { title, prompt: a?.prompt ?? "", chip, kind: t.kind, hours: t.kind === "every" ? t.hours : 24, at: t.kind === "daily" ? t.at : "07:30" };
}

/** A text's length as the backend counts it: in characters, not UTF-16 units. */
export function characters(s: string): number {
  return Array.from(s).length;
}

/** What is wrong with one field, as a catalogue key and its values. */
export interface Problem {
  key: Key;
  vars?: Record<string, string | number>;
}

/** The fields of the form a draft can be wrong in: the prompt, and the hours or the time of its trigger. */
export type DraftField = "prompt" | "hours" | "time";

/** What keeps the draft from being saved, field by field, in the form's order; empty when it can be. */
export function draftProblems(d: Draft): Partial<Record<DraftField, Problem>> {
  const out: Partial<Record<DraftField, Problem>> = {};
  const count = characters(d.prompt);
  if (d.prompt.trim() === "") out.prompt = { key: "promptEmpty" };
  else if (count > MAX_PROMPT) out.prompt = { key: "promptTooLong", vars: { count, max: MAX_PROMPT } };
  if (d.kind === "every" && !isHours(d.hours)) out.hours = { key: "hoursBad" };
  if (d.kind === "daily" && !isTime(d.at.trim())) out.time = { key: "timeBad" };
  return out;
}

/** The automation a checked draft saves: only the fields the chip set. */
export function automationFrom(d: Draft): Automation {
  let trigger: Trigger = { kind: "manual" };
  if (d.kind === "start") trigger = { kind: "start" };
  else if (d.kind === "every") trigger = { kind: "every", hours: d.hours ?? 24 };
  else if (d.kind === "daily") trigger = { kind: "daily", at: d.at.trim() };
  const { agent, provider, model, effort } = d.chip;
  return { prompt: d.prompt, agent, ...(provider ? { provider } : {}), ...(model ? { model } : {}), ...(effort ? { effort } : {}), trigger };
}

const isMoment = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v);
const CONVERSATION = /^c_[A-Za-z0-9_-]{1,64}$/;

/** One state of the core's, checked (it crossed the backend and an event); `null` when it is not one. */
export function asState(v: unknown): AutomationState | null {
  if (!isObject(v) || typeof v.key !== "string" || typeof v.approved !== "boolean" || typeof v.hash !== "string") return null;
  const out: AutomationState = { key: v.key, approved: v.approved, hash: v.hash };
  const { running, last, blocked } = v;
  if (isObject(running) && isMoment(running.startedAt) && typeof running.conversation === "string") {
    out.running = { startedAt: running.startedAt, conversation: running.conversation };
  }
  if (isObject(last) && isMoment(last.startedAt) && isMoment(last.endedAt) && typeof last.ok === "boolean" && typeof last.conversation === "string") {
    out.last = { startedAt: last.startedAt, endedAt: last.endedAt, ok: last.ok, conversation: last.conversation, ...(typeof last.error === "string" ? { error: last.error } : {}) };
  }
  if (isMoment(v.nextDue)) out.nextDue = v.nextDue;
  if (isMoment(v.skipped)) out.skipped = v.skipped;
  if (isObject(blocked) && typeof blocked.reason === "string") {
    out.blocked = { reason: blocked.reason as NonNullable<AutomationState["blocked"]>["reason"], ...(typeof blocked.name === "string" ? { name: blocked.name } : {}) };
  }
  return out;
}

/** What this computer knows of one automated note when its status is drawn. */
export interface Known {
  /** The states were read (or reading them failed). */
  ready: boolean;
  state: AutomationState | undefined;
  /** The core refused this entry alone: its stable name and its words. */
  refused: { reason: string; message: string } | undefined;
  /** Why the core takes no automation of the plugin at all (the grant is missing). */
  unavailable: string | null;
  /** Asking the states failed (told in a toast): a note without a state is not loaded, with Retry. */
  unread?: boolean;
  /** This page saw it approved, or it ran here: unapproved now, it changed rather than never ran here. */
  wasApproved: boolean;
}

export type StatusKind = "checking" | "unread" | "never" | "running" | "done" | "failed" | "skipped" | "not-here" | "changed" | "cannot";

/** One panel's status line (wiki: › Panel states): its mark, its sentence and what can be done. */
export interface Status {
  kind: StatusKind;
  /** The shell's state vocabulary, for the mark's icon and tone; the words say the state. */
  state: StatusState;
  word: Key;
  text: string;
  /** The way out of "Cannot run". */
  link?: { href: string; label: string };
  /** The conversation of the run going on, else of the last one. */
  conversation?: string;
  running: boolean;
  /** When the run going on started, as a time of day. */
  since?: string;
  /** Run now can be pressed. */
  runnable: boolean;
  /** Not approved here: the prompt and the agent are shown, with Run here. */
  approvable: boolean;
}

const MARKS: Record<StatusKind, { state: StatusState; word: Key }> = {
  checking: { state: "pending", word: "wordChecking" },
  unread: { state: "idle", word: "wordNotLoaded" },
  never: { state: "idle", word: "wordNever" },
  running: { state: "running", word: "wordRunning" },
  done: { state: "succeeded", word: "wordDone" },
  failed: { state: "failed", word: "wordFailed" },
  skipped: { state: "warning", word: "wordSkipped" },
  "not-here": { state: "idle", word: "wordNotHere" },
  changed: { state: "pending", word: "wordChanged" },
  cannot: { state: "error", word: "wordCannot" },
};

const settings = (...path: string[]) => workspaceLink(["settings", ...path]);

/** Why a blocked automation cannot run, and where to fix it. */
function blockedWords(w: Words, a: Automation, blocked: NonNullable<AutomationState["blocked"]>): { text: string; link: Status["link"] } {
  const grant = { href: settings("plugins", "dashboard"), label: w.t("linkGrant") };
  switch (blocked.reason) {
    case "noCapability":
      return { text: w.t("blNoCapability"), link: grant };
    case "unknownAgent":
      return { text: w.t("blUnknownAgent", { name: blocked.name ?? a.agent }), link: { href: settings("agents"), label: w.t("linkAgents") } };
    case "providerNotConfigured":
      return { text: w.t("blProvider", { name: blocked.name ?? a.provider ?? w.t("theProvider") }), link: { href: settings("providers"), label: w.t("linkProviders") } };
    case "noFolder":
      return { text: w.t("blNoFolder"), link: { href: settings("this-workspace"), label: w.t("linkWorkspace") } };
    case "pluginUnavailable":
      return { text: w.t("blPlugin"), link: grant };
    default:
      // A reason of a newer core: said as it came.
      return { text: w.t("blOther", { reason: String(blocked.reason) }), link: grant };
  }
}

/** `text` ending a sentence: a full stop added unless it ends with one already. */
function sentence(text: string): string {
  const t = text.trim();
  return /[.!?…]$/.test(t) ? t : `${t}.`;
}

/** The status line of the automation `a`, from what this computer knows of it at `now`. */
export function statusOf(w: Words, a: Automation, known: Known, now: number): Status {
  const make = (kind: StatusKind, text: string, more: Partial<Status> = {}): Status => ({ kind, ...MARKS[kind], text, running: false, runnable: false, approvable: false, ...more });
  const s = known.state;
  if (!s) {
    if (!known.ready) return make("checking", w.t("stChecking"));
    if (known.unread) return make("unread", w.t("stNotLoaded"));
    if (known.unavailable !== null) return make("cannot", w.t("blUnavailable", { reason: sentence(known.unavailable) }), { link: { href: settings("plugins", "dashboard"), label: w.t("linkGrant") } });
    if (known.refused) {
      const link = known.refused.reason === "unknown-agent" ? { link: { href: settings("agents"), label: w.t("linkAgents") } } : {};
      return make("cannot", w.t("blRefused", { message: sentence(known.refused.message) }), link);
    }
    return make("checking", w.t("stChecking"));
  }
  const run = s.running?.conversation ?? s.last?.conversation;
  const conversation = run !== undefined && CONVERSATION.test(run) ? { conversation: run } : {};
  if (s.running) {
    const since = w.time(s.running.startedAt);
    return make("running", w.t("stRunning", { time: since, agent: a.agent }), { ...conversation, running: true, since });
  }
  if (s.blocked) {
    const why = blockedWords(w, a, s.blocked);
    return make("cannot", why.text, { link: why.link, ...conversation });
  }
  if (!s.approved) {
    const changed = known.wasApproved || s.last !== undefined;
    return make(changed ? "changed" : "not-here", w.t(changed ? "stChanged" : "stNotHere"), { ...conversation, runnable: true, approvable: true });
  }
  const next = s.nextDue === undefined ? "" : ` ${w.t("stNext", { when: w.when(s.nextDue, now) })}`;
  const last = s.last;
  const failed = last && !last.ok ? (last.error ? w.t("stFailed", { when: w.when(last.endedAt, now), error: sentence(last.error) }) : w.t("stFailedBare", { when: w.when(last.endedAt, now) })) : "";
  const can = { ...conversation, runnable: true };
  if (s.skipped !== undefined) {
    const skipped = daysApart(s.skipped, now) === 0 ? w.t("stSkipped", { time: w.time(s.skipped) }) : w.t("stSkippedDay", { when: w.when(s.skipped, now) });
    return make("skipped", failed === "" ? skipped : `${skipped} ${failed}`, can);
  }
  if (last) return make(last.ok ? "done" : "failed", `${last.ok ? w.t("stDone", { when: w.when(last.endedAt, now) }) : failed}${next}`, can);
  if (next !== "") return make("never", `${w.t("stNever")}${next}`, can);
  if (a.trigger.kind === "manual") return make("never", w.t("stNeverManual"), can);
  return make("never", w.t(a.trigger.kind === "start" ? "stNeverStart" : "stNever"), can);
}
