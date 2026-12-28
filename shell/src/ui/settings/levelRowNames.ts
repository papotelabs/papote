// The words for a row of an approval level when a sentence points at it (wiki: Permissions and
// approval levels › 4, 8): Try it's answer and a rule's "Never used" note. A row is named as the
// page shows it, by what it lets happen (state/levelRules.ts `itemWords`), never by its raw item.

import type { ApprovalLevel, LevelRule, Matched, NeverUsed } from "../../api/levelWire";
import { itemWords } from "../../state/levelRules";
import { lv } from "./levelStrings";

/** The rows a `Matched` index points into: the shown level's locked rows and rules, the scope's Always deny list. */
export interface RowLists {
  locked?: readonly LevelRule[];
  rules?: readonly LevelRule[];
  alwaysDeny?: readonly string[];
}

/**
 * The words for the row a `Matched` points at: a locked row, an item of Always deny, a rule (with
 * its number), or Everything else. A row missing from `rows` is named by its place alone.
 */
export function matchedName(matched: Matched, rows: RowLists = {}): string {
  if (matched.row === "everything-else") return lv("else.name");
  if (matched.row === "locked") {
    const item = rows.locked?.[matched.index]?.item;
    return item === undefined ? lv("row.lockedAny") : lv("row.locked", { words: itemWords(item) });
  }
  if (matched.row === "always-deny") {
    const item = rows.alwaysDeny?.[matched.index];
    return item === undefined ? lv("row.alwaysDeny") : lv("row.denied", { words: itemWords(item) });
  }
  const item = rows.rules?.[matched.index]?.item;
  const number = matched.index + 1;
  return item === undefined ? lv("row.ruleNumber", { number }) : lv("row.rule", { words: itemWords(item), number });
}

/** The row that hides rule `index` of `level`, as a sentence, or null when nothing does. */
export function neverUsedNote(level: ApprovalLevel, never: readonly NeverUsed[], index: number, rows: Omit<RowLists, "rules"> = {}): string | null {
  const found = never.find((n) => n.rule === index);
  if (found === undefined) return null;
  const by = found.covered_by;
  const above = by.row === "rule" ? level.rules[by.index]?.item : undefined;
  if (above !== undefined) return lv("never.above", { words: itemWords(above) });
  return lv("never.by", { row: matchedName(by, { ...rows, rules: level.rules }) });
}
