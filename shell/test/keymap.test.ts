// The keymap's pure parts: canonical keys, what a press is, which command fires where focus is,
// conflicts and the Replace change, and the shortcuts page's list and recorder.

import { describe, expect, it } from "vitest";
import { canonical, isReserved, physical, pressBinding, sameKeys, type Press } from "../src/keys/chord";
import { matchCommands } from "../src/keys/commandMatch";
import { bindChange, blocksInText, conflictsOf, overridesOf, resolveKey, type KeyCommandDef } from "../src/keys/keymap";
import { keepChange, recordKey, shortcutList } from "../src/keys/shortcutRows";

const RESERVED = ["Mod+K", "Ctrl+K", "Mod+,", "Ctrl+,", "Esc"];

function def(owner: string, id: string, keys: string[], extra: Partial<KeyCommandDef> = {}): KeyCommandDef {
  return { owner, ownerName: owner === "papote" ? "Papote" : `${owner.slice(0, 1).toUpperCase()}${owner.slice(1)}`, id, title: id, scope: "global", defaults: keys, locked: false, palette: true, ...extra };
}

function press(over: Partial<Press>): Press {
  return { key: "", code: "", ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, ...over };
}

describe("chord", () => {
  it("writes a binding one way", () => {
    expect(canonical("shift+mod+p")).toBe("Mod+Shift+P");
    expect(canonical("Escape")).toBe("Esc");
    expect(canonical("ctrl+f13")).toBe("Ctrl+F13");
    expect(canonical("Mod+Mod+K")).toBeNull();
    expect(canonical("Hyper+K")).toBeNull();
    expect(canonical("")).toBeNull();
    expect(canonical("F25")).toBeNull();
  });

  it("makes Mod the primary modifier of the OS", () => {
    expect(sameKeys("Mod+K", "Ctrl+K", false)).toBe(true);
    expect(sameKeys("Mod+K", "Ctrl+K", true)).toBe(false);
    expect(physical("Mod+Shift+F", true)).toBe("meta+shift+F");
    expect(isReserved("Ctrl+,", RESERVED, false)).toBe(true);
    expect(isReserved("Ctrl+Shift+K", RESERVED, false)).toBe(false);
  });

  it("reads a press by the key's place", () => {
    expect(pressBinding(press({ key: "!", code: "Digit1", shiftKey: true }), false)).toBe("Shift+1");
    expect(pressBinding(press({ key: "k", code: "KeyK", ctrlKey: true }), false)).toBe("Mod+K");
    expect(pressBinding(press({ key: "k", code: "KeyK", metaKey: true, ctrlKey: true }), true)).toBe("Mod+Ctrl+K");
    expect(pressBinding(press({ key: "Escape", code: "Escape" }), false)).toBe("Esc");
    expect(pressBinding(press({ key: ",", code: "Comma", ctrlKey: true }), false)).toBe("Mod+,");
    expect(pressBinding(press({ key: "Shift", code: "ShiftLeft", shiftKey: true }), false)).toBeNull();
    // The Windows key is no modifier.
    expect(pressBinding(press({ key: "e", code: "KeyE", metaKey: true }), false)).toBeNull();
  });

  it("reads AltGr typing a character as text, not Mod+Alt", () => {
    const altGr = (key: string, code: string) => press({ key, code, ctrlKey: true, altKey: true, getModifierState: (m: string) => m === "AltGraph" });
    expect(pressBinding(altGr("@", "KeyQ"), false)).toBeNull();
    expect(pressBinding(altGr("€", "KeyE"), false)).toBeNull();
    expect(pressBinding(altGr("²", "Digit2"), false)).toBeNull();
    // Ctrl+Alt on a key that types its own letter stays a binding.
    expect(pressBinding(altGr("k", "KeyK"), false)).toBe("Mod+Alt+K");
    expect(pressBinding(press({ key: "@", code: "KeyQ", ctrlKey: true, altKey: true }), false)).toBe("Mod+Alt+Q");
  });
});

