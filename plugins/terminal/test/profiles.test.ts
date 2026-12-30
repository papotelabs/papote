// The Terminal tab's custom profiles (step 19b): the + menu lists them after the detected ones and
// starts them, Custom profiles… opens their dialog, whose list edits and removes them and whose
// editor checks the core's limits before saving.

import { describe, expect, it } from "vitest";
import type { Node } from "./fakeShell.ts";
import { backend, handlerCalls, shell, start, tabs, type Row } from "./rig.ts";

const BOX: Row = { id: "custom:box", name: "build-box", program: "ssh", args: ["marc@build-box.lan"], cwd: "C:\\work\\papote", env: { TERM: "xterm" }, icon: "server" };

const menuItems = (): Node[] => {
  const menu = shell.one("ui-menu");
  return menu.children.map((id) => shell.nodes.get(id) as Node).filter((n) => n.tag === "ui-menu-item");
};
const item = (label: string): Node => menuItems().find((i) => i.props.label === label) as Node;
/** The profile editor (a `ui-form-dialog`) when it is open, else the list (a `ui-dialog`). */
const editorDialog = (): Node | undefined => shell.all("ui-form-dialog").find((d) => d.props.title === "Custom profile");
const dialog = (): Node => editorDialog() ?? shell.one("ui-dialog", { title: "Custom profiles" });
/** Save and Cancel are the form dialog's own: its `submit` and `close` events. */
const submit = async () => { shell.event(editorDialog() as Node, "submit"); await shell.settle(); };
const cancel = async () => { shell.event(editorDialog() as Node, "close"); await shell.settle(); };
/** Presses the newest button reading `text`: the dialog's, drawn after the close question's. */
const press = async (tag: string, text: string) => {
  shell.event(shell.all(tag).filter((b) => shell.textOf(b) === text).at(-1) as Node, "press");
  await shell.settle();
};
const field = (label: string): Node => shell.find("ui-text-field", (n) => n.props.label === label);
const type = (label: string, value: string) => { shell.event(field(label), "input", { value, seq: 1 }); };
const openDialog = async () => {
  shell.event(item("Custom profiles…"), "select");
  await shell.settle();
};

describe("the + menu with custom profiles", () => {
  it("lists them after the detected ones, then Custom profiles…, and starts one by its id", async () => {
    await start({}, (b) => { b.custom = [BOX]; });
    expect(menuItems().map((i) => [i.props.label, i.props.icon])).toEqual([
      ["PowerShell 7 (default)", "square-terminal"], ["Windows PowerShell", "terminal"], ["Command Prompt", "terminal"],
      ["build-box", "server"], ["Custom profiles…", "settings"],
    ]);
    shell.event(item("build-box"), "select");
    await shell.settle();
    expect(handlerCalls("create").at(-1)?.args).toEqual({ profile: "custom:box" });
    expect(tabs().map((t) => [t.props.label, t.props.icon])).toEqual([["build-box", "server"]]);
  });

  it("says why when the profile was removed meanwhile", async () => {
    await start({}, (b) => { b.custom = [BOX]; });
    shell.handlers.create = () => { throw new Error("create: its custom profile (custom:box) was removed: add it again from Custom profiles…"); };
    shell.event(item("build-box"), "select");
    await shell.settle();
    expect(shell.text()).toContain("The terminal could not be started: create: its custom profile (custom:box) was removed");
  });

  it("New and the empty state never start a custom profile", async () => {
    await start({}, (b) => {
      b.custom = [BOX];
      b.profiles = [];
    });
    expect(shell.one("ui-empty").props.text).toBe("No shell was found on this computer.");
    expect(shell.all("ui-button").filter((b) => shell.textOf(b) === "New terminal")).toHaveLength(0);
  });
});

