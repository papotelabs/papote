// The Terminal tab against a stand-in shell and a fake backend: the strip, the + menu, the screen,
// the address, close with confirmation, and `?new=1`.

import { describe, expect, it } from "vitest";
import type { Node } from "./fakeShell.ts";
import { backend, handlerCalls, pressText, shell, start, tabs, terminal, type Row } from "./rig.ts";

describe("the strip and the screen", () => {
  it("shows every session, the first on screen with the settings' look, and puts it in the address", async () => {
    await start({}, (b) => {
      b.add("pwsh");
      b.add("cmd", { name: "dev server" });
    });
    expect(tabs().map((t) => [t.props.label, t.props.icon, t.props.current, t.props.closable])).toEqual([
      ["PowerShell 7", "square-terminal", true, true],
      ["dev server", "terminal", false, true],
    ]);
    expect(terminal().props).toMatchObject({ session: "t_1", label: "Terminal: PowerShell 7", autoFocus: true, fontSize: 15, cursorStyle: "bar", scrollback: 2000 });
    expect(shell.navigations).toEqual([{ query: { session: "t_1" }, replace: true }]);
  });

  it("shows the session the address names, and follows the address", async () => {
    await start({ session: "t_2" }, (b) => {
      b.add("pwsh");
      b.add("cmd");
    });
    expect(terminal().props.session).toBe("t_2");
    expect(shell.navigations).toEqual([]);
    shell.go({ session: "t_1" });
    await shell.settle();
    expect(terminal().props.session).toBe("t_1");
    expect(tabs().map((t) => t.props.current)).toEqual([true, false]);
  });

  it("switches on a tab's select and pushes the address", async () => {
    await start({}, (b) => {
      b.add("pwsh");
      b.add("cmd");
    });
    shell.event(shell.find("ui-tabs"), "select", { key: "t_2" });
    await shell.settle();
    expect(terminal().props).toMatchObject({ session: "t_2", label: "Terminal: Command Prompt" });
    expect(shell.navigations.at(-1)).toEqual({ query: { session: "t_2" }, replace: false });
  });

  it("marks an ended session with its exit code and lists again when the shown one exits", async () => {
    await start({}, (b) => {
      b.add("pwsh");
      b.add("cmd", { state: "ended", exitCode: 3221225786 });
    });
    expect(tabs()[1]?.props.label).toBe("Command Prompt · exit 3221225786");
    const listed = handlerCalls("list_sessions").length;
    (backend.sessions[0] as Row).state = "ended";
    shell.event(terminal(), "exit", { code: null });
    await shell.settle();
    expect(handlerCalls("list_sessions").length).toBeGreaterThan(listed);
    expect(tabs()[0]?.props.label).toBe("PowerShell 7 · ended");
  });

  it("shows an empty state with New for the default profile when there is no session", async () => {
    await start();
    const empty = shell.one("ui-empty");
    expect(empty.props.text).toContain("PowerShell 7");
    await pressText("ui-button", "New terminal");
    expect(handlerCalls("create")).toEqual([{ handler: "create", args: { profile: "pwsh" } }]);
    expect(terminal().props.session).toBe("t_1");
    expect(shell.all("ui-empty")).toEqual([]);
  });

  it("asks the terminal for the focus once, when it first attached", async () => {
    await start({}, (b) => b.add("pwsh"));
    const focus = () => (shell.messages as { t?: string; name?: string }[]).filter((m) => m.t === "command" && m.name === "focus");
    expect(focus()).toEqual([]);
    shell.event(terminal(), "ready", { stream: "s", holder: true, cols: 80, rows: 24, seq: 0 });
    await shell.settle();
    expect(focus()).toEqual([expect.objectContaining({ node: terminal().id })]);
    // A later attach (back from hidden) leaves the focus where the person put it.
    shell.event(terminal(), "ready", { stream: "s", holder: true, cols: 80, rows: 24, seq: 9 });
    await shell.settle();
    expect(focus()).toHaveLength(1);
  });

  it("takes a new look from the settings' event", async () => {
    await start({}, (b) => b.add("pwsh"));
    shell.viewEvent("look", { fontSize: 20, bell: "off", cursorStyle: "wavy" });
    await shell.settle();
    expect(terminal().props).toMatchObject({ fontSize: 20, bell: "off" });
    expect(terminal().props.cursorStyle ?? null).toBeNull();
    expect(terminal().props.scrollback ?? null).toBeNull();
  });
});

