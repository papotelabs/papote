// The prompts the folder features open: move scenarios, a new folder, a folder's new name. Each is
// a `Prompt` (promptDialog.ts) whose `submit` hands the cleaned answer to what the tab does with it,
// and whose `memo` opens it again (`promptOf`) when the tab comes back to a prompt left open.

import type { ScenarioRow } from "../shared/types.ts";
import type { PromptMemo } from "./keptUi.ts";
import type { Prompt } from "./promptDialog.ts";
import type { Strings } from "./strings.ts";
import { cleanDir, joinPath, lastSegment, withParents } from "./tree.ts";

/** What the prompts do with their answers. */
export interface PromptActs {
  move(rows: readonly ScenarioRow[], dir: string): void;
  create(path: string): void;
  rename(path: string, name: string): void;
}

/** The prompt `memo` names, about the `scenarios` and folders (`known`, every one) there now; null when its scenarios or folder are gone. */
export function promptOf(s: Strings, memo: PromptMemo, scenarios: readonly ScenarioRow[], dirs: readonly string[], known: readonly string[], go: PromptActs): Prompt | null {
  if (memo.kind === "move") {
    const rows = memo.ids.map((id) => scenarios.find((x) => x.id === id)).filter((x): x is ScenarioRow => x !== undefined);
    return rows.length === 0 ? null : movePrompt(s, rows, dirs, (dir) => go.move(rows, dir));
  }
  if (memo.kind === "newFolder") return memo.parent === "" || known.includes(memo.parent) ? newFolderPrompt(s, memo.parent, go.create) : null;
  const { path } = memo;
  return known.includes(path) ? renameFolderPrompt(s, path, (name) => go.rename(path, name)) : null;
}

/** Move `rows` to a folder: the field starts at the first one's folder and offers every `dirs`. */
export function movePrompt(s: Strings, rows: readonly ScenarioRow[], dirs: readonly string[], go: (dir: string) => void): Prompt {
  const one = rows.length === 1 ? rows[0] : undefined;
  return {
    title: one ? s.t("moveTitle", { name: one.name }) : s.plural("moveManyTitle", rows.length),
    label: s.t("moveLabel"), hint: s.t("fFolderHint"), value: rows[0]?.dir ?? "", confirm: s.t("moveConfirm"),
    options: withParents([...dirs, ...rows.map((x) => x.dir)]), allowEmpty: true,
    submit: (value) => go(cleanDir(value)),
    memo: { kind: "move", ids: rows.map((x) => x.id) },
  };
}

/** A new folder inside `parent` ("" the top level), named by a name or a path. */
export function newFolderPrompt(s: Strings, parent: string, go: (path: string) => void): Prompt {
  return {
    title: parent === "" ? s.t("newFolderTitle") : s.t("newFolderIn", { dir: parent }),
    label: s.t("newFolderLabel"), hint: s.t("newFolderHint"), value: "", confirm: s.t("newFolderConfirm"),
    submit: (value) => go(joinPath(parent, cleanDir(value))),
    memo: { kind: "newFolder", parent },
  };
}

/** The new name of folder `path`. */
export function renameFolderPrompt(s: Strings, path: string, go: (name: string) => void): Prompt {
  const name = lastSegment(path);
  return {
    title: s.t("renameFolderTitle", { name }), label: s.t("renameFolderLabel"), value: name, confirm: s.t("renameFolderConfirm"),
    submit: (value) => go(cleanDir(value)),
    memo: { kind: "rename", path },
  };
}
