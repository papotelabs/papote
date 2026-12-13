// The editor's language entries in the right-click menu: each only when its slot is offered, run
// at the place under the pointer.

import type { EditorView } from "@codemirror/view";
import { describe, expect, it, vi } from "vitest";
import { languageEntries, type LanguageActions } from "../src/editor/editorMenus";
import type { MenuEntry } from "../src/ui/lib/contextMenu";

const view = {} as unknown as EditorView;

function actions(offered: readonly string[]) {
  const run = { definition: vi.fn(() => true), typeDefinition: vi.fn(() => true), implementation: vi.fn(() => true), references: vi.fn(() => true) };
  const all: LanguageActions = { offers: (name) => offered.includes(name), ...run };
  return { all, run };
}

const plain = (entries: MenuEntry[]) => entries.flatMap((e) => (typeof e === "object" && "run" in e ? [e] : []));

describe("language entries", () => {
  it("offer only the slots the node asked for", () => {
    expect(languageEntries(view, null, 0)).toEqual([]);
    expect(languageEntries(view, actions([]).all, 0)).toEqual([]);
    const ids = plain(languageEntries(view, actions(["definition", "references"]).all, 0)).map((e) => e.id);
    expect(ids).toEqual(["editor.go-definition", "editor.find-references"]);
  });

  it("list definition, type definition, implementations, references with their keys", () => {
    const entries = plain(languageEntries(view, actions(["definition", "typeDefinition", "implementation", "references"]).all, 0, false));
    expect(entries.map((e) => [e.label, e.keys])).toEqual([
      ["Go to definition", "F12"],
      ["Go to type definition", undefined],
      ["Go to implementations", "Ctrl F12"],
      ["Find references", "Shift F12"],
    ]);
  });

  it("run at the place given", () => {
    const { all, run } = actions(["definition", "typeDefinition", "implementation", "references"]);
    for (const e of plain(languageEntries(view, all, 42))) {
      e.run();
    }
    for (const fn of Object.values(run)) expect(fn).toHaveBeenCalledWith(view, 42);
  });
});
