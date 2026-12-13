// The tabs a server restart ended (step 18 part 3a), against a stand-in shell and a fake backend:
// tabs the layout keeps and the core no longer has start again by themselves, once, in the same
// place with the same profile, folder and name; one whose restart is refused is shown ended, with
// Restart, Close and Close all ended; and nothing is resurrected.

import { describe, expect, it } from "vitest";
import type { Session } from "../views/model.ts";
import { afterRemoving, layoutTabs, restoredOf, reviveEach } from "../views/restore.ts";
import { LIVE, backend, handlerCalls, pressText, shell, start, tabs, type Backend } from "./rig.ts";

const keys = () => tabs().map((t) => t.props.key);
const labels = () => tabs().map((t) => t.props.label);
const tabOf = (key: string) => tabs().find((t) => t.props.key === key);
const errorLine = () => shell.all("ui-text").filter((n) => n.props.tone === "danger").map((n) => shell.textOf(n).trim()).join("");
const restarts = () => handlerCalls("restart").map((c) => c.args);

/** The core's refusal of a restart. */
const GONE = "terminal.create: the folder C:\\work\\api is gone";
const REFUSED = `dev server could not be restarted: ${GONE}`;

async function menu(action: string, session: string): Promise<void> {
  shell.viewEvent("action", { action, session });
  await shell.settle();
}

/** A server restarted: `t_50` (named, in another folder) and `t_60` died; `t_1` is a new session between them. */
async function restarted(query: Record<string, string> = {}, setup: (b: Backend) => void = () => {}): Promise<void> {
  await start(query, (b) => {
    b.remember("t_50", "cmd", "dev server", "C:\\work\\api");
    b.add("pwsh");
    b.layout.push("t_1");
    b.remember("t_60", "pwsh");
    setup(b);
  });
}

/** The same, the core refusing every restart: both tabs stay ended. The refusal is lifted after, for Restart. */
async function refused(query: Record<string, string> = {}): Promise<void> {
  await restarted(query, (b) => { b.refuseRestart = GONE; });
  backend.refuseRestart = null;
}

describe("reading the layout", () => {
  const live = (id: string) => ({ id }) as Session;

  it("keeps each tab once, skips a malformed one, and turns those the core lost into ended tabs", () => {
    const tabs = layoutTabs({ tabs: [
      { session: "t_1", profile: "pwsh", name: "  ", cwd: "C:\\a" },
      { session: "t_1", profile: "cmd" },
      null,
      { profile: "cmd" },
      { session: "t_2", profile: "cmd", name: "dev", cwd: null, conversation: null },
    ] });
    expect(tabs).toEqual([
      { session: "t_1", profile: "pwsh", name: null, cwd: "C:\\a", conversation: null },
      { session: "t_2", profile: "cmd", name: "dev", cwd: null, conversation: null },
    ]);
    expect(layoutTabs({})).toBeNull();
    expect(restoredOf(tabs ?? [], [live("t_1")])).toEqual([
      { id: "t_2", name: "dev", profile: "cmd", cwd: null, state: "ended", exitCode: null, busy: false, programs: [], agent: false, conversation: null, title: null, restored: true },
    ]);
  });

  it("shows the next tab left after closing several, else the last one before", () => {
    const before = ["a", "b", "c", "d"].map(live);
    expect(afterRemoving(before, new Set(["b", "c"]), "b")).toBe("d");
    expect(afterRemoving(before, new Set(["c", "d"]), "d")).toBe("b");
    expect(afterRemoving(before, new Set(["a", "b", "c", "d"]), "a")).toBeNull();
  });
});