describe("keymap", () => {
  const save = def("files", "save", ["Mod+S"], { scope: "editor" });
  const saveAll = def("files", "save-all", ["Mod+S"]);
  const quick = def("files", "quick-open", ["Mod+P"]);
  const wikiSearch = def("wiki", "search", ["Mod+Shift+F"]);
  const filesSearch = def("files", "search", ["Mod+Shift+F"]);
  const rename = def("files", "rename", ["F2"], { scope: "files.explorer" });
  const defs = [save, saveAll, quick, filesSearch, wikiSearch, rename];
  const none = new Map<string, readonly string[]>();

  it("fires the innermost scope's command", () => {
    expect(resolveKey(defs, none, ["editor", "global"], "Mod+S", false, false)).toBe(save);
    expect(resolveKey(defs, none, ["global"], "Mod+S", false, false)).toBe(saveAll);
    expect(resolveKey(defs, none, ["files.explorer", "global"], "F2", false, false)).toBe(rename);
    expect(resolveKey(defs, none, ["global"], "F2", false, false)).toBeNull();
  });

  it("lets only Mod, Ctrl or Alt keys fire from a text field", () => {
    expect(resolveKey(defs, none, ["files.explorer", "global"], "F2", true, false)).toBeNull();
    expect(resolveKey(defs, none, ["global"], "Mod+P", true, false)).toBe(quick);
  });

  it("never fires an outsideText command from a text field, Alt or not", () => {
    const back = def("papote", "history.back", ["Alt+ArrowLeft"], { outsideText: true });
    expect(resolveKey([back], none, ["global"], "Alt+ArrowLeft", false, false)).toBe(back);
    expect(resolveKey([back], none, ["global"], "Alt+ArrowLeft", true, false)).toBeNull();
    expect(resolveKey([back], none, ["global"], "Alt+ArrowLeft", true, true)).toBeNull();
  });

  it("keeps the browser's own Back from a text field on the history keys bound now", () => {
    const back = def("papote", "history.back", ["Alt+ArrowLeft"], { outsideText: true });
    const fwd = def("papote", "history.forward", ["Alt+ArrowRight"], { outsideText: true });
    const plain = def("files", "word", ["Alt+ArrowUp"]);
    expect(blocksInText([back, fwd, plain], none, "Alt+ArrowLeft", false)).toBe(true);
    expect(blocksInText([back, fwd, plain], none, "Alt+ArrowRight", false)).toBe(true);
    // Not a browser history key, nor one on a command that may fire in a field.
    expect(blocksInText([back, fwd, plain], none, "Alt+ArrowUp", false)).toBe(false);
    expect(blocksInText([back, fwd], none, "Ctrl+ArrowLeft", false)).toBe(false);
    // macOS: Option+← moves by word, never blocked; ⌘[ is history there.
    expect(blocksInText([back], none, "Alt+ArrowLeft", true)).toBe(false);
    const macBack = def("papote", "history.back", ["Mod+["], { outsideText: true });
    expect(blocksInText([macBack], none, "Mod+[", true)).toBe(true);
    // Back moved to another key: Alt+← is freed, and the new key is no browser key.
    const moved = overridesOf([{ owner: "papote", command: "history.back", keys: ["Mod+Shift+B"] }]);
    expect(blocksInText([back], moved, "Alt+ArrowLeft", false)).toBe(false);
    expect(blocksInText([back], moved, "Mod+Shift+B", false)).toBe(false);
    const moved2 = overridesOf([{ owner: "papote", command: "history.forward", keys: ["Alt+ArrowLeft"] }]);
    expect(blocksInText([fwd], moved2, "Alt+ArrowLeft", false)).toBe(true);
  });

  it("takes the person's keys over the defaults, an empty list removing them", () => {
    const ov = overridesOf([{ owner: "files", command: "quick-open", keys: ["Alt+P"] }, { owner: "files", command: "save-all", keys: [] }]);
    expect(resolveKey(defs, ov, ["global"], "Mod+P", false, false)).toBeNull();
    expect(resolveKey(defs, ov, ["global"], "Alt+P", false, false)).toBe(quick);
    expect(resolveKey(defs, ov, ["global"], "Mod+S", false, false)).toBeNull();
  });

  it("never fires a locked command: the shell handles those", () => {
    const palette = def("papote", "palette", ["Mod+K"], { locked: true });
    expect(resolveKey([palette], none, ["global"], "Mod+K", false, false)).toBeNull();
  });

  it("finds two commands on one key in one scope, the first listed winning", () => {
    const c = conflictsOf(defs, none, false);
    expect(c.get("wiki.search")?.[0]?.winner).toBe(filesSearch);
    expect(c.get("files.search")?.[0]?.others).toEqual([wikiSearch]);
    // Mod+S in editor and in global is no conflict.
    expect(c.has("files.save")).toBe(false);
  });

  it("sends a Replace as one change naming both commands", () => {
    expect(bindChange(defs, none, quick, "Mod+Shift+F", false)).toEqual([
      { owner: "files", command: "quick-open", keys: ["Mod+Shift+F"] },
      { owner: "files", command: "search", keys: [] },
      { owner: "wiki", command: "search", keys: [] },
    ]);
    expect(bindChange(defs, none, quick, null, false)).toEqual([{ owner: "files", command: "quick-open", keys: [] }]);
    expect(keepChange(defs, none, wikiSearch, "Mod+Shift+F", false)).toEqual([{ owner: "files", command: "search", keys: [] }]);
  });
});

