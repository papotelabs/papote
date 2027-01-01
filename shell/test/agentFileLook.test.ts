// @vitest-environment jsdom
// An agent's avatar wears what its file sets (AgentEntry's `icon` and `color`, ui/brand/agentLook.ts),
// read from the workspace's agents topic (state/agentsTopic.ts): one subscription per workspace however
// many avatars, none for a null workspace, the name's rule until the list arrives, for an agent not in
// it and on another workspace; a change of the file redraws every avatar. An icon from the lazy Lucide
// library draws at every size; one Lucide lacks gives way to the name's icon. The real topics run
// here, over a fake transport; only the hook that hands a view its topic is the test's.

import type { AgentEntry } from "@bindings/AgentEntry";
import { createComponent, createSignal, For } from "solid-js";
import { insert, render } from "solid-js/web";
import { afterAll, afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Topics } from "../src/api/topics";
import { useTopicOf } from "../src/state/useTopic";
import { lucideDrawings } from "../src/ui/lib/lucide/library";
import { FakeTransport } from "./fakes";

const h = vi.hoisted(() => ({ topics: undefined as unknown as Topics }));
vi.mock("../src/state/client", () => ({ useTopic: <T,>(name: () => string | null) => useTopicOf<T>(h.topics, name) }));
vi.mock("../src/state/plugins", () => ({ usePlugins: () => () => ({ data: { plugins: { wiki: { mark: { colouring: "fig", pieces: [] } } } } }) }));

const { AgentAvatar } = await import("../src/ui/brand/Avatar");
const { fileLookOf } = await import("../src/state/agentsTopic");

const entry = (name: string, extra: Partial<AgentEntry> = {}): AgentEntry => ({
  name, description: "", origin: { kind: "workspace" }, disallowedTools: [], ignored: [], unmappedTools: [], ...extra,
});
const ROCKET = "M4.5 16.5c-1.5 1.26-2 5-2 5";

let transport: FakeTransport;
let dispose: (() => void) | undefined;
beforeEach(() => {
  transport = new FakeTransport();
  h.topics = new Topics(transport, (fn) => { fn(); });
  lucideDrawings.reset(() => Promise.resolve(JSON.stringify({ version: "t", icons: { rocket: [ROCKET] }, aliases: {} })));
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });
afterAll(() => { lucideDrawings.reset(); });

function mount(draw: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => draw() as Element, host);
  return host;
}

const subs = () => transport.of("sub").map((c) => (c.params as { topic: string }).topic);
const avatarOf = (host: HTMLElement, name: string) => host.querySelector<HTMLElement>(`[data-name="${name}"] [data-avatar='agent']`);
const answer = (topic: string, agents: AgentEntry[]) => {
  const call = transport.of("sub").find((c) => (c.params as { topic: string }).topic === topic);
  call?.resolve({ topic, seq: 1, snapshot: { agents } });
};

/** Avatars of `names`, each in a span naming it, in workspace `ws()` and at `size`. */
function avatars(names: readonly string[], ws: () => string | null, size: 16 | 24 | 40 = 24): HTMLElement {
  return mount(() => createComponent(For, {
    each: names,
    children: (name: string) => {
      const span = document.createElement("span");
      span.dataset["name"] = name;
      insert(span, () => createComponent(AgentAvatar, { name, size, get workspace() { return ws(); } }));
      return span;
    },
  }));
}

