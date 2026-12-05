// Settings › This workspace: the per-turn cap's two fields and the Activity retention's two, read
// as the person typed them and checked as `settings.set` will (wiki: Providers › Per-turn cap,
// MVP row 169). Pure: the view and the tests share it; the request is passed in.

import type { SettingsPatch } from "@bindings/SettingsPatch";
import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";

/** The defaults the wiki sets, shown in the hints. */
export const DEFAULT_MAX_STEPS = 100;
export const DEFAULT_MAX_COST = 5;

/** The backend holds steps in a `u32`. */
export const MAX_STEPS_LIMIT = 4_294_967_295;

export type Parsed = { ok: true; value: number } | { ok: false; error: string };

/** Digits only: no sign, no exponent, no decimal point. */
const INTEGER = /^\d+$/;
/** A plain decimal: `5`, `5.`, `5.50`, `.5`; no sign, no exponent, no thousands separator. */
const DECIMAL = /^(?:\d+(?:\.\d*)?|\.\d+)$/;

/** Max steps per turn: a whole number from 1 to the backend's limit. */
export function parseSteps(text: string): Parsed {
  const t = text.trim();
  if (t === "") return { ok: false, error: "Enter a number of steps." };
  if (/^-\s*\d/.test(t)) return { ok: false, error: "Enter at least 1 step." };
  if (!INTEGER.test(t)) return { ok: false, error: "Enter a whole number of steps, 1 or more." };
  const value = Number(t);
  if (!Number.isSafeInteger(value) || value > MAX_STEPS_LIMIT) {
    return { ok: false, error: `Enter at most ${MAX_STEPS_LIMIT.toLocaleString("en-US")} steps.` };
  }
  if (value < 1) return { ok: false, error: "Enter at least 1 step." };
  return { ok: true, value };
}

/** Max cost per turn, in US dollars: above 0, as the backend counts it (whole millionths). */
export function parseCost(text: string): Parsed {
  const t = text.trim().replace(/^\$\s*/, "");
  if (t === "") return { ok: false, error: "Enter an amount in dollars." };
  if (/^-\s*[\d.]/.test(t)) return { ok: false, error: "Enter an amount above $0." };
  if (!DECIMAL.test(t)) return { ok: false, error: "Enter an amount in dollars, such as 5.00." };
  const value = Number(t);
  if (!Number.isFinite(value)) return { ok: false, error: "Enter a smaller amount." };
  // The backend rounds to millionths of a dollar and refuses a cap that rounds to nothing.
  if (Math.round(value * 1_000_000) < 1) return { ok: false, error: "Enter an amount above $0." };
  return { ok: true, value };
}

/** A saved cost as the field shows it: `5.00`, `0.25`, `0.004`. */
export function costText(usd: number): string {
  return Number.isInteger(Math.round(usd * 100 * 1e6) / 1e6) ? usd.toFixed(2) : String(usd);
}

export interface CapDrafts {
  /** What the person typed, or null while the field shows the saved value. */
  steps: string | null;
  cost: string | null;
}

export interface CapErrors {
  steps: string | null;
  cost: string | null;
}

export type CapCheck =
  | { ok: true; patch: SettingsPatch }
  | { ok: false; errors: CapErrors };

/** Checks both fields; the patch holds only the fields that differ from what is saved. */
export function checkCaps(drafts: CapDrafts, saved: WorkspaceSettings): CapCheck {
  const steps = drafts.steps === null ? null : parseSteps(drafts.steps);
  const cost = drafts.cost === null ? null : parseCost(drafts.cost);
  const errors: CapErrors = {
    steps: steps && !steps.ok ? steps.error : null,
    cost: cost && !cost.ok ? cost.error : null,
  };
  if (errors.steps !== null || errors.cost !== null) return { ok: false, errors };
  const patch: SettingsPatch = {};
  if (steps?.ok && steps.value !== saved.maxStepsPerTurn) patch.maxStepsPerTurn = steps.value;
  if (cost?.ok && cost.value !== saved.maxCostPerTurn) patch.maxCostPerTurn = cost.value;
  return { ok: true, patch };
}

export type SaveOutcome<E = CapErrors> =
  | { kind: "invalid"; errors: E }
  | { kind: "unchanged" }
  | { kind: "saved"; patch: SettingsPatch }
  | { kind: "failed"; error: unknown };

export type SettingsRequest = (workspace: string, patch: SettingsPatch) => Promise<unknown>;

/** Sends a checked change once, and only if something changed. */
export async function sendChecked<E>(
  workspace: string,
  check: { ok: true; patch: SettingsPatch } | { ok: false; errors: E },
  request: SettingsRequest,
): Promise<SaveOutcome<E>> {
  if (!check.ok) return { kind: "invalid", errors: check.errors };
  if (Object.keys(check.patch).length === 0) return { kind: "unchanged" };
  try {
    await request(workspace, check.patch);
    return { kind: "saved", patch: check.patch };
  } catch (error) {
    return { kind: "failed", error };
  }
}

/**
 * Checks the drafts, then sends the change through `request` (`settings.set`) once, and only if
 * something changed. The new values come back as the workspace's snapshot patch, not from here.
 */
export function saveCaps(
  workspace: string,
  drafts: CapDrafts,
  saved: WorkspaceSettings,
  request: SettingsRequest,
): Promise<SaveOutcome> {
  return sendChecked(workspace, checkCaps(drafts, saved), request);
}