describe("starting the lost tabs again", () => {
  const lost = ["t_1", "t_2", "t_3"].map((id) => ({ id }) as Session);

  it("asks once for each, in order, and reads no layout when none is refused", async () => {
    const calls: string[] = [];
    const out = await reviveEach(lost, ["t_2", "t_9", "t_1", "t_3"], async (handler, args) => {
      calls.push(`${handler} ${String(args.session)}`);
      return { session: `n_${String(args.session)}` };
    });
    expect(calls).toEqual(["restart t_1", "restart t_2", "restart t_3"]);
    expect([...out.made]).toEqual([["t_1", "n_t_1"], ["t_2", "n_t_2"], ["t_3", "n_t_3"]]);
    expect(out).toMatchObject({ left: [], order: ["n_t_2", "t_9", "n_t_1", "n_t_3"], refused: null });
  });

  it("keeps a refused tab, and drops one the layout no longer names (another view restarted it)", async () => {
    const calls: string[] = [];
    const out = await reviveEach(lost, ["t_1", "t_2", "t_3"], async (handler, args) => {
      calls.push(handler);
      // Another view's restart of t_1 already put t_7 in its place.
      if (handler === "layout") return { tabs: [{ session: "t_7", profile: "cmd" }, { session: "t_2", profile: "cmd" }, { session: "t_8", profile: "pwsh" }] };
      if (args.session === "t_1") throw new Error("restart: no tab of t_1 is kept");
      if (args.session === "t_2") throw new Error(GONE);
      return { session: "t_8" };
    });
    expect(calls).toEqual(["restart", "restart", "restart", "layout"]);
    expect([...out.made]).toEqual([["t_3", "t_8"]]);
    expect(out.left.map((s) => s.id)).toEqual(["t_2"]);
    expect(out.order).toEqual(["t_7", "t_2", "t_8"]);
    expect(out.refused?.session.id).toBe("t_2");
    expect((out.refused?.error as Error).message).toBe(GONE);
  });

  it("takes an answer naming no session as a refusal, and keeps its own order when the layout cannot be read", async () => {
    const out = await reviveEach(lost.slice(0, 1), ["t_1", "t_4"], async (handler) => {
      if (handler === "layout") throw new Error("layout: busy");
      return {};
    });
    expect(out).toMatchObject({ left: [{ id: "t_1" }], order: ["t_1", "t_4"], refused: { session: { id: "t_1" }, error: null } });
    expect(out.made.size).toBe(0);
  });
});

