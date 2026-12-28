// What the numeric limits of a workspace settings section share (Commands: commandSettings.ts,
// Claude Code: claudeSettings.ts): the fields with their server ranges and defaults, read as typed
// with parseWholeInRange, and a `settings.set` patch of those that differ from what is saved. Pure.

import type { SettingsPatch } from "@bindings/SettingsPatch";
import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";
import { parseWholeInRange } from "./settingsForm";
import { settingsFormWords as sf } from "./settingsFormStrings";

/** A setting that is a whole number, both in what is saved and in a patch. */
export type WholeSettingKey = {
  [K in keyof SettingsPatch & keyof WorkspaceSettings]-?: WorkspaceSettings[K] extends number
    ? (number extends NonNullable<SettingsPatch[K]> ? K : never)
    : never;
}[keyof SettingsPatch & keyof WorkspaceSettings];

export interface WholeField<K extends WholeSettingKey> {
  key: K;
  min: number;
  max: number;
  default: number;
  /** Singular and plural of what the field counts, for messages and the unit beside the field. */
  unit: { one: string; many: string };
  /**
   * What 0 means, in words ("no limit"), on a field whose `min` is 0 and whose counts start at 1:
   * the page then never words 0 as a count ("0 processes").
   */
  zero?: string;
}

/** What the person typed per field, or absent/null while the field shows the saved value. */
export type FieldDrafts<K extends string> = Partial<Record<K, string | null>>;
export type FieldErrors<K extends string> = Partial<Record<K, string>>;
export type FieldCheck<K extends string> = { ok: true; patch: SettingsPatch } | { ok: false; errors: FieldErrors<K> };

/** The rules of a section's fields; `section` names it in the error of an unknown key. */
export function wholeFields<K extends WholeSettingKey, F extends WholeField<K>>(fields: readonly F[], section: string) {
  /** The field of `key`. */
  const field = (key: K): F => {
    const found = fields.find((f) => f.key === key);
    if (!found) throw new Error(`Unknown ${section} setting: ${key}`);
    return found;
  };

  return {
    field,
    /** Whether a field's draft is its default (the Reset button is then disabled). */
    isDefault: (f: F, text: string): boolean => text.trim() === String(f.default),
    /** The drafts of `keys` read as whole numbers in range: the values, and the errors of those that are not. */
    parse: (keys: readonly K[], drafts: FieldDrafts<K>): { values: Partial<Record<K, number>>; errors: FieldErrors<K> } => {
      const values: Partial<Record<K, number>> = {};
      const errors: FieldErrors<K> = {};
      for (const key of keys) {
        const draft = drafts[key];
        if (typeof draft !== "string") continue;
        const f = field(key);
        const parsed = parseWholeInRange(draft, f, f.unit);
        if (parsed.ok) values[key] = parsed.value;
        else errors[key] = f.zero === undefined ? parsed.error : sf.t("whole.zeroOr", { zero: f.zero, units: f.unit.many, min: 1, max: f.max });
      }
      return { values, errors };
    },
    /** The patch of the `values` that differ from what is saved. */
    patchOf: (values: Partial<Record<K, number>>, saved: WorkspaceSettings): SettingsPatch => {
      const patch: SettingsPatch = {};
      for (const f of fields) {
        const value = values[f.key];
        if (value !== undefined && value !== saved[f.key]) patch[f.key] = value;
      }
      return patch;
    },
  };
}
