// The right-click items of the editor, Settings' rows, the file dialog and pane heads, as data
// (editor/editorMenus.ts, ui/settings/settingsMenus.ts, ui/lib/fileDialogMenu.ts,
// ui/plugins/paneMenu.ts): which items each offers, in which groups, greyed or checked, and what
// they run.

import { ChangeSet } from "@codemirror/state";
import { describe, expect, it, vi } from "vitest";
import { diffUseEntries, findEntries, proposalEntries } from "../src/editor/editorMenus";
import { SEPARATOR, isSubmenu, tidy, type MenuAction, type MenuEntry } from "../src/ui/lib/contextMenu";
import { fileDialogEntries, type FileMenuFacts } from "../src/ui/lib/fileDialogMenu";
import { paneHeadItems } from "../src/ui/plugins/paneMenu";
import {
  keptSecretEntries,
  pluginCardEntries,
  providerEntries,
  secretSettingEntries,
  settingEntries,
  shortcutEntries,
  storeEntries,
} from "../src/ui/settings/settingsMenus";

const noop = () => undefined;
const ids = (entries: readonly MenuEntry[]) => tidy(entries).map((e) => (e === SEPARATOR ? "|" : e.id));
const action = (entries: readonly MenuEntry[], id: string): MenuAction => {
  const found = entries.find((e): e is MenuAction => e !== SEPARATOR && !isSubmenu(e) && e.id === id);
  if (!found) throw new Error(`no ${id}`);
  return found;
};

describe("editor", () => {
  it("offers Find and Replace with their keys, Replace greyed where the bar cannot replace", () => {
    const open = vi.fn();
    const entries = findEntries(false, open, false);
    expect(ids(entries)).toEqual(["editor.find", "editor.replace"]);
    expect(action(entries, "editor.find").keys).toBe("Ctrl F");
    expect(action(entries, "editor.replace").keys).toBe("Ctrl H");
    expect(action(entries, "editor.replace").disabled).toBe(true);
    action(entries, "editor.replace").run();
    expect(open).toHaveBeenCalledWith(true);
  });

  it("offers Accept and Reject on a proposal, Dismiss on one out of date", () => {
    const settle = vi.fn();
    const fresh = { id: "p1", changes: ChangeSet.of([{ from: 0, insert: "x" }], 3) };
    expect(ids(proposalEntries(fresh, settle, false, false))).toEqual(["proposal.accept", "proposal.reject"]);
    action(proposalEntries(fresh, settle, false, false), "proposal.accept").run();
    expect(settle).toHaveBeenCalledWith("p1", "accept");
    expect(action(proposalEntries(fresh, settle, true, false), "proposal.accept").disabled).toBe(true);
    const stale = proposalEntries({ id: "p2", changes: null }, settle, false, false);
    expect(ids(stale)).toEqual(["proposal.dismiss"]);
    action(stale, "proposal.dismiss").run();
    expect(settle).toHaveBeenLastCalledWith("p2", "dismiss");
  });

  it("offers Use a, Use b on the change under the pointer, none off the changes", () => {
    const use = vi.fn();
    const labels = { a: "HEAD", b: "Working tree" };
    expect(diffUseEntries(-1, labels, use)).toEqual([]);
    const entries = diffUseEntries(2, labels, use);
    expect(entries.map((e) => (e === SEPARATOR || isSubmenu(e) ? e : e.label))).toEqual(["Use HEAD", "Use Working tree"]);
    action(entries, "diff.use-b").run();
    expect(use).toHaveBeenCalledWith(2, "b");
  });
});

