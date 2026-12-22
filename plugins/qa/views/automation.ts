// Run QA's data and decisions, apart from drawing: the backend's `automation` answer and event
// checked at the boundary, and what the header's button says and does for what is known of the
// automation (wiki: Automated notes › Panel states). No drawing here.

import { workspaceLink, type AutomationState } from "@papote/plugin/view";
import type { Run } from "../shared/types.ts";
import type { Key, Strings } from "./strings.ts";

/** The automation's key, as the backend lists it (backend/src/automate.rs `KEY`). */
export const AUTOMATION_KEY = "run-qa";

/** The core refused the entry alone: its stable name and its words. */
export interface Refused {
  reason: string;
  message: string;
}

/** What this view knows of the automation. */
export interface Known {
  /** The backend's `automation` answer was read (or reading failed, as `unavailable`). */
  read: boolean;
  state: AutomationState | null;
  unavailable: string | null;
  refused: Refused | null;
}

export const UNKNOWN: Known = { read: false, state: null, unavailable: null, refused: null };

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);
const isMoment = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v);

/** One state of the core's, checked; null when it is not one. */
export function asState(v: unknown): AutomationState | null {
  if (!isRecord(v) || typeof v.key !== "string" || typeof v.approved !== "boolean" || typeof v.hash !== "string") return null;
  const out: AutomationState = { key: v.key, approved: v.approved, hash: v.hash };
  const { running, last, blocked } = v;
  if (isRecord(running) && isMoment(running.startedAt) && typeof running.conversation === "string") {
    out.running = { startedAt: running.startedAt, conversation: running.conversation };
  }
  if (isRecord(last) && isMoment(last.startedAt) && isMoment(last.endedAt) && typeof last.ok === "boolean" && typeof last.conversation === "string") {
    out.last = { startedAt: last.startedAt, endedAt: last.endedAt, ok: last.ok, conversation: last.conversation, ...(typeof last.error === "string" ? { error: last.error } : {}) };
  }
  if (isRecord(blocked) && typeof blocked.reason === "string") {
    out.blocked = { reason: blocked.reason as NonNullable<AutomationState["blocked"]>["reason"], ...(typeof blocked.name === "string" ? { name: blocked.name } : {}) };
  }
  return out;
}

function asRefused(v: unknown): Refused | null {
  if (!isRecord(v) || typeof v.message !== "string") return null;
  return { reason: typeof v.reason === "string" ? v.reason : "", message: v.message };
}

/** The `automation` answer `{ state, unavailable?, refused? }` as what is known; null when it is not one. */
export function readAutomation(v: unknown): Known | null {
  if (!isRecord(v) || !("state" in v)) return null;
  const state = v.state === null ? null : asState(v.state);
  if (v.state !== null && state === null) return null;
  return { read: true, state, unavailable: typeof v.unavailable === "string" ? v.unavailable : null, refused: asRefused(v.refused) };
}

/** What the `automation` event `{ states, refused? }` changes: the state of Run QA, and the entry refused. */
export function applyEvent(known: Known, v: unknown): Known {
  if (!isRecord(v) || !Array.isArray(v.states)) return known;
  const mine = v.states.map(asState).find((s) => s !== null && s.key === AUTOMATION_KEY);
  const refused = Array.isArray(v.refused) ? asRefused(v.refused[0]) : null;
  if (mine === undefined) return { ...known, read: true, refused: refused ?? known.refused };
  return { read: true, state: mine, unavailable: null, refused };
}

/** The settings page of this plugin: where a missing grant is given. */
export const settingsHref = (): string => workspaceLink(["settings", "plugins", "qa"]);

const BLOCKED: Record<string, Key> = {
  noCapability: "blNoCapability",
  unknownAgent: "blUnknownAgent",
  providerNotConfigured: "blProvider",
  noFolder: "blNoFolder",
  pluginUnavailable: "blPlugin",
};

/** The header's Run QA: its words, whether it can be pressed, what a press does, and the line under the header. */
export interface RunQaLook {
  label: Key;
  disabled: boolean;
  /** What a press does; null when it cannot be pressed. */
  act: "approve" | "run" | null;
  /** The line under the header saying why Run QA cannot run; null when it can or nothing is known. */
  notice: string | null;
  /** The notice comes with a link to the plugin's settings. */
  link: boolean;
}

const sentence = (text: string): string => {
  const t = text.trim();
  return /[.!?…]$/.test(t) ? t : `${t}.`;
};

/** What Run QA shows and does, from what is known of the automation and the QA runs. */
export function runQaLook(s: Strings, known: Known, qaRunning: Run | null): RunQaLook {
  const off = (notice: string | null, link = false): RunQaLook => ({ label: "runQa", disabled: true, act: null, notice, link });
  if (!known.read) return off(null);
  if (known.refused) return off(s.t("qaRefused", { message: sentence(known.refused.message) }), known.refused.reason === "no-capability");
  const state = known.state;
  if (!state) return off(known.unavailable === null ? null : s.t("qaUnavailable", { reason: sentence(known.unavailable) }), known.unavailable !== null);
  if (state.blocked) {
    const key = BLOCKED[state.blocked.reason];
    const why = key === undefined ? s.t("blOther", { reason: String(state.blocked.reason) }) : s.t(key, { name: state.blocked.name ?? "" });
    const grant = state.blocked.reason === "noCapability" || state.blocked.reason === "pluginUnavailable";
    return off(s.t("qaBlocked", { reason: why }), grant);
  }
  if (state.running || qaRunning) return off(null);
  if (!state.approved) return { label: "approveRunQa", disabled: false, act: "approve", notice: null, link: false };
  return { label: "runQa", disabled: false, act: "run", notice: null, link: false };
}