describe("the + menu", () => {
  it("lists the default profile first, then the others, and starts the one chosen", async () => {
    await start({}, (b) => b.add("pwsh"));
    shell.event(shell.one("ui-icon-button", { icon: "plus" }), "press");
    await shell.settle();
    const menu = shell.one("ui-menu");
    expect(menu.props.open).toBe(true);
    expect(menu.props.anchor).toBe(shell.one("ui-icon-button", { icon: "plus" }).id);
    const items = shell.all("ui-menu-item").filter((i) => menu.children.includes(i.id));
    expect(items.map((i) => i.props.label)).toEqual(["PowerShell 7 (default)", "Windows PowerShell", "Command Prompt", "Custom profiles…"]);
    shell.event(items[2] as Node, "select");
    await shell.settle();
    expect(handlerCalls("create").at(-1)?.args).toEqual({ profile: "cmd" });
    expect(shell.one("ui-menu").props.open).toBe(false);
    expect(terminal().props.session).toBe("t_2");
    expect(shell.navigations.at(-1)).toEqual({ query: { session: "t_2" }, replace: false });
    expect(tabs().map((t) => t.props.current)).toEqual([false, true]);
  });

  it("says why when the shell cannot start", async () => {
    await start();
    shell.handlers.create = () => {
      throw new Error("the limit of 16 sessions is reached");
    };
    await pressText("ui-button", "New terminal");
    expect(shell.text()).toContain("The terminal could not be started: the limit of 16 sessions is reached");
  });
});