describe("an agent's avatar from its file", () => {
  it("subscribes once per workspace, keeps the name's rule until the list arrives, then wears the file's icon and colour", async () => {
    const names = ["cook", "wiki.writer", "baker", "assistant", ...Array.from({ length: 20 }, (_, i) => `helper-${i}`)];
    const host = avatars(names, () => "dev");
    expect(subs()).toEqual(["workspace/dev/agents"]);
    expect(avatarOf(host, "cook")?.dataset["colouring"]).toBe("neutral");
    expect(avatarOf(host, "cook")?.querySelector("svg")?.dataset["icon"]).toBe("bot");

    answer("workspace/dev/agents", [entry("cook", { icon: "rocket", color: "iris" }), entry("wiki.writer", { color: "sage" }), entry("baker", { icon: "pencil" })]);
    await vi.waitFor(() => { expect(avatarOf(host, "cook")?.dataset["colouring"]).toBe("iris"); });
    await vi.waitFor(() => { expect(avatarOf(host, "cook")?.querySelector("svg path")?.getAttribute("d")).toBe(ROCKET); });
    // Each field on its own: the colour alone keeps the role's icon and the badge's field; the icon alone keeps the colour.
    const wiki = avatarOf(host, "wiki.writer");
    expect([wiki?.dataset["colouring"], wiki?.dataset["plugin"], wiki?.querySelector("svg")?.dataset["icon"]]).toEqual(["sage", "wiki", "pencil"]);
    expect([avatarOf(host, "baker")?.dataset["colouring"], avatarOf(host, "baker")?.querySelector("svg")?.dataset["icon"]]).toEqual(["neutral", "pencil"]);
    expect(avatarOf(host, "assistant")?.dataset["colouring"]).toBe("papote");
    expect(subs()).toEqual(["workspace/dev/agents"]);
  });

  it("follows a change of the file with no reload, and goes back to the name's rule for an agent no longer listed", async () => {
    const host = avatars(["cook", "baker"], () => "dev");
    answer("workspace/dev/agents", [entry("cook", { color: "iris" }), entry("baker", { color: "fig" })]);
    await vi.waitFor(() => { expect(avatarOf(host, "cook")?.dataset["colouring"]).toBe("iris"); });
    transport.push({ topic: "workspace/dev/agents", seq: 2, ops: [{ op: "set", path: ["agents"], value: [entry("cook", { color: "honey" })] }] });
    await vi.waitFor(() => { expect(avatarOf(host, "cook")?.dataset["colouring"]).toBe("honey"); });
    expect(avatarOf(host, "baker")?.dataset["colouring"]).toBe("neutral");
  });

  it("asks nothing for a null workspace, and drops the last workspace's looks on a switch", async () => {
    const [ws, setWs] = createSignal<string | null>(null);
    const host = avatars(["cook"], ws);
    expect(transport.calls).toEqual([]);
    setWs("dev");
    answer("workspace/dev/agents", [entry("cook", { color: "iris" })]);
    await vi.waitFor(() => { expect(avatarOf(host, "cook")?.dataset["colouring"]).toBe("iris"); });
    setWs("home");
    expect(subs()).toEqual(["workspace/dev/agents", "workspace/home/agents"]);
    expect(avatarOf(host, "cook")?.dataset["colouring"]).toBe("neutral");
    answer("workspace/home/agents", [entry("cook", { color: "lagoon" })]);
    await vi.waitFor(() => { expect(avatarOf(host, "cook")?.dataset["colouring"]).toBe("lagoon"); });
  });

  it("draws a library icon at every size, and the name's icon for one Lucide lacks once the library has loaded", async () => {
    for (const size of [16, 40] as const) {
      const host = avatars(["cook", "rust.tester"], () => "dev", size);
      answer("workspace/dev/agents", [entry("cook", { icon: "rocket" }), entry("rust.tester", { icon: "no-such-icon" })]);
      await vi.waitFor(() => { expect(avatarOf(host, "cook")?.querySelector("svg path")?.getAttribute("d")).toBe(ROCKET); });
      expect(avatarOf(host, "rust.tester")?.querySelector("svg")?.dataset["icon"]).toBe("flask-conical");
      dispose?.();
      dispose = undefined;
      transport = new FakeTransport();
      h.topics = new Topics(transport, (fn) => { fn(); });
    }
  });
});

describe("fileLookOf", () => {
  it("is null with no list, for a name not in it, or a file that sets neither", () => {
    expect(fileLookOf(undefined, "cook")).toBeNull();
    expect(fileLookOf([entry("baker", { color: "fig" })], "cook")).toBeNull();
    expect(fileLookOf([entry("cook")], "cook")).toBeNull();
    expect(fileLookOf([entry("cook", { icon: "rocket" })], "cook")).toEqual({ icon: "rocket", color: undefined });
  });
});
