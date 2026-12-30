// An agent's session in the Terminal tab (step 20b), against a stand-in shell and a fake backend:
// its mark (a `bot` icon on its tab, a header "Opened by an agent." with a link to its
// conversation), and its place (decision 23): at the end, in opening order, until the person moves
// it; once moved, kept in the layout and in its place after a reload.

import { describe, expect, it } from "vitest";
import { type Backend, backend, handlerCalls, shell, start, tabs } from "./rig.ts";

const keys = () => tabs().map((t) => t.props.key);
const tabOf = (key: string) => tabs().find((t) => t.props.key === key);
const agent = (conversation?: string) => ({ owner: conversation === undefined ? { kind: "agent" } : { kind: "agent", conversation } });
const texts = () => shell.all("ui-text").map((n) => shell.textOf(n).trim());
const links = () => shell.all("ui-link").map((n) => ({ href: n.props.href, text: shell.textOf(n).trim() }));

async function menu(action: string, session: string): Promise<void> {
  shell.viewEvent("action", { action, session });
  await shell.settle();
}

/** t_1 and t_3 the person's, in the layout; t_2 and t_4 opened by agents. */
function mixed(b: Backend): void {
  b.add("pwsh");
  b.add("cmd", agent("c_9"));
  b.add("powershell");
  b.add("pwsh", agent("c_7"));
  b.layout = ["t_3", "t_1"];
}

describe("the mark of an agent's session", () => {
  it("keeps the profile's icon on its tab and adds a bot pill without a title", async () => {
    await start({}, mixed);
    expect(tabOf("t_2")?.props.icon).toBe("terminal");
    expect(tabOf("t_2")?.props.mark).toEqual({ icon: "bot", label: "opened by an agent" });
    expect(tabOf("t_4")?.props.icon).toBe("square-terminal");
    expect(tabOf("t_1")?.props.icon).toBe("square-terminal");
    expect(tabOf("t_1")?.props.mark).toBeUndefined();
  });

  it("names the conversation in the pill's label and the header, not in the pill, and follows a rename", async () => {
    await start({ session: "t_2" }, (b) => {
      b.add("pwsh");
      b.add("cmd", { owner: { kind: "agent", conversation: "c_9", title: "Start the dev server" } });
    });
    expect(tabOf("t_2")?.props.mark).toEqual({ icon: "bot", label: "opened by an agent: Start the dev server" });
    expect(texts()).toContain("Opened by an agent: Start the dev server");
    backend.sessions[1] = { ...backend.sessions[1], owner: { kind: "agent", conversation: "c_9", title: "Fix the build" } };
    shell.shown(false);
    shell.shown(true);
    await shell.settle();
    expect(tabOf("t_2")?.props.mark).toEqual({ icon: "bot", label: "opened by an agent: Fix the build" });
    expect(texts()).toContain("Opened by an agent: Fix the build");
  });

  it("shows a header with a link to its conversation, only while it is shown", async () => {
    await start({ session: "t_2" }, mixed);
    expect(shell.all("ui-badge").map((n) => [n.props.icon, shell.textOf(n).trim()])).toEqual([["bot", "Agent"]]);
    expect(texts()).toContain("Opened by an agent.");
    expect(links()).toEqual([{ href: "papote:terminal?session=t_2&c=c_9", text: "Show its conversation" }]);
    shell.event(shell.find("ui-tabs"), "select", { key: "t_4" });
    await shell.settle();
    expect(links()).toEqual([{ href: "papote:terminal?session=t_4&c=c_7", text: "Show its conversation" }]);
    shell.event(shell.find("ui-tabs"), "select", { key: "t_1" });
    await shell.settle();
    expect(shell.all("ui-badge")).toEqual([]);
    expect(texts()).not.toContain("Opened by an agent.");
    expect(links()).toEqual([]);
  });

  it("has no link when the core named no conversation", async () => {
    await start({ session: "t_1" }, (b) => { b.add("pwsh", agent()); });
    expect(texts()).toContain("Opened by an agent.");
    expect(links()).toEqual([]);
  });

  it("never shows the output or the conversation's id as text", async () => {
    await start({ session: "t_2" }, mixed);
    expect(tabOf("t_2")?.props.label).toBe("Command Prompt");
    expect(texts().some((t) => t.includes("c_9"))).toBe(false);
  });
});

