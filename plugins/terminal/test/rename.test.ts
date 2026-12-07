// The strip tab's menu and the inline rename of a session (step 18, part 1), against a stand-in
// shell and a fake backend: the menu place on each tab, its items relayed as the `action` view
// event, and the tab's `editing` field: double-click, F2 and Rename start it; `rename` and
// `renamecancel` end it; the 60-character limit, Reset name and errors.

import { describe, expect, it } from "vitest";
import type { Node } from "./fakeShell.ts";
import { LIVE, TOO_LONG, backend, handlerCalls, shell, start, tabs } from "./rig.ts";

const strip = () => shell.find("ui-tabs");
const dialogs = () => [...shell.walk()].filter((n) => n.tag === "ui-dialog" || n.tag === "ui-confirm");
const labels = () => tabs().map((t) => t.props.label);
const tabOf = (key: string): Node => tabs().find((t) => t.props.key === key) as Node;
const editing = () => tabs().filter((t) => t.props.editing === true).map((t) => t.props.key);

async function twoSessions(): Promise<void> {
  await start({}, (b) => {
    b.add("pwsh");
    b.add("cmd", { name: "dev server" });
  });
}

async function menu(action: string, session: string): Promise<void> {
  shell.viewEvent("action", { action, session });
  await shell.settle();
}

async function fire(event: string, data: Record<string, unknown>): Promise<void> {
  shell.event(strip(), event, data);
  await shell.settle();
}

const f2 = (key: string) => fire("key", { name: "F2", mods: { ctrl: false, shift: false, alt: false, meta: false }, key });

describe("the tab menu", () => {
  it("names the place terminal.tab with the session, and named only on a session with a name", async () => {
    await twoSessions();
    expect(tabs().map((t) => [t.props.menu, t.props.menuContext])).toEqual([
      ["terminal.tab", { session: "t_1", first: true, last: false, ...LIVE }],
      ["terminal.tab", { session: "t_2", first: false, last: true, ...LIVE, named: "1" }],
    ]);
  });

  it("starts the rename of the session its Rename names", async () => {
    await twoSessions();
    await menu("rename", "t_2");
    expect(editing()).toEqual(["t_2"]);
    expect(tabOf("t_2").props).toMatchObject({ label: "dev server", maxLength: 60, editing: true });
  });

  it("closes the session its Close names, asking first when busy", async () => {
    await twoSessions();
    await menu("close", "t_1");
    expect(handlerCalls("close")).toEqual([{ handler: "close", args: { session: "t_1" } }]);
    expect(labels()).toEqual(["dev server"]);
    (backend.sessions[0] as Record<string, unknown>).busy = true;
    await menu("close", "t_2");
    expect(shell.one("ui-confirm", { title: "Close dev server?" }).props.open).toBe(true);
    expect(handlerCalls("close")).toHaveLength(1);
  });

  it("ignores an unknown action or a session it does not know", async () => {
    await twoSessions();
    await menu("duplicate", "t_1");
    await menu("rename", "t_9");
    shell.viewEvent("action", "rename");
    await shell.settle();
    expect(editing()).toEqual([]);
    expect(dialogs().filter((d) => d.props.open === true)).toEqual([]);
    expect(shell.refused).toEqual([]);
  });
});