describe("palette commands", () => {
  const items = [
    { def: def("papote", "home", [], { title: "Go to Home" }) },
    { def: def("runner", "restart", [], { title: "Restart the run", ownerName: "Runner" }) },
    { def: def("papote", "server", [], { title: "Restart Papote's server" }) },
    { def: def("papote", "hidden", [], { title: "Restart hidden", palette: false }) },
  ];

  it("lists titles that start with the query first, then those holding it, then other matches", () => {
    const found = matchCommands(items, "restart");
    expect(found.map((m) => m.item.def.id)).toEqual(["restart", "server"]);
    expect(found[0]?.mark).toEqual({ start: 0, end: 7 });
    expect(matchCommands(items, "runner").map((m) => m.item.def.id)).toEqual(["restart"]);
    expect(matchCommands(items, "")).toHaveLength(3);
  });
});

describe("shortcuts page", () => {
  const label = (k: string) => k.replace(/Mod/g, "Ctrl").replace(/\+/g, " ");
  const palette = def("papote", "palette", ["Mod+K"], { locked: true });
  const newConvo = def("papote", "conversation.new", ["Mod+Shift+N"]);
  const changes = def("git", "changes", ["Mod+Shift+G"]);
  const tests = def("runner", "test-file", []);
  const defs = [palette, newConvo, changes, tests];

  it("groups by owner, Papote first, and counts what the person set and what is gone", () => {
    const bindings = [{ owner: "git", command: "changes", keys: ["Alt+G"] }, { owner: "mockups", command: "open", keys: ["Mod+Alt+M"] }];
    const list = shortcutList([changes, ...defs.filter((d) => d !== changes)], bindings, overridesOf(bindings), "", "all", false, label);
    expect(list.groups.map((g) => g.owner)).toEqual(["papote", "git", "runner"]);
    expect(list.groups[1]?.rows[0]?.keys).toEqual(["Alt+G"]);
    expect(list.gone).toEqual([bindings[1]]);
    expect(list.counts).toEqual({ all: 4, yours: 2, conflicts: 0 });
  });

  it("finds a command by its keys as the person types them", () => {
    const none = new Map<string, readonly string[]>();
    const ids = (q: string) => shortcutList(defs, [], none, q, "all", false, label).groups.flatMap((g) => g.rows.map((r) => r.key));
    expect(ids("ctrl shift g")).toEqual(["git.changes"]);
    expect(ids("mod+shift+n")).toEqual(["papote.conversation.new"]);
    expect(ids("runner.test")).toEqual(["runner.test-file"]);
  });

  it("reads what a key pressed while recording means", () => {
    const none = new Map<string, readonly string[]>();
    expect(recordKey(defs, none, tests, null, RESERVED, false)).toBeNull();
    expect(recordKey(defs, none, tests, "Esc", RESERVED, false)).toEqual({ kind: "cancel" });
    expect(recordKey(defs, none, tests, "Backspace", RESERVED, false)).toEqual({ kind: "clear" });
    expect(recordKey(defs, none, tests, "Ctrl+K", RESERVED, false)).toEqual({ kind: "reserved", key: "Ctrl+K" });
    expect(recordKey(defs, none, tests, "Mod+Shift+G", RESERVED, false)).toEqual({ kind: "taken", key: "Mod+Shift+G", holders: [changes] });
    expect(recordKey(defs, none, tests, "Mod+Alt+T", RESERVED, false)).toEqual({ kind: "free", key: "Mod+Alt+T" });
    expect(recordKey(defs, none, changes, "Ctrl+Shift+G", RESERVED, false)).toEqual({ kind: "same", key: "Ctrl+Shift+G" });
  });
});
