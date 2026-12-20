// `ui-date-field` and `ui-time-field`: a day or a time of day, picked with the system's own picker
// and shown in the person's locale (`19/12/2026`, `12/19/2026`; `14:30`, `2:30 PM`), while the value
// a view sets and hears is always the same plain text: `YYYY-MM-DD` for a date, `HH:MM` (24-hour)
// for a time. Their entries in `ComponentProps`, `ComponentEvents` and `COMPONENTS` are in
// components.ts, componentEvents.ts and componentSpecs.ts.

import type { FieldNotes } from "./forms.js";

/**
 * A day: `value`, `min` and `max` are `YYYY-MM-DD` (`2026-12-19`); any other text is none (an
 * empty field, no bound). The shell shows the day in the person's locale and its picker; `change`
 * comes once a whole day is chosen or typed, or the field is emptied (`""`). The shell shows it at
 * once; the view may set `value` back. `label` is required; `labelHidden` makes it the accessible
 * name only, as a text field's.
 */
export interface DateFieldProps extends FieldNotes {
  label: string;
  labelHidden?: boolean;
  value?: string;
  min?: string;
  max?: string;
  disabled?: boolean;
}

/**
 * A time of day: `value`, `min` and `max` are `HH:MM`, 24-hour (`09:05`, `14:30`); any other text
 * is none. Shown in the person's locale (12- or 24-hour) with the system's picker, to the minute.
 * `change` as a date field's.
 */
export interface TimeFieldProps extends FieldNotes {
  label: string;
  labelHidden?: boolean;
  value?: string;
  min?: string;
  max?: string;
  disabled?: boolean;
}

/** `change`: the day (`YYYY-MM-DD`) or time (`HH:MM`) chosen, `""` when the field was emptied. */
export interface DateTimeFieldEvents {
  change: { value: string };
}

const DATE = /^(\d{4})-(\d{2})-(\d{2})$/;
const TIME = /^([01]\d|2[0-3]):([0-5]\d)$/;

/** Whether `value` is a real day written `YYYY-MM-DD` (`2026-02-30` is not). */
export function isDateValue(value: unknown): value is string {
  if (typeof value !== "string") return false;
  const m = DATE.exec(value);
  if (!m) return false;
  const [year, month, day] = [Number(m[1]), Number(m[2]), Number(m[3])];
  if (year < 1 || month < 1 || month > 12 || day < 1) return false;
  return day <= new Date(Date.UTC(year, month, 0)).getUTCDate();
}

/** Whether `value` is a time of day written `HH:MM`, 24-hour (`00:00` to `23:59`). */
export function isTimeValue(value: unknown): value is string {
  return typeof value === "string" && TIME.test(value);
}