describe("tabs whose session ended with a server restart", () => {
  it("start again by themselves in their place, with the same profile, folder and name, the first shown", async () => {
    await restarted();
    expect(restarts()).toEqual([{ session: "t_50" }, { session: "t_60" }]);
    expect(backend.sessions.find((s) => s.session === "t_2")).toMatchObject({ profile: "cmd", name: "dev server", cwd: "C:\\work\\api", state: "running" });
    expect(backend.sessions.find((s) => s.session === "t_3")).toMatchObject({ profile: "pwsh", name: null, cwd: "C:\\work", state: "running" });
    expect(keys()).toEqual(["t_2", "t_1", "t_3"]);
    expect(labels()).toEqual(["dev server", "PowerShell 7", "PowerShell 7"]);
    expect(tabOf("t_2")?.props.menuContext).toMatchObject(LIVE);
    expect(backend.layout).toEqual(["t_2", "t_1", "t_3"]);
    // The first is shown with its live terminal: no ended panel, no error.
    expect(shell.one("ui-terminal").props.session).toBe("t_2");
    expect(shell.all("ui-empty")).toEqual([]);
    expect(errorLine()).toBe("");
    expect(shell.navigations.at(-1)).toEqual({ query: { session: "t_2" }, replace: true });
    // Nothing to close in the core, nothing dropped: the sessions died with the server.
    expect(handlerCalls("close")).toEqual([]);
    expect(handlerCalls("forget")).toEqual([]);
  });

  it("show the one the address names, started again, and the address takes its new id", async () => {
    await restarted({ session: "t_60" });
    expect(keys()).toEqual(["t_2", "t_1", "t_3"]);
    expect(shell.one("ui-terminal").props.session).toBe("t_3");
    expect(shell.navigations.at(-1)).toEqual({ query: { session: "t_3" }, replace: true });
  });

  it("start again once: a later listing starts nothing", async () => {
    await restarted();
    shell.shown(false);
    shell.shown(true);
    await shell.settle();
    expect(restarts()).toHaveLength(2);
    expect(keys()).toEqual(["t_2", "t_1", "t_3"]);
  });

  it("are never made of a session seen running that later goes", async () => {
    await restarted();
    backend.sessions = [];
    shell.shown(false);
    shell.shown(true);
    await shell.settle();
    expect(keys()).toEqual([]);
    expect(restarts()).toHaveLength(2);
  });

  it("stay ended in their place when the restart is refused, with the panel, Restart, Close and why", async () => {
    await restarted({}, (b) => { b.refuseRestart = GONE; b.refuseRestartOf = ["t_50"]; });
    expect(restarts()).toEqual([{ session: "t_50" }, { session: "t_60" }]);
    expect(keys()).toEqual(["t_50", "t_1", "t_2"]);
    expect(labels()).toEqual(["dev server · ended", "PowerShell 7", "PowerShell 7"]);
    expect(backend.layout).toEqual(["t_50", "t_1", "t_2"]);
    expect(tabOf("t_50")?.props.icon).toBe("terminal");
    // The first is shown: no screen to attach to, the panel instead.
    expect(shell.all("ui-terminal")).toEqual([]);
    const panel = shell.one("ui-empty");
    expect(panel.props.title).toBe("dev server ended");
    expect(panel.props.text).toBe("This terminal ended when Papote restarted. Its output is gone.");
    expect(shell.byText("ui-button", "Restart").props.tone).toBe("primary");
    expect(shell.byText("ui-button", "Close")).toBeDefined();
    expect(errorLine()).toBe(REFUSED);
    expect(tabOf("t_50")?.props.menuContext).toEqual({ session: "t_50", first: true, last: false, ended: true, restartable: true, restored: true, named: "1" });
    expect(tabOf("t_1")?.props.menuContext).toMatchObject({ ended: false, restartable: false, restored: false });
    // Not tried again by itself: the person's Restart is the next try.
    shell.shown(false);
    shell.shown(true);
    await shell.settle();
    expect(restarts()).toHaveLength(2);
    expect(keys()).toEqual(["t_50", "t_1", "t_2"]);
  });

  it("say why one was refused while the address names another, started again and shown", async () => {
    await restarted({ session: "t_60" }, (b) => { b.refuseRestart = GONE; b.refuseRestartOf = ["t_50"]; });
    expect(shell.one("ui-terminal").props.session).toBe("t_2");
    expect(errorLine()).toBe(REFUSED);
  });

  it("refused, restart from the panel in the same place, with the same profile, folder and name, shown", async () => {
    await refused({ session: "t_50" });
    expect(keys()).toEqual(["t_50", "t_1", "t_60"]);
    await pressText("ui-button", "Restart");
    expect(restarts().at(-1)).toEqual({ session: "t_50" });
    expect(backend.sessions.at(-1)).toMatchObject({ session: "t_2", profile: "cmd", name: "dev server", cwd: "C:\\work\\api" });
    expect(keys()).toEqual(["t_2", "t_1", "t_60"]);
    expect(labels()[0]).toBe("dev server");
    expect(shell.one("ui-terminal").props.session).toBe("t_2");
    expect(shell.navigations.at(-1)).toEqual({ query: { session: "t_2" }, replace: true });
    expect(backend.layout).toEqual(["t_2", "t_1", "t_60"]);
    // Nothing to close in the core: the session died with the server.
    expect(handlerCalls("close")).toEqual([]);
  });

  it("refused, restart from the tab menu too, which says why when the core refuses again", async () => {
    await refused();
    backend.refuseRestart = GONE;
    await menu("restart", "t_50");
    expect(errorLine()).toBe(REFUSED);
    expect(keys()).toEqual(["t_50", "t_1", "t_60"]);
    backend.refuseRestart = null;
    await menu("restart", "t_60");
    expect(keys()).toEqual(["t_50", "t_1", "t_2"]);
    expect(errorLine()).toBe("");
  });

  it("says so when Restart cannot close the exited session it replaces, which still counts in the core", async () => {
    await start({}, (b) => {
      b.add("cmd", { state: "ended", exitCode: 1 });
      b.layout.push("t_1");
    });
    const handlers = shell.handlers;
    handlers.close = () => { throw new Error("terminal.close: the core is busy"); };
    await menu("restart", "t_1");
    expect(handlerCalls("close").map((c) => c.args)).toEqual([{ session: "t_1" }]);
    expect(errorLine()).toBe("Command Prompt could not be closed: terminal.close: the core is busy");
  });

  it("refused, close by dropping the layout's entry, without the core, and the next listing does not bring it back", async () => {
    await refused({ session: "t_60" });
    await pressText("ui-button", "Close");
    expect(handlerCalls("forget").map((c) => c.args)).toEqual([{ sessions: ["t_60"] }]);
    expect(handlerCalls("close")).toEqual([]);
    expect(backend.layout).toEqual(["t_50", "t_1"]);
    expect(keys()).toEqual(["t_50", "t_1"]);
    // Its neighbour before takes the address.
    expect(shell.navigations.at(-1)).toEqual({ query: { session: "t_1" }, replace: true });
    shell.shown(false);
    shell.shown(true);
    await shell.settle();
    expect(keys()).toEqual(["t_50", "t_1"]);
  });

  it("refused, hide Rename and Reset name, which have no session to act on", async () => {
    await refused();
    await menu("rename", "t_50");
    expect(tabOf("t_50")?.props.editing).toBeFalsy();
    await menu("reset", "t_50");
    expect(handlerCalls("rename")).toEqual([]);
  });
});