describe("the place of an agent's session", () => {
  it("is the end, in opening order, after the placed tabs and a new session of the person's", async () => {
    await start({}, mixed);
    expect(keys()).toEqual(["t_3", "t_1", "t_2", "t_4"]);
    shell.go({ new: "n1" });
    await shell.settle();
    expect(keys()).toEqual(["t_3", "t_1", "t_5", "t_2", "t_4"]);
    expect(backend.layout).toEqual(["t_3", "t_1", "t_5"]);
  });

  it("stays at the end when the person moves a tab of theirs, and is not sent to the layout", async () => {
    await start({}, mixed);
    await menu("move-left", "t_1");
    expect(keys()).toEqual(["t_1", "t_3", "t_2", "t_4"]);
    expect(handlerCalls("order").at(-1)?.args).toEqual({ sessions: ["t_1", "t_3"] });
    expect(backend.layout).toEqual(["t_1", "t_3"]);
  });

  it("is placed once the person drags it, and kept there after a reload", async () => {
    await start({}, mixed);
    shell.event(shell.find("ui-tabs"), "reorder", { key: "t_4", to: 1 });
    await shell.settle();
    expect(keys()).toEqual(["t_3", "t_4", "t_1", "t_2"]);
    expect(handlerCalls("order").at(-1)?.args).toEqual({ sessions: ["t_3", "t_4", "t_1"] });
    expect(backend.layout).toEqual(["t_3", "t_4", "t_1"]);
    // A reload: the same core sessions, the layout as kept.
    const kept = [...backend.layout];
    shell.post({ t: "hidden" });
    await start({}, (b) => { mixed(b); b.layout = kept; });
    expect(keys()).toEqual(["t_3", "t_4", "t_1", "t_2"]);
    expect(tabOf("t_4")?.props.icon).toBe("square-terminal");
  });

  it("places an agent's tab a move leaves before a placed one, and only those", async () => {
    await start({}, mixed);
    // t_4 one place left: past t_2, which then stands before a placed tab.
    await menu("move-left", "t_4");
    // t_2, now after the last placed tab, stays unplaced.
    expect(keys()).toEqual(["t_3", "t_1", "t_4", "t_2"]);
    expect(backend.layout).toEqual(["t_3", "t_1", "t_4"]);
    // t_2 dragged before t_4: placed there, and t_4 stays where it was put.
    shell.event(shell.find("ui-tabs"), "reorder", { key: "t_2", to: 0 });
    await shell.settle();
    expect(keys()).toEqual(["t_2", "t_3", "t_1", "t_4"]);
    expect(backend.layout).toEqual(["t_2", "t_3", "t_1", "t_4"]);
  });

  it("Duplicate of an unplaced agent's tab starts the person's session after the placed tabs", async () => {
    await start({}, mixed);
    await menu("duplicate", "t_2");
    expect(handlerCalls("create").at(-1)?.args).toEqual({ profile: "cmd", cwd: "C:\\work" });
    expect(keys()).toEqual(["t_3", "t_1", "t_5", "t_2", "t_4"]);
    expect(tabOf("t_5")?.props.mark).toBeUndefined();
    expect(backend.layout).toEqual(["t_3", "t_1", "t_5"]);
  });

  it("Duplicate of a placed agent's tab goes right after it", async () => {
    await start({}, (b) => { mixed(b); b.layout = ["t_3", "t_2", "t_1"]; });
    await menu("duplicate", "t_2");
    expect(keys()).toEqual(["t_3", "t_2", "t_5", "t_1", "t_4"]);
  });

  it("starts again by itself after a server restart when it was placed, in its place, as the person's", async () => {
    await start({}, (b) => {
      b.add("pwsh");
      b.remember("t_8", "cmd", "build", "C:\\work\\api", "c_9");
      b.layout = ["t_8", "t_1"];
    });
    expect(handlerCalls("restart").map((c) => c.args)).toEqual([{ session: "t_8" }]);
    expect(backend.sessions.find((s) => s.session === "t_2")).toMatchObject({ profile: "cmd", name: "build", cwd: "C:\\work\\api", owner: { kind: "person" } });
    expect(keys()).toEqual(["t_2", "t_1"]);
    expect(tabOf("t_2")?.props).toMatchObject({ icon: "terminal", label: "build" });
    expect(tabOf("t_2")?.props.mark).toBeUndefined();
    expect(backend.layout).toEqual(["t_2", "t_1"]);
  });

  it("comes back marked and ended after a server restart when its restart is refused, with Restart", async () => {
    await start({}, (b) => {
      b.add("pwsh");
      b.remember("t_8", "cmd", "build", "C:\\work\\api", "c_9");
      b.layout = ["t_8", "t_1"];
      b.refuseRestart = "terminal.create: the folder C:\\work\\api is gone";
    });
    expect(keys()).toEqual(["t_8", "t_1"]);
    expect(tabOf("t_8")?.props).toMatchObject({ icon: "bot", label: "build · ended" });
    expect(tabOf("t_8")?.props.mark).toBeUndefined();
    expect(tabOf("t_8")?.props.menuContext).toMatchObject({ restored: true, restartable: true });
    await menu("close-ended", "t_8");
    expect(handlerCalls("forget").at(-1)?.args).toEqual({ sessions: ["t_8"] });
    expect(keys()).toEqual(["t_1"]);
  });
});
