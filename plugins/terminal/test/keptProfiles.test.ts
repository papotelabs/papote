// What the custom profiles dialog (views/profiles.ts) keeps of itself: the list open, or the editor
// with what was typed, back after the view is stopped (a tab switch) and started again; gone once
// closed, saved or cancelled; never an environment value; never saved by itself.

import { describe, expect, it, vi } from "vitest";
import { draftFromKept, keptDraftOf, readKeptDialog } from "../views/custom.ts";
import type { Node } from "./fakeShell.ts";
import { handlerCalls, shell, start, type Row } from "./rig.ts";

const BOX: Row = { id: "custom:box", name: "build-box", program: "ssh", args: ["marc@build-box.lan"], cwd: "C:\\work\\papote", env: { TERM: "xterm" }, icon: "server" };
/** A value that stands for a secret typed in an environment row: it must never reach the store. */
const VALUE = ["not", "kept", "value"].join("-");

const editor = (): Node | undefined => shell.all("ui-form-dialog").find((d) => d.props.title === "Custom profile");
const field = (label: string): Node => shell.find("ui-text-field", (n) => n.props.label === label);
const type = (label: string, value: string) => { shell.event(field(label), "input", { value, seq: 1 }); };
const openDialog = async () => {
  shell.event(shell.all("ui-menu-item").find((i) => i.props.label === "Custom profiles…") as Node, "select");
  await shell.settle();
};
const press = async (text: string) => {
  shell.event(shell.all("ui-button").filter((b) => shell.textOf(b) === text).at(-1) as Node, "press");
  await shell.settle();
};

/** Stops the view as the shell does on a tab switch (it writes what waits), and answers its store. */
async function leave(): Promise<Map<string, unknown>> {
  shell.post({ t: "dispose" });
  await shell.settle();
  return new Map(shell.kept);
}

describe("the custom profiles dialog, kept", () => {
  it("comes back as an editor with what was typed, an environment row by its name and never its value", async () => {
    await start();
    await openDialog();
    await press("Add a custom profile");
    type("Name", "box two");
    type("Program", "ssh");
    shell.event(shell.one("ui-kv-editor"), "change", { entries: [{ name: "API_TOKEN", value: VALUE }] });
    const kept = await leave();
    expect(JSON.stringify([...kept])).not.toContain(VALUE);
    await start({}, () => {}, kept);
    expect(editor()).toBeDefined();
    expect(field("Name").props.value).toBe("box two");
    expect(field("Program").props.value).toBe("ssh");
    expect(shell.one("ui-kv-editor").props.entries).toEqual([{ name: "API_TOKEN", value: "" }]);
    expect(handlerCalls("save_profile")).toEqual([]);
    expect(handlerCalls("create")).toEqual([]);
  });

  it("brings an edited profile back with its saved values for the rows it had, and falls back to the list when it was removed", async () => {
    await start({}, (b) => { b.custom = [BOX]; });
    await openDialog();
    await press("Edit");
    type("Arguments", "-v marc@build-box.lan");
    const kept = await leave();
    await start({}, (b) => { b.custom = [BOX]; }, kept);
    expect(field("Arguments").props.value).toBe("-v marc@build-box.lan");
    expect(shell.one("ui-kv-editor").props.entries).toEqual([{ name: "TERM", value: "xterm" }]);
    await start({}, () => {}, kept);
    expect(editor()).toBeUndefined();
    expect(shell.one("ui-dialog", { title: "Custom profiles" }).props.open).toBe(true);
  });

  it("is gone once closed, and back on the list once saved or cancelled", async () => {
    await start();
    await openDialog();
    await press("Add a custom profile");
    type("Name", "x");
    type("Program", "cmd");
    shell.event(editor() as Node, "submit");
    await shell.settle();
    // The dialog is kept as typed text is: written 300 ms after its last change.
    await vi.waitFor(() => { expect(readKeptDialog(shell.kept.get("profiles.dialog"))).toEqual({ view: "list" }); });
    shell.event(shell.one("ui-dialog", { title: "Custom profiles" }), "close");
    await shell.settle();
    expect(shell.kept.has("profiles.dialog")).toBe(false);
  });

  it("reads only a dialog shaped as kept", () => {
    const draft = keptDraftOf({ name: "n", program: "p", args: "", cwd: "", env: [{ name: "A", value: VALUE }], icon: "terminal" });
    expect(JSON.stringify(draft)).not.toContain(VALUE);
    expect(readKeptDialog({ view: "editor", id: "", draft })).toEqual({ view: "editor", id: "", draft });
    expect(readKeptDialog({ view: "editor", id: "other:x", draft })).toBeUndefined();
    expect(readKeptDialog({ view: "editor", id: "", draft: { ...draft, envNames: [5] } })).toBeUndefined();
    expect(readKeptDialog({ view: "nope" })).toBeUndefined();
    expect(readKeptDialog(null)).toBeUndefined();
    expect(draftFromKept(draft, null).env).toEqual([{ name: "A", value: "" }]);
  });
});
