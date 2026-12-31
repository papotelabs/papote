// Settings › This workspace: the per-turn cap's two fields and the Activity retention's two, read
// as the person typed them and checked as `settings.set` will (wiki: Providers › Per-turn cap,
// MVP row 169). Pure: the view and the tests share it; the request is passed in.

import type { SettingsPatch } from "@bindings/SettingsPatch";
import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";
import type { WholeSettingKey } from "./fieldLimits";
import { settingsFormWords as sf } from "./settingsFormStrings";

/** The defaults of a new workspace: 0, no cap. */
export const DEFAULT_MAX_STEPS = 0;
export const DEFAULT_MAX_COST = 0;

/** Whether a per-turn limit (steps or dollars) caps anything: 0 means no cap. */
export function capIsSet(value: number): boolean {
  return value > 0;
}

/** The backend holds steps in a `u32`. */
export const MAX_STEPS_LIMIT = 4_294_967_295;

/** The server's `COST_CAP_MAX_USD` (crates/papote-core/src/conversation_settings.rs), which refuses more with -32602. */
export const MAX_COST_LIMIT = 10_000;

export type Parsed = { ok: true; value: number } | { ok: false; error: string };

/** Digits only: no sign, no exponent, no decimal point. */
const INTEGER = /^\d+$/;
/** A plain decimal: `5`, `5.`, `5.50`, `.5`; no sign, no exponent, no thousands separator. */
const DECIMAL = /^(?:\d+(?:\.\d*)?|\.\d+)$/;

/**
 * A whole number from `min` to `max`, counted in `unit` (singular, plural), for the error messages.
 * `open`: `max` is only a storage limit, not a choice, so the messages name it only once it is
 * passed ("Enter a whole number of steps, 1 or more.").
 */
export function parseWholeInRange(
  text: string,
  range: { min: number; max: number },
  unit: { one: string; many: string },
  open = false,
): Parsed {
  const t = text.trim();
  const of = (count: number) => ({ count, unit: count === 1 ? unit.one : unit.many });
  const span = { units: unit.many, min: range.min, max: range.max };
  const fail = (error: string): Parsed => ({ ok: false, error });
  if (t === "") return fail(sf.t(open ? "whole.emptyOpen" : "whole.empty", span));
  if (/^-\s*\d/.test(t)) return fail(sf.t("whole.atLeast", of(range.min)));
  if (!INTEGER.test(t)) return fail(sf.t(open ? "whole.notWholeOpen" : "whole.notWhole", span));
  const value = Number(t);
  if (!Number.isSafeInteger(value) || value > range.max) return fail(sf.t("whole.atMost", of(range.max)));
  if (value < range.min) return fail(sf.t("whole.atLeast", of(range.min)));
  return { ok: true, value };
}

/** A unit of this file's fields, from the catalogue. */
function unitOf(one: "step" | "day" | "entry" | "minute", many: "steps" | "days" | "entries" | "minutes") {
  return { one: sf.t(`unit.${one}`), many: sf.t(`unit.${many}`) };
}

/** Max steps per turn: a whole number from 0 (no cap) to the backend's limit. */
export function parseSteps(text: string): Parsed {
  return parseWholeInRange(text, { min: 0, max: MAX_STEPS_LIMIT }, unitOf("step", "steps"), true);
}

/**
 * Max cost per turn: 0 (no cap), or an amount as the backend counts it (whole millionths), in
 * dollars or percent points of the plan's window by the provider; a `$` before or `%` after is ignored.
 */
export function parseCost(text: string): Parsed {
  const t = text.trim().replace(/^\$\s*/, "").replace(/\s*%$/, "");
  const fail = (error: string): Parsed => ({ ok: false, error });
  if (t === "") return fail(sf.t("cost.empty"));
  if (/^-\s*[\d.]/.test(t)) return fail(sf.t("cost.notNegative"));
  if (!DECIMAL.test(t)) return fail(sf.t("cost.notDecimal"));
  const value = Number(t);
  // Compared as typed, before rounding, as the server does.
  if (!Number.isFinite(value) || value > MAX_COST_LIMIT) {
    return fail(sf.t("cost.tooLarge", { max: `$${MAX_COST_LIMIT.toLocaleString("en-US", { minimumFractionDigits: 2 })}` }));
  }
  if (value === 0) return { ok: true, value: 0 };
  // The backend rounds to millionths of a dollar: a cap that rounds to nothing would be no cap.
  if (Math.round(value * 1_000_000) < 1) return fail(sf.t("cost.tooSmall"));
  return { ok: true, value };
}

