// @vitest-environment jsdom
// Avatars drawn (ui/brand/Avatar.tsx): an agent's bubble wears its role's Lucide icon in its field's
// strong colouring (agentLook.ts), the plugin-mark badge from 32 px on a plugin's own agents only, and no
// role glyph; the Assistant keeps Papote's "o"; a workspace's initial and a plugin's `ui-avatar`
// (NameAvatar) keep their pale hashed tile as before.

import type { PluginMark } from "@bindings/PluginMark";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { MarkedPlugins } from "../src/ui/brand/agentLook";

const MARK = (colouring: PluginMark["colouring"]): PluginMark => ({ colouring, pieces: [{ tone: "ink", points: [[0, 0], [16, 0], [8, 16]] }] });
const PLUGINS: MarkedPlugins = { rust: { mark: MARK("honey") }, typescript: { mark: MARK("lagoon") }, wiki: { mark: MARK("fig") } };

vi.mock("../src/state/plugins", () => ({
  usePlugins: (slug: () => string | null) => () => ({ data: slug() === null ? undefined : { plugins: PLUGINS } }),
}));

const { AgentAvatar, NameAvatar, WorkspaceAvatar } = await import("../src/ui/brand/Avatar");
const { ASSISTANT } = await import("../src/state/pame");
const { agentIconOf, colouringOf, initialOf } = await import("../src/ui/brand/avatarFace");
const { AGENT_PAINT, AVATAR_SHAPE, AVATAR_SOFT } = await import("../src/ui/brand/avatarLook");

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function mount(draw: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => draw() as Element, host);
  return host;
}

function agent(name: string, size: 16 | 24 | 32 | 40 = 24, workspace: string | null = "dev"): HTMLElement {
  const host = mount(() => createComponent(AgentAvatar, { name, size, workspace }));
  const el = host.querySelector<HTMLElement>("[data-avatar='agent']");
  if (!el) throw new Error(`no avatar for ${name}`);
  return el;
}

describe("an agent's avatar", () => {
  it("wears its role's icon in its field's strong colouring", () => {
    const ts = agent("ts-engineer");
    expect(ts.dataset["colouring"]).toBe("lagoon");
    expect(ts.dataset["plugin"]).toBe("typescript");
    expect(ts.className).toContain(AGENT_PAINT.lagoon);
    const icon = ts.querySelector("svg");
    expect(icon?.dataset["icon"]).toBe("hard-hat");
    expect(icon?.getAttribute("class")).toMatch(/inline-\[75%\].*stroke-2.*text-\(--av-pair\)/);
    expect(icon?.getAttribute("class")).not.toMatch(/\bsico\b/);
    expect(ts.querySelector("polygon")).toBeNull();
    expect(agent("typescript.writer").dataset["colouring"]).toBe("lagoon");
  });

  it("dresses Rust's agents in sage, and an agent with no field in the neutral grey", () => {
    expect(agent("rust.debugger").dataset["colouring"]).toBe("sage");
    for (const name of ["plugin-writer", "ux-designer", "diet-planner"]) {
      const el = agent(name);
      expect(el.dataset["colouring"], name).toBe("neutral");
      expect(el.className).toContain(AGENT_PAINT.neutral);
      expect(el.dataset["plugin"]).toBeUndefined();
      dispose?.();
    }
    expect(agent("rust.writer", 24, null).dataset["colouring"]).toBe("neutral");
  });

  it("carries the plugin-mark badge from 32 px, on a plugin's own agents only", () => {
    expect(agent("wiki.writer", 24).querySelector("[data-avatar-badge]")).toBeNull();
    const big = agent("wiki.writer", 32);
    expect(big.querySelector("[data-avatar-badge] polygon")).not.toBeNull();
    expect(big.querySelector("svg[data-icon='pencil']")).not.toBeNull();
    expect(agent("papote-wiki-writer", 40).querySelector("[data-avatar-badge]")).toBeNull();
  });

  it("leaves the role icon its own size: the bubble does not stretch its drawing, as a workspace's tile does", () => {
    const stretch = "[&>svg]:inline-full";
    expect(AVATAR_SHAPE.workspace).toContain(stretch);
    const small = agent("wiki.writer", 24);
    expect(small.className).not.toContain(stretch);
    const bubble = agent("wiki.writer", 40).querySelector("svg[data-icon='pencil']")?.parentElement;
    expect(bubble?.className).not.toContain(stretch);
  });

  it("keeps Papote's \"o\" for the Assistant", () => {
    const el = agent(ASSISTANT, 16);
    expect(el.dataset["colouring"]).toBe("papote");
    expect(el.querySelector("svg[data-icon]")).toBeNull();
  });
});

describe("a workspace's and a ui-avatar's tile", () => {
  it("keeps the initial on the pale colouring its slug picks", () => {
    const host = mount(() => createComponent(WorkspaceAvatar, { slug: "diet-planner", avatar: null, size: 24 }));
    const el = host.querySelector<HTMLElement>("[data-avatar='workspace']");
    expect(el?.dataset["colouring"]).toBe(colouringOf("diet-planner"));
    expect(el?.className).toContain(AVATAR_SOFT[colouringOf("diet-planner")]);
    expect(el?.querySelector("[data-initial]")?.getAttribute("data-initial")).toBe(initialOf("diet-planner"));
  });

  it("keeps a ui-avatar's hashed pale bubble and its dotted role icon, whatever plugins the workspace has", () => {
    for (const name of ["rust.writer", "ts-engineer", "cook"]) {
      const host = mount(() => createComponent(NameAvatar, { name, shape: "circle", size: 24 }));
      const el = host.querySelector<HTMLElement>("[data-avatar='agent']");
      expect(el?.dataset["colouring"], name).toBe(colouringOf(name));
      expect(el?.className).toContain(AVATAR_SOFT[colouringOf(name)]);
      expect(el?.querySelector("svg")?.dataset["icon"]).toBe(agentIconOf(name));
      dispose?.();
    }
    const square = mount(() => createComponent(NameAvatar, { name: "Sample C", shape: "square", size: 24 }));
    expect(square.querySelector("[data-avatar='workspace'] [data-initial]")?.getAttribute("data-initial")).toBe("S");
  });
});
