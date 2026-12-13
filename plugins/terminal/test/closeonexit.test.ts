// `closeOnExit` (step 18 part 3b): a session of the person's whose shell exited closes by itself
// as the setting says, through the same path as Close; an agent's session and a restored tab never
// do; one that ended while the tab was not looking closes at the next listing.

import { describe, expect, it } from "vitest";
import type { Session } from "../views/model.ts";
import { closeOnExitOf, closingOnExit } from "../views/closeonexit.ts";
import { backend, handlerCalls, shell, start, tabs, terminal, type Row } from "./rig.ts";

const keys = () => tabs().map((t) => t.props.key);
const ended = (id: string, exitCode: number | null, extra: Partial<Session> = {}) =>
  ({ id, state: "ended", exitCode, agent: false, restored: false, ...extra }) as Session;

describe("the rule", () => {
  it("reads the setting, never when it is missing or unknown", () => {
    expect(closeOnExitOf({ closeOnExit: "clean" })).toBe("clean");
    expect(closeOnExitOf({ closeOnExit: "always" })).toBe("always");
    for (const v of [{}, null, "clean", { closeOnExit: "sometimes" }, { closeOnExit: 1 }]) expect(closeOnExitOf(v)).toBe("never");
  });

  it("picks by code: never none, clean only code 0, always every ended one of the person's", () => {
    const list = [ended("a", 0), ended("b", 1), ended("c", null), ended("d", 0, { agent: true }), ended("e", 0, { restored: true }), { id: "f", state: "running", exitCode: null } as Session];
    expect(closingOnExit(list, "never")).toEqual([]);
    expect(closingOnExit(list, "clean")).toEqual(["a"]);
    expect(closingOnExit(list, "always")).toEqual(["a", "b", "c"]);
  });
});

/** A tab with `rule`, a running session `t_1`, and the ended ones given. */
async function startWith(rule: string, endedRows: Row[], query: Record<string, string> = {}): Promise<void> {
  await start(query, (b) => {
    b.look = { closeOnExit: rule };
    b.add("pwsh");
    b.layout.push("t_1");
    for (const row of endedRows) {
      const id = b.add("cmd", { state: "ended", ...row });
      b.layout.push(id);
    }
  });
}

describe("closing by itself", () => {
  it("keeps every ended tab with never", async () => {
    await startWith("never", [{ exitCode: 0 }, { exitCode: 1 }]);
    expect(keys()).toEqual(["t_1", "t_2", "t_3"]);
    expect(handlerCalls("close")).toEqual([]);
  });

  it("closes code 0 and keeps code 1 with clean", async () => {
    await startWith("clean", [{ exitCode: 0 }, { exitCode: 1 }]);
    expect(handlerCalls("close").map((c) => c.args)).toEqual([{ session: "t_2" }]);
    expect(keys()).toEqual(["t_1", "t_3"]);
    expect(backend.layout).toEqual(["t_1", "t_3"]);
  });

  it("closes both codes with always", async () => {
    await startWith("always", [{ exitCode: 0 }, { exitCode: 1 }]);
    expect(handlerCalls("close").map((c) => c.args)).toEqual([{ session: "t_2" }, { session: "t_3" }]);
    expect(keys()).toEqual(["t_1"]);
  });

  it("closes the shown tab as Close does: the neighbour takes the address, replaced, with no question", async () => {
    await startWith("always", [{ exitCode: 1 }], { session: "t_2" });
    expect(keys()).toEqual(["t_1"]);
    expect(shell.navigations.at(-1)).toEqual({ query: { session: "t_1" }, replace: true });
    expect(shell.all("ui-confirm").every((d) => d.props.open !== true)).toBe(true);
  });

  it("closes a session that exits while the tab is open, and the one shown gives way to its neighbour", async () => {
    await startWith("clean", []);
    expect(keys()).toEqual(["t_1"]);
    const id = backend.add("cmd");
    backend.layout.push(id);
    shell.shown(false);
    shell.shown(true);
    await shell.settle();
    expect(keys()).toEqual(["t_1", "t_2"]);
    (backend.sessions[1] as Row).state = "ended";
    (backend.sessions[1] as Row).exitCode = 0;
    shell.shown(false);
    shell.shown(true);
    await shell.settle();
    expect(keys()).toEqual(["t_1"]);
    expect(shell.navigations.at(-1)).toEqual({ query: { session: "t_1" }, replace: true });
  });

  it("leaves an ended agent session, and the exit line of a code that stays", async () => {
    await startWith("always", []);
    backend.add("pwsh", { owner: { kind: "agent" }, state: "ended", exitCode: 0 });
    shell.shown(false);
    shell.shown(true);
    await shell.settle();
    expect(handlerCalls("close")).toEqual([]);
    expect(keys()).toEqual(["t_1", "t_2"]);
  });

  it("leaves a restored tab, ended by a server restart, whose restart was refused", async () => {
    await start({}, (b) => {
      b.look = { closeOnExit: "always" };
      b.remember("t_50", "cmd");
      b.add("pwsh");
      b.layout.push("t_1");
      b.refuseRestart = "terminal.create: too many sessions";
    });
    expect(keys()).toEqual(["t_50", "t_1"]);
    expect(handlerCalls("forget")).toEqual([]);
    expect(handlerCalls("close")).toEqual([]);
  });

  it("applies at the next listing to a session that ended unseen", async () => {
    await startWith("clean", []);
    backend.add("cmd", { state: "ended", exitCode: 0 });
    backend.add("cmd", { state: "ended", exitCode: 2 });
    shell.shown(false);
    shell.shown(true);
    await shell.settle();
    expect(handlerCalls("close").map((c) => c.args)).toEqual([{ session: "t_2" }]);
    expect(keys()).toEqual(["t_1", "t_3"]);
  });

  it("closes an exiting session once when the widget's exit, its ended state and the core's push all list at once", async () => {
    await startWith("clean", [], { session: "t_1" });
    // The core refuses a second close of a session it no longer has.
    const handlers = shell.handlers;
    const close = handlers.close!;
    handlers.close = (args) => {
      if (!backend.sessions.some((s) => s.session === args.session)) throw new Error(`terminal.close: no session ${String(args.session)}`);
      return close(args);
    };
    (backend.sessions[0] as Row).state = "ended";
    (backend.sessions[0] as Row).exitCode = 0;
    const term = terminal();
    shell.event(term, "exit", { code: 0 });
    shell.event(term, "state", { phase: "ended" });
    shell.viewEvent("sessions");
    await shell.settle();
    expect(handlerCalls("close").map((c) => c.args)).toEqual([{ session: "t_1" }]);
    const announced = (shell.sent("announce") as unknown as { text: string }[]).map((m) => m.text);
    expect(announced.filter((t) => t === "Ended terminals closed")).toHaveLength(1);
    expect(shell.text()).not.toContain("could not be closed");
    expect(keys()).toEqual([]);
  });

  it("follows the setting when it changes", async () => {
    await startWith("never", [{ exitCode: 0 }]);
    expect(keys()).toEqual(["t_1", "t_2"]);
    shell.viewEvent("look", { closeOnExit: "always" });
    shell.shown(false);
    shell.shown(true);
    await shell.settle();
    expect(keys()).toEqual(["t_1"]);
  });
});