describe("settings rows", () => {
  it("a provider row: Make default where offered | Detect again", () => {
    const ops = { detect: vi.fn(), makeDefault: vi.fn() };
    expect(ids(providerEntries({ busy: false, forced: false, offersDefault: true }, ops))).toEqual(["provider.make-default", "|", "provider.detect"]);
    expect(ids(providerEntries({ busy: false, forced: false, offersDefault: false }, ops))).toEqual(["provider.detect"]);
    const forced = providerEntries({ busy: false, forced: true, offersDefault: true }, ops);
    expect(action(forced, "provider.make-default").disabled).toBe(true);
    expect(action(forced, "provider.detect").disabled).toBe(false);
    action(forced, "provider.detect").run();
    expect(ops.detect).toHaveBeenCalled();
  });

  it("a shortcut row: Change…, Reset when yours | Copy command id; a locked one only copies", () => {
    const ops = { change: vi.fn(), reset: vi.fn() };
    const row = { id: "core.palette", locked: false, yours: true, busy: false };
    expect(ids(shortcutEntries(row, ops))).toEqual(["shortcut.change", "shortcut.reset", "|", "shortcut.copy-id"]);
    expect(ids(shortcutEntries({ ...row, yours: false }, ops))).toEqual(["shortcut.change", "|", "shortcut.copy-id"]);
    expect(ids(shortcutEntries({ ...row, locked: true }, ops))).toEqual(["shortcut.copy-id"]);
    action(shortcutEntries(row, ops), "shortcut.change").run();
    expect(ops.change).toHaveBeenCalled();
  });

  it("a setting row: Reset to default only when overridden | Copy key", () => {
    expect(ids(settingEntries({ key: "tabSize", overridden: true, disabled: false }, noop))).toEqual(["setting.reset", "|", "setting.copy-key"]);
    expect(ids(settingEntries({ key: "tabSize", overridden: false, disabled: false }, noop))).toEqual(["setting.copy-key"]);
    expect(action(settingEntries({ key: "tabSize", overridden: true, disabled: true }, noop), "setting.reset").disabled).toBe(true);
  });

  it("a secret setting: Unlock… while locked; Set… or Replace…, Clear; nothing of its own while edited", () => {
    const ops = { unlock: noop, open: noop, clear: noop };
    const base = { reference: "secret:git/token", locked: false, isSet: true, busy: false, known: true, editing: false };
    expect(ids(secretSettingEntries({ ...base, locked: true }, ops))).toEqual(["secret.unlock", "|", "secret.copy-ref"]);
    expect(ids(secretSettingEntries(base, ops))).toEqual(["secret.replace", "secret.clear", "|", "secret.copy-ref"]);
    expect(action(secretSettingEntries(base, ops), "secret.clear").danger).toBe(true);
    expect(ids(secretSettingEntries({ ...base, isSet: false }, ops))).toEqual(["secret.set", "|", "secret.copy-ref"]);
    expect(action(secretSettingEntries({ ...base, isSet: false, known: false }, ops), "secret.set").disabled).toBe(true);
    expect(ids(secretSettingEntries({ ...base, editing: true }, ops))).toEqual(["secret.copy-ref"]);
  });

  it("a secret setting that offers Show: Show before Replace…, Hide while shown, neither unset or locked", () => {
    const ops = { unlock: noop, open: noop, clear: noop, show: vi.fn(), hide: vi.fn() };
    const base = { reference: "secret:keeper/githubToken", locked: false, isSet: true, busy: false, known: true, editing: false, shown: false };
    expect(ids(secretSettingEntries(base, ops))).toEqual(["secret.show", "secret.replace", "secret.clear", "|", "secret.copy-ref"]);
    expect(ids(secretSettingEntries({ ...base, shown: true }, ops))).toEqual(["secret.hide", "secret.replace", "secret.clear", "|", "secret.copy-ref"]);
    expect(action(secretSettingEntries({ ...base, busy: true }, ops), "secret.show").disabled).toBe(true);
    expect(ids(secretSettingEntries({ ...base, isSet: false }, ops))).toEqual(["secret.set", "|", "secret.copy-ref"]);
    expect(ids(secretSettingEntries({ ...base, locked: true }, ops))).toEqual(["secret.unlock", "|", "secret.copy-ref"]);
    action(secretSettingEntries(base, ops), "secret.show").run();
    expect(ops.show).toHaveBeenCalled();
  });

  it("the store card: Unlock… or Lock now, as its button; none in other states", () => {
    const ops = { unlock: noop, lock: noop };
    expect(ids(storeEntries("locked", false, ops))).toEqual(["store.unlock"]);
    expect(ids(storeEntries("open", false, ops))).toEqual(["store.lock"]);
    expect(ids(storeEntries("novault-open", true, ops))).toEqual(["store.lock"]);
    expect(action(storeEntries("novault-open", true, ops), "store.lock").disabled).toBe(true);
    expect(storeEntries("not-created", false, ops)).toEqual([]);
  });

  it("a kept secret: Open its plugin's settings | Copy reference", () => {
    const entries = keptSecretEntries({ reference: "secret:git/token", pluginName: "Git" }, noop);
    expect(ids(entries)).toEqual(["secret.open-settings", "|", "secret.copy-ref"]);
    expect(action(entries, "secret.open-settings").label).toBe("Open Git's settings");
  });

  it("a Marketplace card, as its buttons", () => {
    const ops = { open: noop, page: noop, settings: noop, reload: noop, change: noop };
    const card = { id: "git", added: true, refused: false, hasTab: true, removeBlocked: false, reloading: false, workspaceName: "Papote" };
    expect(ids(pluginCardEntries(card, ops))).toEqual([
      "plugin.open", "plugin.page", "|", "plugin.settings", "plugin.reload", "|", "plugin.remove", "|", "plugin.copy-id",
    ]);
    expect(ids(pluginCardEntries({ ...card, added: false }, ops))).toEqual(["plugin.page", "|", "plugin.add", "|", "plugin.copy-id"]);
    expect(action(pluginCardEntries({ ...card, added: false }, ops), "plugin.add").label).toBe("Add to Papote…");
    expect(ids(pluginCardEntries({ ...card, refused: true }, ops))).toEqual(["plugin.page", "|", "plugin.copy-id"]);
    expect(action(pluginCardEntries({ ...card, removeBlocked: true }, ops), "plugin.remove").disabled).toBe(true);
    expect(action(pluginCardEntries({ ...card, reloading: true }, ops), "plugin.reload").disabled).toBe(true);
  });
});

