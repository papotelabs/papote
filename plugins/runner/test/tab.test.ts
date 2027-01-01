// The Runner tab (views/tab.ts) against a stand-in shell and backend: the list with each state and
// ▶ / ■, the selected script's head, Needs your OK and Allow, the form, Delete with its
// confirmation, the empty states, the address, and that a read of the list never redraws the form.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FakeBackend, type FakeScript } from "./backend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadTab.ts";

let shell: FakeShell;
let backend: FakeBackend;

const dev: FakeScript = { name: "dev", command: "pnpm dev", cwd: "web", env: { VITE_API: "http://localhost:8080" } };
const test: FakeScript = { name: "test", command: "cargo test" };

async function start(b = new FakeBackend([dev, test]), query: Record<string, string> = {}, size = "wide"): Promise<void> {
  backend = b;
  shell = new FakeShell(backend.handlers());
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(query, size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function send(n: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

function button(text: string): Node {
  return shell.byText("ui-button", text);
}

function iconButton(label: string): Node {
  return shell.one("ui-icon-button", { label });
}

type Item = { key: string; label: string; disabled?: boolean };
const itemsOf = (bar: Node): Item[] => (bar.props.items ?? []) as Item[];

/** The one header action labelled `label`: its `ui-page-toolbar` and its entry. */
function action(label: string): { bar: Node; item: Item } {
  const bars = shell.all("ui-page-toolbar").filter((b) => itemsOf(b).some((i) => i.label === label));
  if (bars.length !== 1) throw new Error(`${bars.length} header actions "${label}"`);
  const bar = bars[0] as Node;
  return { bar, item: itemsOf(bar).find((i) => i.label === label) as Item };
}

/** Presses the header action labelled `label`. */
async function act(label: string): Promise<void> {
  const { bar, item } = action(label);
  await send(bar, "press", { key: item.key });
}

function field(label: string): Node {
  return shell.find("ui-text-field", (n) => n.props.label === label);
}

function calls(handler: string): Record<string, unknown>[] {
  return shell.calls.filter((c) => c.handler === handler).map((c) => c.args);
}

/** The list's rows, as the shell would ask for them. */
async function showRows(): Promise<Node[]> {
  const list = shell.one("ui-list");
  await send(list, "range", { from: 0, to: 20, seq: 1 });
  return shell.all("ui-list-item");
}

// Noon, so a run started minutes ago is of the same day: just after midnight its time reads
// `Mon 11:54 PM`, not `11:54 PM`.
beforeEach(() => {
  vi.useFakeTimers({ now: new Date(2026, 11, 6, 12, 0), toFake: ["Date"] });
});

// Settled, so what the view writes as it is disposed lands in its own shell, not the next test's.
afterEach(async () => {
  vi.useRealTimers();
  shell.post({ t: "dispose" });
  await shell.settle();
});

describe("the list", () => {
  it("lists each script with its line and state, and selects the first", async () => {
    await start();
    const rows = await showRows();
    expect(rows.map((r) => r.props.label)).toEqual(["dev", "test"]);
    expect(shell.textOf(rows[0] as Node)).toBe("never run");
    expect(shell.one("ui-list").props.selected).toEqual(["s:dev"]);
    expect(shell.one("ui-page-header", { title: "Scripts" }).props.meta).toBe("Kept in .papote/runner/runner.json.");
    expect(shell.text()).not.toMatch(/git|committed/);
  });

  it("puts ▶ in a stopped row, ■ in a running one, and none in one that needs your OK", async () => {
    const b = new FakeBackend([dev, { name: "storybook", command: "pnpm storybook --ci" }, test], ["dev", "test"]);
    b.runs.push({ id: "x_7", script: "dev", owner: { kind: "person" }, state: "running", pid: 1, startedAt: Date.now() });
    await start(b);
    const rows = await showRows();
    const buttons = rows.map((r) => r.children.map((c) => shell.nodes.get(c)).filter((n) => n?.tag === "ui-icon-button").map((n) => `${n?.props.icon}:${n?.props.label}`));
    expect(buttons).toEqual([["square:Stop dev"], [], ["play:Start test"]]);
    expect(shell.textOf(rows[1] as Node)).toContain("Needs your OK");
  });

  it("starts and stops from a row's button without selecting the row", async () => {
    await start(new FakeBackend([dev, test], ["dev", "test"]), { script: "dev" });
    await showRows();
    await send(iconButton("Start test"));
    expect(calls("start")).toEqual([{ name: "test" }]);
    expect(shell.one("ui-list").props.selected).toEqual(["s:dev"]);
    await showRows();
    await send(iconButton("Stop test"));
    expect(calls("stop")).toEqual([{ run: "x_1" }]);
  });

  it("draws each state with its icon", async () => {
    const b = new FakeBackend([dev, test], ["dev", "test"]);
    b.runs.push({ id: "x_7", script: "dev", owner: { kind: "person" }, state: "failed", pid: 1, startedAt: Date.now() - 5000, endedAt: Date.now(), exitCode: 1 });
    await start(b);
    // A state badge on the shared vocabulary: the shell draws its tone and icon.
    const states = (await showRows()).map((r) => [...shell.walk(r.id)].find((n) => n.tag === "ui-status")?.props.state);
    expect(states).toEqual(["failed", "idle"]);
    // The list's chip is the state alone; the head of the script says when, and how it ended.
    expect(shell.textOf(shell.all("ui-list-item")[0] as Node)).toBe("failed");
    expect(shell.text()).toMatch(/failed \d+:\d\d\S* \S+ pnpm dev in web exit code 1 took 5 sec started by you/);
  });

  it("starts from the head and stops with the run's id", async () => {
    await start();
    await act("Start");
    expect(calls("start")).toEqual([{ name: "dev" }]);
    expect(shell.textOf((await showRows())[0] as Node)).toContain("running");
    await act("Stop");
    expect(calls("stop")).toEqual([{ run: "x_1" }]);
    expect(shell.textOf((await showRows())[0] as Node)).toContain("stopped");
  });

  it("selects a script on a click and puts it in the address", async () => {
    await start();
    await send(shell.one("ui-list"), "select", { key: "s:test", index: 1, via: "click", mods: { ctrl: false, shift: false, alt: false }, selected: ["s:test"] });
    expect(shell.one("ui-page-header", { title: "test" })).toBeTruthy();
    expect(shell.sent("navigate").at(-1)).toMatchObject({ query: { script: "test" } });
  });
});

describe("the selected script", () => {
  it("shows its command, folder and the Start, Edit and Delete buttons; Run says it never ran, History that it has no runs", async () => {
    await start();
    expect(shell.text()).toContain("pnpm dev");
    expect(shell.text()).toContain("pnpm dev in web");
    expect(shell.text()).not.toContain("Folder");
    expect(action("Start").item.disabled).toBe(false);
    expect(action("Edit dev")).toBeTruthy();
    expect(action("Delete dev")).toBeTruthy();
    expect(shell.one("ui-empty").props.title).toBe("Not run yet");
    expect(shell.all("ui-log")).toEqual([]);
    await send(shell.one("ui-tabs"), "select", { key: "history" });
    expect(shell.one("ui-empty").props.title).toBe("No past runs yet");
  });

  it("offers Restart and Stop while it runs, with who started it and when, never the run's id or pid", async () => {
    const b = new FakeBackend([dev, test]);
    b.runs.push({ id: "x_7", script: "dev", owner: { kind: "person" }, state: "running", pid: 18244, startedAt: Date.now() - 12 * 60_000 });
    await start(b);
    expect(shell.text()).not.toMatch(/x_7|pid|18244/);
    expect(shell.text()).toMatch(/started by you, \d+:\d\d/);
    // One status: the badge says running and for how long (a `ui-time` the shell counts), nothing beside it says it again.
    const head = shell.one("ui-page-header", { title: "dev" });
    const times = () => [...shell.walk(head.id)].filter((n) => n.tag === "ui-time" && n.props.mode === "duration");
    expect(times()).toHaveLength(1);
    expect(shell.text(head).match(/running/g)).toHaveLength(1);
    await act("Restart");
    expect(calls("restart")).toEqual([{ name: "dev" }]);
    // The restarted run's length counts from its own start, in the shell.
    expect(shell.all("ui-time").some((t) => t.props.mode === "duration" && typeof t.props.at === "number")).toBe(true);
  });

  it("says why an action failed by its reason, and shows the script that needs its OK", async () => {
    const b = new FakeBackend([dev, test], ["dev", "test"]);
    await start(b, { script: "test" });
    b.scripts[0] = { ...dev, command: "pnpm dev --host" };
    await showRows();
    await send(iconButton("Start dev"));
    expect(shell.sent("toast").filter((m) => m.tone === "danger").map((m) => m.text)).toEqual(["dev did not start: it needs your OK first: choose Allow."]);
    expect(shell.sent("navigate").at(-1)).toMatchObject({ query: { script: "dev" } });
    expect(shell.text()).toContain("dev changed: it needs your OK again");
  });
});

describe("Needs your OK", () => {
  it("shows the exact command, folder and environment, and Allow records the digest shown", async () => {
    const sb: FakeScript = { name: "storybook", command: "pnpm storybook --port 6006 --ci", cwd: "web", env: { STORYBOOK_DISABLE_TELEMETRY: "1" } };
    await start(new FakeBackend([sb], []), { script: "storybook" });
    expect(shell.text()).toContain("storybook needs your OK before it can run");
    expect(shell.text()).toContain("STORYBOOK_DISABLE_TELEMETRY=1");
    expect(shell.text()).toContain("What Allow does not cover: what pnpm storybook --port 6006 --ci does");
    expect(action("Start").item.disabled).toBe(true);
    await send(button("Allow"));
    expect(calls("allow")).toEqual([{ name: "storybook", digest: JSON.stringify(["storybook", sb.command, "web", sb.env]) }]);
    expect(shell.text()).toContain("Allowed by you. storybook can start now");
    expect(action("Start").item.disabled).toBe(false);
  });

  /** The command row's words, each its own box, as Allow draws them. */
  function words(): string[] {
    const row = shell.find("ui-kv-item", (n) => n.props.label === "Command");
    return [...shell.walk(row.id)].filter((n) => n.tag === "ui-code" || n.tag === "ui-text").map((n) => shell.textOf(n)).filter((t) => !t.startsWith("The program"));
  }

  it("shows each argument of the object form on its own, a quote inside one never reading as two", async () => {
    const say: FakeScript = { name: "say", command: { program: "node", args: ['a" "b', "c", ""] } };
    await start(new FakeBackend([say], []), { script: "say" });
    expect(words()).toEqual(["node", 'a" "b', "c", "(an empty argument)"]);
    expect(shell.text()).not.toContain('node "a" "b"');
  });

  it("writes out a line break, a bidi override and an invisible character instead of drawing them", async () => {
    const sly: FakeScript = { name: "sly", command: { program: "node", args: ["gpj.\u{202E}exe", "a\nb", "\u{200B}x", " lead"] }, env: { A: "x\nPATH=/tmp" } };
    await start(new FakeBackend([sly], []), { script: "sly" });
    expect(words()).toEqual(["node", "gpj.⟨U+202E⟩exe", "a⟨U+000A⟩b", "⟨U+200B⟩x", "⟨U+0020⟩lead"]);
    const env = shell.find("ui-kv-item", (n) => n.props.label === "Environment");
    const vars = [...shell.walk(env.id)].filter((n) => n.tag === "ui-code").map((n) => shell.textOf(n));
    expect(vars).toEqual(["A=x⟨U+000A⟩PATH=/tmp"]);
    expect(shell.text()).not.toMatch(/[\u{202E}\u{200B}]/u);
  });

  it("shows the old and new words of a changed object-form command", async () => {
    const b = new FakeBackend([{ name: "say", command: { program: "node", args: ["a b"] } }]);
    b.scripts[0] = { name: "say", command: { program: "node", args: ['a" "b'] } };
    await start(b, { script: "say" });
    const table = shell.one("ui-table");
    const codes = [...shell.walk(table.id)].filter((n) => n.tag === "ui-code").map((n) => shell.textOf(n));
    expect(codes).toEqual(["node", "a b", "node", 'a" "b']);
  });

  it("says an agent saved it, in which conversation, and when", async () => {
    const sb: FakeScript = { name: "storybook", command: "pnpm storybook --port 6006 --ci", cwd: "web" };
    const b = new FakeBackend([sb], []);
    const at = new Date(2026, 11, 6, 15, 38).getTime();
    b.savedBy.set("storybook", { by: "agent", conversation: "c_1", title: "Storybook for the Button", at });
    vi.useFakeTimers({ now: new Date(2026, 11, 6, 16, 0), toFake: ["Date"] });
    try {
      await start(b, { script: "storybook" });
    } finally {
      vi.useRealTimers();
    }
    // The locale's time: en writes 3:38 PM, its space a narrow one.
    expect(shell.text()).toMatch(/saved by an agent: Storybook for the Button, 3:38\sPM/);
    // In the person's words: no tool's name; an agent may allow it too, by the approval level.
    expect(shell.text()).toContain("An agent wrote this script in the conversation Storybook for the Button. It cannot run until you allow it. An agent may allow it too, when your approval level lets it.");
    expect(shell.text()).not.toMatch(/save_script|allow_script|ask_allow/);
    expect(action("Start").item.disabled).toBe(true);
  });

  it("says an agent allowed a script with allow_script, in which conversation, and when known", async () => {
    const b = new FakeBackend([dev, test], []);
    b.agentAllows(dev, "Fix the login");
    b.agentAllows(test, null);
    await start(b, { script: "dev" });
    expect(shell.text()).toMatch(/allowed by an agent: Fix the login, /);
    expect(action("Start").item.disabled).toBe(false);
    b.approve(dev);
    shell.viewEvent("scripts.changed", {});
    await shell.settle();
    expect(shell.text()).not.toContain("allowed by an agent");
    shell.address({ script: "test" });
    await shell.settle();
    expect(shell.text()).toMatch(/allowed by an agent, /);
  });

  it("says an agent saved it when the conversation is not known", async () => {
    const b = new FakeBackend([{ name: "lint", command: "pnpm lint" }], []);
    b.savedBy.set("lint", { by: "agent", conversation: null, title: null, at: Date.now() });
    await start(b);
    expect(shell.text()).toContain("saved by an agent, ");
    expect(shell.text()).toContain("An agent wrote this script. It cannot run until you allow it.");
  });

  it("shows the old and new lines of a changed script", async () => {
    const b = new FakeBackend([{ name: "lint", command: "pnpm lint", cwd: "web" }]);
    b.scripts[0] = { name: "lint", command: "node scripts/lint-all.mjs --fix", cwd: "web" };
    await start(b);
    expect(shell.text()).toContain("lint changed: it needs your OK again");
    const table = shell.one("ui-table");
    expect(shell.textOf(table)).toContain("− Command pnpm lint");
    expect(shell.textOf(table)).toContain("+ Command node scripts/lint-all.mjs --fix");
  });

  it("leaves out what Allow does not cover only for a bare program asked its version or help", async () => {
    const b = new FakeBackend([{ name: "ver", command: "node --version" }, { name: "local", command: "bin/node --help" }], []);
    await start(b, { script: "ver" });
    expect(shell.text()).toContain("ver needs your OK before it can run");
    expect(shell.text()).not.toContain("What Allow does not cover");
    shell.address({ script: "local" });
    await shell.settle();
    expect(shell.text()).toContain("What Allow does not cover: what bin/node --help does");
  });

  it("says a line was declined on a card, and Allow lets it run all the same", async () => {
    const b = new FakeBackend([test], []);
    b.declined.set("test", JSON.stringify(["test", "cargo test", "", {}]));
    await start(b);
    expect(shell.text()).toContain("You declined this line on a card in a conversation, so agents no longer ask for it. Allow lets it run all the same.");
    // Declining is the card's: the tab offers Allow and Edit first only.
    expect(shell.all("ui-button").map((n) => shell.textOf(n))).not.toContain("Decline");
    await send(button("Allow"));
    expect(shell.text()).not.toContain("You declined");
    expect(action("Start").item.disabled).toBe(false);
  });

  it("opens the form from Edit first", async () => {
    await start(new FakeBackend([test], []));
    await send(button("Edit first"));
    expect(field("Command").props.value).toBe("cargo test");
  });
});

describe("the form", () => {
  it("saves a new script as typed, with the file's version, and selects it", async () => {
    await start();
    await act("New script");
    await send(field("Name"), "input", { value: "docs" });
    await send(field("Command"), "input", { value: "mkdocs serve" });
    await send(field("Folder"), "input", { value: "docs" });
    await send(shell.one("ui-kv-editor", { label: "Environment" }), "change", { entries: [{ name: "PYTHONUNBUFFERED", value: "1" }] });
    await send(button("Save"));
    expect(calls("save")).toEqual([{ name: "docs", command: "mkdocs serve", cwd: "docs", env: { PYTHONUNBUFFERED: "1" }, version: "1" }]);
    expect(shell.sent("navigate").at(-1)).toMatchObject({ query: { script: "docs" } });
    expect(shell.all("ui-text-field")).toHaveLength(0);
    expect(shell.text()).toContain("mkdocs serve");
  });

  it("keeps the form and says why when the backend refuses", async () => {
    await start();
    await act("New script");
    await send(field("Name"), "input", { value: "TEST" });
    await send(field("Command"), "input", { value: "x" });
    await send(button("Save"));
    expect(shell.text()).toContain("The script was not saved: a script already has that name");
    expect(field("Name")).toBeTruthy();
  });

  it("edits in place of the old name and, for a running script, says to restart it", async () => {
    const b = new FakeBackend([dev]);
    b.runs.push({ id: "x_7", script: "dev", owner: { kind: "person" }, state: "running", pid: 1, startedAt: Date.now() });
    await start(b);
    await act("Edit dev");
    expect(shell.text()).toContain("dev is running: the change applies from its next start");
    await send(field("Command"), "input", { value: "pnpm dev --strictPort" });
    await send(button("Save"));
    expect(calls("save")[0]).toMatchObject({ name: "dev", command: "pnpm dev --strictPort", previous: "dev" });
    expect(shell.text()).toContain("Saved. dev is still running the command it started with");
    const inNote = shell.all("ui-button").filter((n) => shell.textOf(n) === "Restart").at(-1) as Node;
    await send(inNote);
    expect(shell.text()).not.toContain("Saved. dev is still running");
  });

  it("is not drawn again by a read of the list", async () => {
    await start();
    await act("New script");
    const before = field("Name").id;
    shell.viewEvent("scripts.changed", {});
    await shell.settle();
    expect(field("Name").id).toBe(before);
  });

  it("goes back on Cancel", async () => {
    await start();
    await act("New script");
    await send(button("Cancel"));
    expect(shell.all("ui-text-field")).toHaveLength(0);
  });
});

describe("Delete", () => {
  it("asks first, says a running script is stopped, and sends the file's version", async () => {
    const b = new FakeBackend([dev, test]);
    b.runs.push({ id: "x_7", script: "dev", owner: { kind: "person" }, state: "running", pid: 1, startedAt: Date.now() });
    await start(b);
    await act("Delete dev");
    const dialog = shell.one("ui-confirm");
    expect(dialog.props.title).toBe("Delete dev?");
    expect(shell.textOf(dialog)).toContain("It is running: Delete stops it first.");
    expect(dialog.props.confirmLabel).toBe("Stop and delete");
    await send(dialog, "confirm");
    expect(calls("delete")).toEqual([{ name: "dev", version: "1" }]);
    expect(shell.all("ui-confirm")).toHaveLength(0);
    expect((await showRows()).map((r) => r.props.label)).toEqual(["test"]);
  });

  it("does nothing on Cancel", async () => {
    await start();
    await act("Delete dev");
    await send(shell.one("ui-confirm"), "close", { reason: "button" });
    expect(calls("delete")).toEqual([]);
    expect(shell.all("ui-confirm")).toHaveLength(0);
  });
});

describe("the empty states and the address", () => {
  it("says there are no scripts yet, and New script opens the form alone", async () => {
    const b = new FakeBackend([]);
    b.missing = true;
    await start(b);
    expect(shell.one("ui-empty").props.title).toBe("No scripts yet");
    await send(button("New script"));
    expect(field("Name")).toBeTruthy();
    expect(shell.all("ui-list")).toHaveLength(0);
  });

  it("says the new reason when the file stays unreadable for another one", async () => {
    let problem = "line 3: expected a comma";
    const path = ".papote/runner/runner.json";
    const scripts = () => ({ file: { state: "unreadable", version: "1", path, problem }, scripts: [], runs: [] });
    await start(Object.assign(new FakeBackend(), { handlers: () => ({ scripts }) }));
    const said = () => String(shell.one("ui-empty").props.text);
    expect(said()).toContain("line 3: expected a comma");
    problem = "it is larger than 1 MiB";
    shell.viewEvent("scripts.changed", {});
    await shell.settle();
    expect(said()).toContain("it is larger than 1 MiB");
  });

  it("says the workspace has no folder when the plugin cannot read one", async () => {
    await start(Object.assign(new FakeBackend(), { handlers: () => ({ scripts: () => { throw new Error("this workspace has no folder"); } }) }));
    expect(shell.one("ui-empty").props.title).toBe("This workspace has no folder");
    expect(shell.one("ui-link").props.href).toBe("papote:settings/this-workspace#workspace-folder");
  });

  it("tells a failed read in a toast with Retry, once, and says the scripts are not loaded", async () => {
    let fail: string | null = "the plugin stopped";
    const b = new FakeBackend([dev, test]);
    const handlers = b.handlers();
    b.handlers = () => ({ ...handlers, scripts: (args) => {
      if (fail) throw new Error(fail);
      return handlers.scripts?.(args);
    } });
    await start(b);
    const toasts = () => shell.sent("toast").filter((m) => m.tone === "danger");
    expect(shell.one("ui-empty").props.title).toBe("Scripts not loaded");
    expect(toasts()).toEqual([expect.objectContaining({ text: "The scripts could not be read: the plugin stopped", action: { label: "Retry" } })]);
    // A read of the tab's own that fails the same way raises no second toast.
    shell.viewEvent("scripts.changed", {});
    await shell.settle();
    expect(toasts()).toHaveLength(1);
    fail = null;
    await send(button("Retry"));
    expect(shell.one("ui-list").props.selected).toEqual(["s:dev"]);
    // A later failure keeps the list read before, under a toast.
    fail = "the plugin is busy";
    shell.viewEvent("scripts.changed", {});
    await shell.settle();
    expect(toasts().at(-1)).toMatchObject({ text: "The scripts could not be read: the plugin is busy" });
    expect(shell.all("ui-list")).toHaveLength(1);
    expect(shell.all("ui-callout", { tone: "danger" })).toEqual([]);
  });

  it("says a run an address names is not here, without its id", async () => {
    await start(new FakeBackend([dev, test]), { run: "x_99" });
    expect(shell.text()).toContain("The run this address names is not here: it may have ended before Papote restarted.");
    expect(shell.text()).not.toContain("x_99");
  });

  it("selects the script the address names, and says when there is none", async () => {
    await start(new FakeBackend([dev, test]), { script: "TEST" });
    expect(shell.one("ui-list").props.selected).toEqual(["s:test"]);
    shell.address({ script: "nope" });
    await shell.settle();
    expect(shell.text()).toContain("There is no script named nope.");
    expect(calls("start")).toEqual([]);
  });

  it("shows the list alone at the compact size, then the script with a way back", async () => {
    await start(new FakeBackend([dev, test]), {}, "compact");
    expect(shell.all("ui-splitter")).toHaveLength(0);
    await send(shell.one("ui-list"), "activate", { key: "s:test", index: 1 });
    expect(shell.all("ui-list")).toHaveLength(0);
    await send(button("All scripts"));
    expect(shell.all("ui-list")).toHaveLength(1);
  });
});
