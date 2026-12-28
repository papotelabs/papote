// @vitest-environment jsdom
// Settings › Keyboard shortcuts, one row drawn: the command id is out of sight (in the row's
// tooltip only), the scope is in words, and recording shows a short text in the keys cell with the
// rest of the hint under it, tied to the recorder.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import type { KeyCommandDef } from "../src/keys/keymap";
import { ShortcutRow } from "../src/ui/settings/ShortcutRow";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

const def = {
  owner: "files", ownerName: "Files", id: "rename", title: "Rename", scope: "files.tree-view", defaults: ["F2"], locked: false, palette: true,
} as KeyCommandDef;

function mount() {
  const [recording, setRecording] = createSignal(false);
  const table = document.createElement("table");
  const body = document.createElement("tbody");
  table.append(body);
  document.body.append(table);
  dispose = render(() => createComponent(ShortcutRow, {
    row: { def, key: "files.rename", keys: ["F2"], yours: false, conflicts: [] },
    defs: [def],
    get recording() { return recording(); },
    onRecord: (on: boolean) => { setRecording(on); },
  }), body);
  return { setRecording };
}

describe("a shortcut's row", () => {
  it("keeps the command id out of sight, in the tooltip, and names the scope in words", () => {
    mount();
    const head = document.querySelector('th[scope="row"]');
    expect(head?.textContent).toBe("Rename");
    expect(head?.getAttribute("title")).toBe("files.rename");
    expect(document.querySelector(".cid")).toBeNull();
    const scope = document.querySelector("td.scope");
    expect(scope?.textContent).toBe("Files: tree view");
    expect(scope?.getAttribute("title")).toBe("files.tree-view");
  });

  it("shows a short text in the cell while recording, the rest of the hint under it, tied to it", () => {
    const { setRecording } = mount();
    setRecording(true);
    const recorder = document.querySelector("[data-key-recorder]");
    expect(recorder?.textContent).toBe("Press the new keys…");
    const hint = document.getElementById(recorder?.getAttribute("aria-describedby") ?? "");
    expect(hint?.textContent).toBe("Esc cancels · Backspace leaves it empty");
  });
});