describe("file dialog", () => {
  const ops = () => ({ open: vi.fn(), go: vi.fn(), setHidden: vi.fn() });
  const facts = (f: Partial<FileMenuFacts>): FileMenuFacts => ({ open: null, typed: null, path: "C:/src", hidden: false, ...f });

  it("an entry: Open | Copy path | Show hidden files", () => {
    expect(ids(fileDialogEntries(facts({ open: { disabled: false } }), ops()))).toEqual(["file-dialog.open", "|", "file-dialog.copy-path", "|", "file-dialog.hidden"]);
  });
  it("the path field: Go to this path, greyed while empty", () => {
    const o = ops();
    const entries = fileDialogEntries(facts({ typed: "  ", path: "" }), o);
    expect(ids(entries)).toEqual(["file-dialog.go", "|", "file-dialog.hidden"]);
    expect(action(entries, "file-dialog.go").disabled).toBe(true);
  });
  it("Show hidden files is checked as it stands and turns it the other way", () => {
    const o = ops();
    const item = action(fileDialogEntries(facts({ hidden: true }), o), "file-dialog.hidden");
    expect(item.checked).toBe(true);
    item.run();
    expect(o.setHidden).toHaveBeenCalledWith(false);
  });
  it("no Copy path at the top, which has none", () => {
    expect(ids(fileDialogEntries(facts({ path: "" }), ops()))).toEqual(["file-dialog.hidden"]);
  });
});

describe("pane head", () => {
  it("a right pane: Collapse, Close pane; a tab's pane: Close pane", () => {
    expect(paneHeadItems({ collapse: noop, close: noop }).map((i) => i.id)).toEqual(["pane-collapse", "pane-close"]);
    expect(paneHeadItems({ collapse: null, close: noop }).map((i) => i.id)).toEqual(["pane-close"]);
  });
});
