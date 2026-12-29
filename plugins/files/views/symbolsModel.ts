// The workspace's symbols, as Files' `symbols.search` answers them (Ctrl T, and `#` in Ctrl P). What
// the backend sends is read leniently: an item that is not one is left out, never thrown. Pure: no worker.

import type { SymbolKind } from "@papote/plugin";

/** The icon of each kind, among the shell's own (the badge of the editor's strip is its letter). */
export const KIND_ICON: Record<SymbolKind, string> = {
  file: "file", module: "package", namespace: "package", package: "package", class: "square", method: "zap", property: "tag",
  field: "tag", constructor: "zap", enum: "list-tree", interface: "puzzle", function: "zap", variable: "circle", constant: "circle",
  string: "type", number: "circle", boolean: "circle", array: "list-tree", object: "square", key: "tag", null: "circle",
  enumMember: "tag", struct: "square", event: "bell", operator: "zap", typeParameter: "type",
};

const isKind = (v: unknown): v is SymbolKind => typeof v === "string" && Object.hasOwn(KIND_ICON, v);

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null;

/** A symbol of the workspace, as `symbols.search` answers it. */
export interface WorkspaceHit {
  name: string;
  kind: SymbolKind;
  path: string;
  /** 1-based. */
  line: number;
  /** 0-based, UTF-16. */
  col?: number;
  container?: string;
}

/** The `symbols.search` answer's items, read; null when it is not `{ items: [...] }`. A bad item is left out. */
export function readWorkspaceSymbols(answer: unknown): WorkspaceHit[] | null {
  if (!isRecord(answer) || !Array.isArray(answer.items)) return null;
  return answer.items.flatMap((i: unknown): WorkspaceHit[] => {
    if (!isRecord(i) || typeof i.name !== "string" || i.name === "" || !isKind(i.kind) || typeof i.path !== "string" || i.path === "") return [];
    if (typeof i.line !== "number" || !Number.isInteger(i.line) || i.line < 1) return [];
    return [{
      name: i.name,
      kind: i.kind,
      path: i.path,
      line: i.line,
      ...(typeof i.col === "number" && Number.isInteger(i.col) && i.col >= 0 ? { col: i.col } : {}),
      ...(typeof i.container === "string" && i.container !== "" ? { container: i.container } : {}),
    }];
  });
}