describe("the custom profiles dialog", () => {
  it("lists each profile with its command line and folder, Edit and Remove", async () => {
    await start({}, (b) => { b.custom = [BOX, { ...BOX, id: "custom:plain", name: "plain", program: "cmd", args: [], cwd: null }]; });
    await openDialog();
    expect(shell.one("ui-menu").props.open).toBe(false);
    const text = shell.textOf(dialog());
    expect(text).toContain("build-box");
    expect(text).toContain("ssh marc@build-box.lan · in C:\\work\\papote");
    expect(text).toContain("cmd");
    expect(shell.all("ui-button", { label: "Edit build-box" })).toHaveLength(1);
    expect(shell.all("ui-button", { label: "Remove plain" })).toHaveLength(1);

    shell.event(shell.one("ui-button", { label: "Remove plain" }), "press");
    await shell.settle();
    expect(handlerCalls("remove_profile").at(-1)?.args).toEqual({ id: "custom:plain" });
    expect(shell.textOf(dialog())).not.toContain("plain");
    expect(menuItems().map((i) => i.props.label)).not.toContain("plain");

    // No hand-made Done button: the dialog closes on its own close.
    expect(shell.all("ui-button").filter((b) => shell.textOf(b) === "Done")).toHaveLength(0);
    shell.event(dialog(), "close");
    await shell.settle();
    expect(shell.all("ui-dialog").filter((d) => d.props.title === "Custom profiles")).toHaveLength(0);
  });

  it("says there is none yet", async () => {
    await start();
    await openDialog();
    expect(shell.textOf(dialog())).toContain("No custom profile yet.");
  });

  it("adds a profile through the editor, checked before it is saved", async () => {
    await start();
    await openDialog();
    await press("ui-button", "Add a custom profile");
    expect(dialog().props.title).toBe("Custom profile");
    expect(field("Name").props).toMatchObject({ value: "", maxLength: 60, autoFocus: true });
    expect(shell.find("ui-icon-picker").props.value).toBe("terminal");
    expect(shell.find("ui-path-field").props).toMatchObject({ mode: "folder", value: "" });

    // Nothing typed: the name is asked for on its field, and nothing is saved.
    await submit();
    expect(field("Name").props.error).toBe("Name: give one, at most 60 characters.");
    // Every wrong field says so on this first Save.
    expect(field("Program").props.error).toBe("Program: give a program's name or its full path.");
    expect(handlerCalls("save_profile")).toHaveLength(0);

    type("Name", "build-box");
    type("Program", "ssh");
    type("Arguments", "-p 22 \"marc@build box\"");
    shell.event(shell.find("ui-path-field"), "change", { path: "C:\\work" });
    shell.event(shell.find("ui-kv-editor"), "change", { entries: [{ name: "PAPOTE_X", value: "1" }] });
    await submit();
    expect(shell.find("ui-kv-editor").props.error).toBe("Row 1: names starting with PAPOTE_ are Papote's.");
    expect(field("Name").props.error ?? null).toBeNull();
    expect(handlerCalls("save_profile")).toHaveLength(0);

    shell.event(shell.find("ui-kv-editor"), "change", { entries: [{ name: "TERM", value: "xterm" }] });
    shell.event(shell.find("ui-icon-picker"), "change", { value: "cloud" });
    await submit();
    expect(handlerCalls("save_profile").at(-1)?.args).toEqual({
      profile: { name: "build-box", program: "ssh", args: ["-p", "22", "marc@build box"], cwd: "C:\\work", env: { TERM: "xterm" }, icon: "cloud" },
    });
    // Back to the list, and the + menu reads the profiles again.
    expect(dialog().props.title).toBe("Custom profiles");
    expect(menuItems().map((i) => i.props.label)).toContain("build-box");
    expect(shell.refused).toEqual([]);
  });

  it("edits a profile in place, keeping its id, and shows the backend's refusal", async () => {
    await start({}, (b) => { b.custom = [BOX]; });
    await openDialog();
    shell.event(shell.one("ui-button", { label: "Edit build-box" }), "press");
    await shell.settle();
    expect([field("Name"), field("Program"), field("Arguments"), shell.find("ui-path-field")].map((f) => f.props.value)).toEqual(["build-box", "ssh", "marc@build-box.lan", "C:\\work\\papote"]);
    expect(shell.find("ui-kv-editor").props.entries).toEqual([{ name: "TERM", value: "xterm" }]);

    backend.refuseSave = "save_profile: the custom profiles could not be saved: disk full";
    type("Name", "box");
    await submit();
    // The dialog's own error line, and its busy state is off again so Save can be pressed once more.
    expect(dialog().props.error).toBe("The profile could not be saved: save_profile: the custom profiles could not be saved: disk full");
    expect(dialog().props.busy).toBe(false);

    backend.refuseSave = null;
    await submit();
    expect((handlerCalls("save_profile").at(-1)?.args.profile as Row).id).toBe("custom:box");
    expect(menuItems().map((i) => i.props.label)).toContain("box");

    // Cancel goes back to the list without saving.
    shell.event(shell.one("ui-button", { label: "Edit box" }), "press");
    await shell.settle();
    const saves = handlerCalls("save_profile").length;
    await cancel();
    expect(dialog().props.title).toBe("Custom profiles");
    expect(handlerCalls("save_profile")).toHaveLength(saves);
    expect(shell.refused).toEqual([]);
  });
});
