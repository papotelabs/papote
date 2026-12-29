// A table-driven limit field's numbers as words (LimitsForm.tsx): the unit after the field and the
// range after its hint. On a field where 0 means something else than a count (`zero`: "no limit"),
// both say that word, never "0 processes", as the per-turn cap does (turnCapText.ts).

import { lim } from "./limitStrings";

/** What of a field these words need (state/fieldLimits.ts's `WholeField`). */
export interface WordedLimit {
  min: number;
  max: number;
  default: number;
  unit: { one: string; many: string };
  zero?: string;
}

/** The unit after the field, by what it holds: `process` for 1, `processes (no limit)` for 0 on a field with `zero`. */
export function limitUnit(field: WordedLimit, text: string): string {
  const typed = text.trim();
  const count = typed === "" ? Number.NaN : Number(typed);
  if (count === 1) return field.unit.one;
  if (count === 0 && field.zero !== undefined) return lim("unitZero", { unit: field.unit.many, zero: field.zero });
  return field.unit.many;
}

/**
 * The width of a card's unit column (look.ts's WS_POST, through `--ws-post`): its longest unit on
 * one line, `processes (no limit)` included, and never under the 5.5rem every other card's has, so
 * the fields of a card stay in one column whatever each one holds.
 */
export function unitColumn(fields: readonly WordedLimit[]): string {
  const longest = Math.max(0, ...fields.flatMap((f) => [f.unit.one, f.unit.many, limitUnit(f, "0")].map((u) => u.length)));
  return `max(5.5rem, ${String(longest)}ch)`;
}

/** After the hint: `1 to 240. Default 10.`, or `0 for no limit, or 1 to 16. Default: no limit.` on a field with `zero`. */
export function limitRange(field: WordedLimit): string {
  if (field.zero === undefined) return lim("range", { min: field.min, max: field.max, default: field.default });
  return lim("rangeZero", { zero: field.zero, min: 1, max: field.max, default: field.default === 0 ? field.zero : field.default });
}
