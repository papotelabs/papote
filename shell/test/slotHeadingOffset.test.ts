// @vitest-environment jsdom
// A `ui-slot`'s `headingOffset` (plugins/slotHeading.ts): the slot's owner says on its node how
// deep the lent view's headings start, so a Dashboard panel titled `h3` holds `h4`s: the lent
// view's `ui-heading`s, and the titles of its empty and error states. Absent or invalid is 0, a
// conversation card keeps its 2, and nothing the lent view sends or is given changes it.

import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { ROOT_ID, SLOT_HEADING_OFFSET_MAX } from "@papote/plugin";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { RuntimeDeps } from "../src/plugins/runtime";
import { lentHeadingOffset, slotHeadingOffsetOf, viewHeadingOffset } from "../src/plugins/slotHeading";
import { FakeWorker } from "./fakes";

interface World {
  snapshot: PluginsSnapshot | undefined;
  workers: { plugin: string; worker: FakeWorker }[];
}
const world = vi.hoisted((): World => ({ snapshot: undefined, workers: [] }));

vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  workspaces: { status: "ready", error: null, list: [{ slug: "dev", name: "Development" }] },
}));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: world.snapshot }),
  viewDeps: (workspace: string, plugin: string): RuntimeDeps => ({
    load: () => Promise.resolve("// view"),
    spawn: () => { const worker = new FakeWorker(); world.workers.push({ plugin, worker }); return worker; },
    call: () => Promise.resolve(null),
    setTimer: () => 1,
    clearTimer: () => undefined,
    later: () => undefined,
    workspace,
  }),
  listenToViewEvents: () => () => undefined,
  reloadsOf: () => 0,
  forgetViews: () => undefined,
}));

const { RemoteView } = await import("../src/ui/plugins/RemoteView");

function grant(plugin: string): PluginGrant {
  return { plugin, version: "1.0.0", permissions: {} as PluginGrant["permissions"], programPaths: {},
    programChecks: [], backend: "wasm", componentSha256: null, addedAt: 1, allowedTools: [], power: false };
}

function pluginView(id: string, name: string, extra: Partial<PluginView>): PluginView {
  return {
    id, name, version: "1.0.0", description: "", added: grant(id), state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [], commands: [],
    menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {},
    ...extra,
  };
}

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("IntersectionObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  world.snapshot = {
    plugins: {
      dashboard: pluginView("dashboard", "Dashboard", { tabs: [{ id: "dashboard", title: "Dashboard", view: "views/dashboard.js" }] }),
      acme: pluginView("acme", "Acme", { slotViews: [{ slot: "dashboard.panel", id: "runs", title: "Runs", view: "views/panel.js" }] }),
    },
  };
});

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  world.workers = [];
});

/** The worker a plugin's view runs in, once it started. */
const workerOf = (plugin: string) => vi.waitFor(() => {
  const found = world.workers.find((w) => w.plugin === plugin)?.worker;
  if (!found) throw new Error(`${plugin}'s view did not start`);
  return found;
});

const node = (id: string, tag: string, props: Record<string, unknown>, children: unknown[] = []) => ({ id, kind: "element", tag, props, events: [], children });
const words = (id: string, data: string) => ({ id, kind: "text", data });

/** What a panel holds: a heading at the default level, one at level 3, a failed read and an empty state. */
const PANEL = [
  node("h", "ui-heading", {}, [words("ht", "Services")]),
  node("k", "ui-heading", { level: 3 }, [words("kt", "Incidents")]),
  node("e", "ui-error-state", { title: "Could not read the status" }),
  node("n", "ui-empty", { title: "No runs yet" }),
];

/** The headings drawn under `host`, as `tag text`. */
const headings = (host: HTMLElement) => [...host.querySelectorAll("h1,h2,h3,h4,h5,h6")].map((h) => `${h.tagName.toLowerCase()} ${h.textContent}`);
const levelsOf = (host: HTMLElement) => headings(host).map((h) => h.slice(0, 2));

/** The Dashboard's tab holding one `ui-slot` with `slotProps`, its lent panel drawn; answers both workers. */
async function drawPanel(slotProps: Record<string, unknown>) {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(RemoteView, {
    workspace: "dev", plugin: "dashboard", pluginName: "Dashboard", path: "views/dashboard.js", viewId: "dashboard", slot: "shell.tab",
    context: { tab: "dashboard", path: [], query: {} },
  }), host);
  const tab = await workerOf("dashboard");
  tab.emit({ t: "mutations", records: [{ op: "insert", parent: ROOT_ID, index: 0, node: node("s1", "ui-slot", { slot: "dashboard.panel", contribution: "acme.runs", context: { instance: "p_1" }, ...slotProps }) }] });
  const panel = await workerOf("acme");
  panel.emit({ t: "mutations", records: PANEL.map((n, index) => ({ op: "insert", parent: ROOT_ID, index, node: n })) });
  await vi.waitFor(() => { expect(headings(host)).toHaveLength(PANEL.length); });
  return { host, tab, panel };
}