describe("close", () => {
  it("closes an idle session at once and shows its neighbour", async () => {
    await start({}, (b) => {
      b.add("pwsh");
      b.add("cmd");
      b.add("powershell");
    });
    shell.event(shell.find("ui-tabs"), "select", { key: "t_2" });
    await shell.settle();
    shell.event(shell.find("ui-tabs"), "close", { key: "t_2" });
    await shell.settle();
    expect(handlerCalls("close")).toEqual([{ handler: "close", args: { session: "t_2" } }]);
    expect(tabs().map((t) => t.props.label)).toEqual(["PowerShell 7", "Windows PowerShell"]);
    expect(terminal().props.session).toBe("t_3");
    expect(shell.query).toEqual({ session: "t_3" });
  });

  it("asks first while a program runs, and closes only on confirmation", async () => {
    await start({}, (b) => {
      b.add("cmd", { name: "pinger" });
    });
    (backend.sessions[0] as Row).busy = true;
    shell.event(shell.find("ui-tabs"), "close", { key: "t_1" });
    await shell.settle();
    const dialog = shell.one("ui-confirm");
    expect(dialog.props).toMatchObject({ open: true, title: "Close pinger?", confirmLabel: "Close and stop it", cancelLabel: "Cancel" });
    expect(shell.textOf(dialog)).toContain("A process is still running in pinger. Close and stop it?");
    expect(handlerCalls("close")).toEqual([]);

    shell.event(dialog, "close", { reason: "button" });
    await shell.settle();
    expect(shell.one("ui-confirm").props.open).toBe(false);
    expect(handlerCalls("close")).toEqual([]);

    shell.event(shell.find("ui-tabs"), "close", { key: "t_1" });
    await shell.settle();
    shell.event(shell.one("ui-confirm"), "confirm", null);
    await shell.settle();
    expect(handlerCalls("close")).toEqual([{ handler: "close", args: { session: "t_1" } }]);
    expect(shell.one("ui-empty").props.title).toBe("No terminal open");
    expect(shell.query).toEqual({});
  });

  it("asks before closing a running session when the listing made for the close failed", async () => {
    await start({}, (b) => {
      b.add("cmd", { name: "server" });
      b.add("pwsh", { state: "ended", exitCode: 0 });
    });
    // The program started after the last listing, and the core cannot be asked now.
    (backend.sessions[0] as Row).busy = true;
    const answers = backend.handlers();
    let down = true;
    shell.handlers.list_sessions = () => {
      if (down) throw new Error("terminal.list_sessions: timed out");
      return answers.list_sessions();
    };
    shell.event(shell.find("ui-tabs"), "close", { key: "t_1" });
    await shell.settle();
    expect(handlerCalls("close")).toEqual([]);
    const dialog = shell.one("ui-confirm");
    expect(dialog.props).toMatchObject({ open: true, title: "Close server?" });
    expect(shell.textOf(dialog)).toContain("Could not check whether a process is still running in server. Close it anyway?");
    shell.event(dialog, "close", { reason: "button" });
    await shell.settle();

    // An ended session has nothing to stop: it closes without a question, checked or not.
    shell.event(shell.find("ui-tabs"), "close", { key: "t_2" });
    await shell.settle();
    expect(shell.one("ui-confirm").props.open).toBe(false);
    expect(handlerCalls("close")).toEqual([{ handler: "close", args: { session: "t_2" } }]);

    // Once the core answers again, an idle prompt closes at once.
    down = false;
    (backend.sessions[0] as Row).busy = false;
    shell.event(shell.find("ui-tabs"), "close", { key: "t_1" });
    await shell.settle();
    expect(handlerCalls("close").map((c) => c.args)).toEqual([{ session: "t_2" }, { session: "t_1" }]);
  });

  it("names the program when the core gives it, and says an agent opened the session", async () => {
    await start({}, (b) => {
      b.add("cmd", { busy: true, programs: ["PING.EXE"], owner: { kind: "agent", conversation: "c_1" } });
    });
    shell.event(shell.find("ui-tabs"), "close", { key: "t_1" });
    await shell.settle();
    const text = shell.textOf(shell.one("ui-confirm"));
    expect(text).toContain("A process is still running in Command Prompt: PING.EXE. Close and stop it?");
    expect(text).toContain("An agent opened this session.");
  });
});

describe("?new=<token>", () => {
  it("starts a session of the default profile and replaces the token with its id", async () => {
    await start({ new: "n1" }, (b) => b.add("cmd"));
    expect(handlerCalls("create")).toEqual([{ handler: "create", args: { profile: "pwsh" } }]);
    expect(shell.navigations).toEqual([{ query: { session: "t_2" }, replace: true }]);
    expect(terminal().props.session).toBe("t_2");
    // The address now names the session: nothing more is started.
    shell.go(shell.query);
    await shell.settle();
    expect(handlerCalls("create")).toHaveLength(1);
  });

  it("starts another when the command runs again while the tab is open", async () => {
    await start({}, (b) => b.add("cmd"));
    shell.go({ new: "n1" });
    await shell.settle();
    expect(handlerCalls("create")).toHaveLength(1);
    expect(shell.query).toEqual({ session: "t_2" });
  });

  it("starts nothing for a link's new=1, or a token used already, and drops it from the address", async () => {
    await start({ new: "1" }, (b) => b.add("cmd"));
    expect(handlerCalls("create")).toEqual([]);
    expect(shell.query).toEqual({ session: "t_1" });
    shell.go({ new: "n1" });
    await shell.settle();
    shell.go({ new: "n1" });
    await shell.settle();
    expect(handlerCalls("create")).toHaveLength(1);
    expect(shell.query).toEqual({ session: "t_2" });
  });
});