describe("Close all ended", () => {
  it("closes the tabs a refused restart left ended and the sessions whose program exited, and keeps the running ones", async () => {
    await start({ session: "t_50" }, (b) => {
      b.add("pwsh");
      b.add("cmd", { state: "ended", exitCode: 1 });
      b.layout.push("t_1", "t_2");
      b.remember("t_50", "cmd", "dev server");
      b.remember("t_60", "pwsh");
      b.refuseRestart = GONE;
    });
    expect(labels()).toEqual(["PowerShell 7", "Command Prompt · exit 1", "dev server · ended", "PowerShell 7 · ended"]);
    expect(tabOf("t_2")?.props.menuContext).toMatchObject({ ended: true, restartable: true, restored: false });
    await menu("close-ended", "t_50");
    expect(handlerCalls("forget").map((c) => c.args)).toEqual([{ sessions: ["t_50", "t_60"] }]);
    expect(handlerCalls("close").map((c) => c.args)).toEqual([{ session: "t_2" }]);
    expect(keys()).toEqual(["t_1"]);
    expect(shell.one("ui-terminal").props.session).toBe("t_1");
    expect(backend.layout).toEqual(["t_1"]);
  });
});

describe("a session whose program exited", () => {
  it("keeps its last screen, with a line offering Restart, which replaces it in its place", async () => {
    await start({ session: "t_2" }, (b) => {
      b.add("pwsh");
      b.add("cmd", { state: "ended", exitCode: 3, cwd: "C:\\work\\api", name: "build" });
      b.add("pwsh");
      b.layout.push("t_1", "t_2", "t_3");
    });
    expect(shell.one("ui-terminal").props.session).toBe("t_2");
    expect(shell.all("ui-text").some((n) => shell.textOf(n).trim() === "build exited with code 3.")).toBe(true);
    await pressText("ui-button", "Restart");
    expect(backend.sessions.find((s) => s.session === "t_4")).toMatchObject({ profile: "cmd", cwd: "C:\\work\\api", name: "build", state: "running" });
    expect(handlerCalls("close").map((c) => c.args)).toEqual([{ session: "t_2" }]);
    expect(keys()).toEqual(["t_1", "t_4", "t_3"]);
    expect(shell.one("ui-terminal").props.session).toBe("t_4");
    expect(shell.all("ui-text").some((n) => shell.textOf(n).includes("exited"))).toBe(false);
  });

  it("of an agent gets Restart too, which starts a session of the person's after the placed tabs", async () => {
    await start({ session: "t_2" }, (b) => {
      b.add("pwsh");
      b.add("cmd", { state: "ended", exitCode: 0, cwd: "C:\\work\\web", name: "dev", owner: { kind: "agent", conversation: "c_1" } });
      b.add("pwsh");
      b.layout.push("t_1", "t_3");
    });
    expect(keys()).toEqual(["t_1", "t_3", "t_2"]);
    expect(tabOf("t_2")?.props.menuContext).toMatchObject({ ended: true, restartable: true });
    await pressText("ui-button", "Restart");
    expect(backend.sessions.find((s) => s.session === "t_4")).toMatchObject({ profile: "cmd", cwd: "C:\\work\\web", name: "dev", owner: { kind: "person" } });
    expect(handlerCalls("close").map((c) => c.args)).toEqual([{ session: "t_2" }]);
    expect(keys()).toEqual(["t_1", "t_3", "t_4"]);
    expect(tabOf("t_4")?.props.icon).not.toBe("bot");
    expect(shell.one("ui-terminal").props.session).toBe("t_4");
  });
});
