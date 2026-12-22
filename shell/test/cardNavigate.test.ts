// @vitest-environment jsdom
// A plugin's card view (ui/cards/PluginCardView.tsx) may `navigate` with a `route`, as a pane and a
// status item do: a card's button opens the end dialog that way, through the shell key `end`
// (`papote:?c=<conversation>&end=<action>`), from the tab the person is on. Its `path` and `query`
// are a tab's alone and are ignored.

import type { Card } from "@bindings/Card";
import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { RuntimeDeps } from "../src/plugins/runtime";
import { FakeWorker } from "./fakes";

interface World {
  snapshot: PluginsSnapshot | undefined;
  /** The snapshot of the conversation `c_1`. */
  conversation: unknown;
  workers: FakeWorker[];
}
const world = vi.hoisted((): World => ({ snapshot: undefined, conversation: undefined, workers: [] }));

vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  workspaces: { status: "ready", error: null, list: [{ slug: "dev", name: "Development" }] },
  useConversation: (id: () => string | null) => () => ({ status: "ready", error: null, errorCode: null, data: id() === "c_1" ? world.conversation : undefined }),
}));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: world.snapshot }),
  viewDeps: (workspace: string): RuntimeDeps => ({
    load: () => Promise.resolve("// view"),
    spawn: () => { const worker = new FakeWorker(); world.workers.push(worker); return worker; },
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

const { PluginCardView } = await import("../src/ui/cards/PluginCardView");
const { navigate, endParam, conversationParam } = await import("../src/state/router");

function grant(plugin: string): PluginGrant {
  return { plugin, version: "1.0.0", permissions: {} as PluginGrant["permissions"], programPaths: {},
    programChecks: [], backend: "wasm", componentSha256: null, addedAt: 1, allowedTools: [], power: false };
}

/** A plugin (id `git`, whose tab the address names) that declares a view for its `panel` card. */
const demo: PluginView = {
  id: "git", name: "Git", version: "1.0.0", description: "", added: grant("git"), state: "running", keepAlive: false, error: null,
  keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], panes: [], commands: [],
  menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {},
  cards: [{ kind: "panel", view: "dist/views/panel.js" }],
};

/** A card of that kind, with plain data. */
const demoCard = {
  id: "k1", conversationId: "c_1", owner: "git", toolCallId: "call", turnId: "t", createdAt: 0, settledAt: null,
  kind: "panel", status: null, outcome: null, fallback: "A panel",
  data: { conversation: "c_1" },
} as unknown as Card;

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("IntersectionObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

const disposers: (() => void)[] = [];
afterEach(() => {
  for (const dispose of disposers.splice(0)) dispose();
  document.body.innerHTML = "";
  world.workers = [];
});

const flush = async () => { for (let i = 0; i < 8; i++) await new Promise((r) => setTimeout(r, 0)); };

function mount(component: () => JSX.Element): void {
  const host = document.createElement("div");
  document.body.append(host);
  disposers.push(render(component, host));
}

/** The plugin's card drawn in the workspace `dev`, on a tab with the conversation open; answers its view's worker. */
async function drawCard(): Promise<FakeWorker> {
  world.snapshot = { plugins: { git: demo } };
  world.conversation = {
    conversation: { id: "c_1", workspace: "dev", state: "your-turn" },
    cards: { k1: demoCard },
  };
  navigate("/w/dev/git?c=c_1", { exact: true });
  mount(() => createComponent(PluginCardView, { card: demoCard, workspace: "dev" }));
  await flush();
  const worker = world.workers[0];
  if (!worker) throw new Error("the card's view did not start");
  return worker;
}

/** What a card's button sends to open the end dialog through the shell key `end`. */
const PRESS_PUSH = { t: "navigate", route: "papote:?c=c_1&end=push" };

describe("a plugin's card view", () => {
  it("moves the address when its button navigates to the shell key end, keeping the tab shown", async () => {
    const worker = await drawCard();
    worker.emit(PRESS_PUSH);
    expect(endParam()).toBe("push");
    expect(conversationParam()).toBe("c_1");
    expect(location.pathname + location.search).toBe("/w/dev/git?c=c_1&end=push");
    expect(worker.posted.filter((m) => (m as { t: string }).t === "error")).toEqual([]);
  });

  it("ignores a path or a query, a tab's alone, and answers a route out of the app with bad-navigate", async () => {
    const worker = await drawCard();
    worker.emit({ t: "navigate", path: ["elsewhere"], query: { sel: "a" } });
    worker.emit({ t: "navigate", route: "https://evil.example/" });
    expect(location.pathname + location.search).toBe("/w/dev/git?c=c_1");
    expect(worker.posted.at(-1)).toMatchObject({ t: "error", code: "bad-navigate" });
  });
});