describe("rename in the tab", () => {
  it("starts on F2 on the focused tab, and saves on rename", async () => {
    await twoSessions();
    expect(strip().props.keys).toEqual(["F2"]);
    await f2("t_1");
    expect(tabOf("t_1").props).toMatchObject({ label: "PowerShell 7", maxLength: 60, editing: true });
    await fire("rename", { key: "t_1", value: "build" });
    expect(handlerCalls("rename")).toEqual([{ handler: "rename", args: { session: "t_1", name: "build" } }]);
    expect(labels()).toEqual(["build", "dev server"]);
    expect(editing()).toEqual([]);
    expect(shell.refused).toEqual([]);
  });

  it("starts on a double-click (activate)", async () => {
    await twoSessions();
    await fire("activate", { key: "t_2" });
    expect(editing()).toEqual(["t_2"]);
  });

  it("does nothing on F2 with the focus on no tab", async () => {
    await twoSessions();
    await fire("key", { name: "F2", mods: { ctrl: false, shift: false, alt: false, meta: false } });
    expect(editing()).toEqual([]);
  });

  it("keeps the name on renamecancel and shows the tab's label again", async () => {
    await twoSessions();
    await menu("rename", "t_2");
    await fire("renamecancel", { key: "t_2" });
    expect(editing()).toEqual([]);
    expect(handlerCalls("rename")).toEqual([]);
    expect(labels()).toEqual(["PowerShell 7", "dev server"]);
  });

  it("leaves an ended session's label with its exit code once the rename is over", async () => {
    await start({}, (b) => { b.add("pwsh", { state: "ended", exitCode: 3 }); });
    expect(labels()).toEqual(["PowerShell 7 · exit 3"]);
    await f2("t_1");
    expect(tabOf("t_1").props.label).toBe("PowerShell 7");
    await fire("renamecancel", { key: "t_1" });
    expect(labels()).toEqual(["PowerShell 7 · exit 3"]);
  });

  it("holds the tab's label while editing when the listing is read again", async () => {
    await twoSessions();
    await menu("rename", "t_1");
    (backend.sessions[0] as Record<string, unknown>).name = "agent's build";
    shell.shown(false);
    shell.shown(true);
    await shell.settle();
    expect(tabOf("t_1").props).toMatchObject({ label: "PowerShell 7", editing: true });
    await fire("renamecancel", { key: "t_1" });
    expect(labels()).toEqual(["agent's build", "dev server"]);
  });

  it("asks nothing of the core when the name does not change", async () => {
    await twoSessions();
    await menu("rename", "t_1");
    await fire("rename", { key: "t_1", value: "PowerShell 7" });
    await menu("rename", "t_2");
    await fire("rename", { key: "t_2", value: "dev server" });
    expect(handlerCalls("rename")).toEqual([]);
    expect(editing()).toEqual([]);
    expect(labels()).toEqual(["PowerShell 7", "dev server"]);
  });

  it("shows the core's refusal in the error line and keeps the name", async () => {
    await twoSessions();
    backend.refuseRename = "terminal.rename: an agent's session the person took over";
    await menu("rename", "t_2");
    await fire("rename", { key: "t_2", value: "mine" });
    expect(shell.text()).toContain("dev server could not be renamed: terminal.rename: an agent's session the person took over");
    expect(labels()).toEqual(["PowerShell 7", "dev server"]);
    expect(editing()).toEqual([]);
  });

  it("shows the core's too-long refusal (the field stops at 60, the core's limit stays)", async () => {
    await twoSessions();
    await menu("rename", "t_1");
    await fire("rename", { key: "t_1", value: "x".repeat(61) });
    // The view cuts to 60 characters, as the field would have.
    expect(handlerCalls("rename")[0]?.args).toEqual({ session: "t_1", name: "x".repeat(60) });
    expect(shell.text()).not.toContain(TOO_LONG);
  });

  it("gives the automatic name back with Reset name, offered on a named session", async () => {
    await twoSessions();
    await menu("reset", "t_2");
    expect(handlerCalls("rename")).toEqual([{ handler: "rename", args: { session: "t_2", name: null } }]);
    expect(labels()).toEqual(["PowerShell 7", "Command Prompt"]);
    expect(tabOf("t_2").props.menuContext).toEqual({ session: "t_2", first: false, last: true, ...LIVE });
    await menu("reset", "t_2");
    expect(handlerCalls("rename")).toHaveLength(1);
  });

  it("shows an agent's rename at the next listing", async () => {
    await twoSessions();
    (backend.sessions[0] as Record<string, unknown>).name = "agent's build";
    shell.shown(false);
    shell.shown(true);
    await shell.settle();
    expect(labels()).toEqual(["agent's build", "dev server"]);
    expect(tabOf("t_1").props.menuContext).toEqual({ session: "t_1", first: true, last: false, ...LIVE, named: "1" });
  });
});