/** A saved cost as the field shows it: `5.00`, `0.25`, `0.004`. */
export function costText(usd: number): string {
  return Number.isInteger(Math.round(usd * 100 * 1e6) / 1e6) ? usd.toFixed(2) : String(usd);
}

/** What the person typed per field, or null while the field shows the saved value. */
export type PairDrafts<K extends string> = Record<K, string | null>;
/** Each field's error, or null when it reads well. */
export type PairErrors<K extends string> = Record<K, string | null>;
export type PairCheck<K extends string> = { ok: true; patch: SettingsPatch } | { ok: false; errors: PairErrors<K> };

/** How a field of a pair reads its draft, and the setting it changes. */
interface PairField {
  parse: (text: string) => Parsed;
  key: WholeSettingKey;
}

/** Checks every field of a pair; the patch holds only the fields that differ from what is saved. */
function checkPair<K extends string>(drafts: PairDrafts<K>, fields: Record<K, PairField>, saved: WorkspaceSettings): PairCheck<K> {
  const names = Object.keys(fields) as K[];
  const parsed = names.map((name) => {
    const draft = drafts[name];
    return { name, field: fields[name], result: draft === null ? null : fields[name].parse(draft) };
  });
  const errors = {} as PairErrors<K>;
  for (const { name, result } of parsed) errors[name] = result && !result.ok ? result.error : null;
  if (parsed.some(({ result }) => result?.ok === false)) return { ok: false, errors };
  const patch: SettingsPatch = {};
  for (const { field, result } of parsed) {
    if (result?.ok && result.value !== saved[field.key]) patch[field.key] = result.value;
  }
  return { ok: true, patch };
}

export type CapDrafts = PairDrafts<"steps" | "cost">;
export type CapErrors = PairErrors<"steps" | "cost">;
export type CapCheck = PairCheck<"steps" | "cost">;

const CAP_FIELDS: Record<"steps" | "cost", PairField> = {
  steps: { parse: parseSteps, key: "maxStepsPerTurn" },
  cost: { parse: parseCost, key: "maxCostPerTurn" },
};

/** Checks both fields; the patch holds only the fields that differ from what is saved. */
export function checkCaps(drafts: CapDrafts, saved: WorkspaceSettings): CapCheck {
  return checkPair(drafts, CAP_FIELDS, saved);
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

export const parseKeepDays = (text: string): Parsed => parseWholeInRange(text, KEEP_DAYS_RANGE, unitOf("day", "days"));
export const parseMaxEntries = (text: string): Parsed => parseWholeInRange(text, MAX_ENTRIES_RANGE, unitOf("entry", "entries"));

export type RetentionDrafts = PairDrafts<"days" | "entries">;
export type RetentionErrors = PairErrors<"days" | "entries">;
export type RetentionCheck = PairCheck<"days" | "entries">;

const RETENTION_FIELDS: Record<"days" | "entries", PairField> = {
  days: { parse: parseKeepDays, key: "activityKeepDays" },
  entries: { parse: parseMaxEntries, key: "activityMaxEntries" },
};

/** Checks both retention fields; the patch holds only those that differ from what is saved. */
export function checkRetention(drafts: RetentionDrafts, saved: WorkspaceSettings): RetentionCheck {
  return checkPair(drafts, RETENTION_FIELDS, saved);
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

export type IdleDraft = {
  /** What the person typed, or null while the field shows the saved value. */
  minutes: string | null;
  /** Never ticked or unticked, or null while it shows the saved state. */
  never: boolean | null;
};

export type IdleCheck = { ok: true; patch: SettingsPatch } | { ok: false; errors: { minutes: string } };

/** Checks the field (unless Never is ticked); the patch holds `pluginIdleMinutes` only when it changes. */
export function checkIdle(draft: IdleDraft, saved: WorkspaceSettings): IdleCheck {
  const never = draft.never ?? saved.pluginIdleMinutes === 0;
  let value: number;
  if (never) value = 0;
  else if (draft.minutes === null) value = saved.pluginIdleMinutes === 0 ? DEFAULT_IDLE_MINUTES : saved.pluginIdleMinutes;
  else {
    const parsed = parseWholeInRange(draft.minutes, IDLE_MINUTES_RANGE, unitOf("minute", "minutes"));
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