describe("the offset a ui-slot's node says", () => {
  it("is an integer kept within 0 and the most, and 0 for anything else", () => {
    expect([0, 1, 2, 4].map(slotHeadingOffsetOf)).toEqual([0, 1, 2, 4]);
    expect([-1, -40, 5, 900].map(slotHeadingOffsetOf)).toEqual([0, 0, SLOT_HEADING_OFFSET_MAX, SLOT_HEADING_OFFSET_MAX]);
    for (const bad of [undefined, null, "2", 1.5, Number.NaN, Number.POSITIVE_INFINITY, true, [2], { valueOf: () => 2 }]) {
      expect(slotHeadingOffsetOf(bad)).toBe(0);
    }
  });

  it("counts on top of the owner's own offset, at most the most", () => {
    expect(lentHeadingOffset(0, 2)).toBe(2);
    expect(lentHeadingOffset(0, undefined)).toBe(0);
    expect(lentHeadingOffset(2, 1)).toBe(3);
    expect(lentHeadingOffset(2, undefined)).toBe(2);
    expect(lentHeadingOffset(3, 4)).toBe(SLOT_HEADING_OFFSET_MAX);
  });

  it("is a view's own where no slot says one: 2 in a conversation card, 0 elsewhere", () => {
    expect(viewHeadingOffset("conversation.card", undefined)).toBe(2);
    expect(["shell.tab", "shell.pane", "shell.viewer", "shell.widget", "dashboard.panel"].map((s) => viewHeadingOffset(s, undefined))).toEqual([0, 0, 0, 0, 0]);
    expect(viewHeadingOffset("dashboard.panel", 2)).toBe(2);
    expect(viewHeadingOffset("dashboard.panel", 9)).toBe(SLOT_HEADING_OFFSET_MAX);
  });
});

describe("a view lent in a ui-slot", () => {
  it("draws its headings and its error and empty states' titles under the owner's, with headingOffset 2", async () => {
    const { host } = await drawPanel({ headingOffset: 2 });
    expect(headings(host)).toEqual(["h4 Services", "h5 Incidents", "h4 Could not read the status", "h4 No runs yet"]);
  });

  it("draws them as written when the slot says nothing, or nothing that is an offset", async () => {
    for (const slotProps of [{}, { headingOffset: "2" }, { headingOffset: 1.5 }, { headingOffset: -3 }, { headingOffset: null }]) {
      const { host } = await drawPanel(slotProps);
      expect(levelsOf(host), JSON.stringify(slotProps)).toEqual(["h2", "h3", "h2", "h2"]);
      dispose?.();
      dispose = undefined;
      world.workers = [];
    }
  });

  it("never goes past h6, whatever the slot asks", async () => {
    const { host } = await drawPanel({ headingOffset: 40 });
    expect(levelsOf(host)).toEqual(["h6", "h6", "h6", "h6"]);
  });

  it("follows the owner's node when it changes, in the same worker", async () => {
    const { host, tab } = await drawPanel({ headingOffset: 2 });
    tab.emit({ t: "mutations", records: [{ op: "prop", id: "s1", name: "headingOffset", value: 1 }] });
    await vi.waitFor(() => { expect(levelsOf(host)).toEqual(["h3", "h4", "h3", "h3"]); });
    expect(world.workers.filter((w) => w.plugin === "acme")).toHaveLength(1);
  });

  it("is not told the offset, and changes it neither by its context nor by a record on the owner's node", async () => {
    const { host, panel } = await drawPanel({ headingOffset: 2, context: { instance: "p_1", headingOffset: 0, config: { headingOffset: 0 } } });
    expect(JSON.stringify(panel.posted.filter((m) => (m as { t: string }).t === "init"))).not.toContain('"headingOffset":2');
    expect(panel.posted[0]).not.toHaveProperty("headingOffset");
    expect(levelsOf(host)).toEqual(["h4", "h5", "h4", "h4"]);
    // The owner's node is not in the lent view's tree: a record naming it sets nothing.
    panel.emit({ t: "mutations", records: [{ op: "prop", id: "s1", name: "headingOffset", value: 0 }] });
    panel.emit({ t: "mutations", records: [{ op: "prop", id: ROOT_ID, name: "headingOffset", value: 0 }] });
    panel.emit({ t: "mutations", records: [{ op: "insert", parent: ROOT_ID, index: PANEL.length, node: node("z", "ui-heading", {}, [words("zt", "Later")]) }] });
    await vi.waitFor(() => { expect(headings(host)).toContain("h4 Later"); });
    expect(levelsOf(host).slice(0, PANEL.length)).toEqual(["h4", "h5", "h4", "h4"]);
  });

  it("is not raised by a context alone: the node's prop is the one place", async () => {
    const { host } = await drawPanel({ context: { instance: "p_1", headingOffset: 4 } });
    expect(levelsOf(host)).toEqual(["h2", "h3", "h2", "h2"]);
  });
});

describe("a conversation card", () => {
  it("keeps its offset of 2", async () => {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(RemoteView, {
      workspace: "dev", plugin: "acme", pluginName: "Acme", path: "views/card.js", viewId: "roll", slot: "conversation.card", context: {},
    }), host);
    const card = await workerOf("acme");
    card.emit({ t: "mutations", records: PANEL.map((n, index) => ({ op: "insert", parent: ROOT_ID, index, node: n })) });
    await vi.waitFor(() => { expect(headings(host)).toHaveLength(PANEL.length); });
    expect(levelsOf(host)).toEqual(["h4", "h5", "h4", "h4"]);
  });
});