// Activity retention (MVP row 169): how long the plugins' Activity log is kept, by age and by count.
// The ranges are the server's (`ACTIVITY_KEEP_DAYS_RANGE`, `ACTIVITY_MAX_ENTRIES_RANGE`), which
// refuses anything outside them with -32602.

export const DEFAULT_KEEP_DAYS = 30;
export const KEEP_DAYS_RANGE = { min: 1, max: 3650 } as const;
export const DEFAULT_MAX_ENTRIES = 10_000;
export const MAX_ENTRIES_RANGE = { min: 1000, max: 1_000_000 } as const;

const grouped = (n: number) => n.toLocaleString("en-US");

/** A whole number from `min` to `max`, counted in `unit` (singular, plural), for the error messages. */
export function parseWholeInRange(
  text: string,
  range: { min: number; max: number },
  unit: { one: string; many: string },
): Parsed {
  const t = text.trim();
  const of = (n: number) => `${grouped(n)} ${n === 1 ? unit.one : unit.many}`;
  const span = `${grouped(range.min)} to ${grouped(range.max)}`;
  if (t === "") return { ok: false, error: `Enter a number of ${unit.many}, ${span}.` };
  if (/^-\s*\d/.test(t)) return { ok: false, error: `Enter at least ${of(range.min)}.` };
  if (!INTEGER.test(t)) return { ok: false, error: `Enter a whole number of ${unit.many}, ${span}.` };
  const value = Number(t);
  if (!Number.isSafeInteger(value) || value > range.max) {
    return { ok: false, error: `Enter at most ${of(range.max)}.` };
  }
  if (value < range.min) return { ok: false, error: `Enter at least ${of(range.min)}.` };
  return { ok: true, value };
}

export const parseKeepDays = (text: string): Parsed => parseWholeInRange(text, KEEP_DAYS_RANGE, { one: "day", many: "days" });
export const parseMaxEntries = (text: string): Parsed => parseWholeInRange(text, MAX_ENTRIES_RANGE, { one: "entry", many: "entries" });

export interface RetentionDrafts {
  /** What the person typed, or null while the field shows the saved value. */
  days: string | null;
  entries: string | null;
}

export interface RetentionErrors {
  days: string | null;
  entries: string | null;
}

export type RetentionCheck =
  | { ok: true; patch: SettingsPatch }
  | { ok: false; errors: RetentionErrors };

/** Checks both retention fields; the patch holds only those that differ from what is saved. */
export function checkRetention(drafts: RetentionDrafts, saved: WorkspaceSettings): RetentionCheck {
  const days = drafts.days === null ? null : parseKeepDays(drafts.days);
  const entries = drafts.entries === null ? null : parseMaxEntries(drafts.entries);
  const errors: RetentionErrors = {
    days: days && !days.ok ? days.error : null,
    entries: entries && !entries.ok ? entries.error : null,
  };
  if (errors.days !== null || errors.entries !== null) return { ok: false, errors };
  const patch: SettingsPatch = {};
  if (days?.ok && days.value !== saved.activityKeepDays) patch.activityKeepDays = days.value;
  if (entries?.ok && entries.value !== saved.activityMaxEntries) patch.activityMaxEntries = entries.value;
  return { ok: true, patch };
}

/** As saveCaps, for the Activity retention fields. */
export function saveRetention(
  workspace: string,
  drafts: RetentionDrafts,
  saved: WorkspaceSettings,
  request: SettingsRequest,
): Promise<SaveOutcome<RetentionErrors>> {
  return sendChecked(workspace, checkRetention(drafts, saved), request);
}

// The idle stop (wiki: Plugin runtime › As built: the idle stop): minutes before an idle plugin's
// process is stopped, 0 (Never) to 1440, default 10. The field takes 1 to 1440; Never sends 0.

export const DEFAULT_IDLE_MINUTES = 10;
export const IDLE_MINUTES_RANGE = { min: 1, max: 1440 } as const;

export interface IdleDraft {
  /** What the person typed, or null while the field shows the saved value. */
  minutes: string | null;
  /** Never ticked or unticked, or null while it shows the saved state. */
  never: boolean | null;
}

export type IdleCheck = { ok: true; patch: SettingsPatch } | { ok: false; errors: { minutes: string } };

/** Checks the field (unless Never is ticked); the patch holds `pluginIdleMinutes` only when it changes. */
export function checkIdle(draft: IdleDraft, saved: WorkspaceSettings): IdleCheck {
  const never = draft.never ?? saved.pluginIdleMinutes === 0;
  let value: number;
  if (never) value = 0;
  else if (draft.minutes === null) value = saved.pluginIdleMinutes === 0 ? DEFAULT_IDLE_MINUTES : saved.pluginIdleMinutes;
  else {
    const parsed = parseWholeInRange(draft.minutes, IDLE_MINUTES_RANGE, { one: "minute", many: "minutes" });
    if (!parsed.ok) return { ok: false, errors: { minutes: parsed.error } };
    value = parsed.value;
  }
  return { ok: true, patch: value === saved.pluginIdleMinutes ? {} : { pluginIdleMinutes: value } };
}

/** As saveCaps, for the idle stop. */
export function saveIdle(
  workspace: string,
  draft: IdleDraft,
  saved: WorkspaceSettings,
  request: SettingsRequest,
): Promise<SaveOutcome<{ minutes: string }>> {
  return sendChecked(workspace, checkIdle(draft, saved), request);
}
