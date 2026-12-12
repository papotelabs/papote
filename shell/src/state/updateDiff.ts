// An update's permission change in words (UpdateDiffLines): the rows as one line. Pure.

import type { PermissionRow } from "./storePage";

/** "files src/**; programs git": each row's title in lower case, then its values. */
export function diffText(rows: readonly Pick<PermissionRow, "title" | "values">[]): string {
  return rows.map((r) => `${r.title.toLowerCase()} ${r.values.join(", ")}`).join("; ");
}
