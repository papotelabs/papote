// @vitest-environment jsdom
// The robot on the shell's state (ui/frame/Agents.tsx): the topic it reads by scope, the choice
// kept in localStorage, every workspace outside any, and one dropdown at a time with the bell.

import type { Conversation } from "@bindings/Conversation";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const topics = vi.hoisted((): { data: Record<string, Record<string, unknown>> } => ({ data: {} }));
vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  // Each topic answers the headers the test gave it; one it gave none is still loading.
  useTopic: (name: () => string | null) => () => {
    const conversations = topics.data[name() ?? ""];
    return conversations === undefined
      ? { status: "loading", error: null, errorCode: null, data: undefined }
      : { status: "ready", error: null, errorCode: null, data: { conversations } };
  },
}));

import { AGENTS_SCOPE_KEY, chooseAgentsScope } from "../src/state/agentsMenu";
import { bellOpen, setBellOpen } from "../src/state/notifications";
import { Agents } from "../src/ui/frame/Agents";
import { AGENT_ROWS } from "../src/ui/frame/AgentsList";
import { AGENTS_POP_ID } from "../src/ui/frame/AgentsMenu";
import { conversation } from "./runningFixtures";

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  topics.data = {};
  setBellOpen(false);
  chooseAgentsScope("workspace");
});

const byId = (rows: Conversation[]) => Object.fromEntries(rows.map((c) => [c.id, c]));

function mount(workspace: string | null) {
  const [slug, setSlug] = createSignal(workspace);
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(Agents, { get workspace() { return slug(); } }), host);
  const button = host.querySelector<HTMLButtonElement>('[data-action="open-agents"]');
  if (!button) throw new Error("the robot drew no button");
  const pop = () => document.getElementById(AGENTS_POP_ID);
  return {
    button,
    pop,
    setSlug,
    // The robot shows a dot, not a number: its count is in its name and `data-needs-you`.
    badge: () => (host.querySelector('[data-part="agents-need"]') ? button.dataset.needsYou ?? null : null),
    rows: () => [...(pop()?.querySelectorAll<HTMLElement>(AGENT_ROWS) ?? [])].map((r) => r.dataset.conversation),
    chip: (scope: string) => pop()?.querySelector<HTMLButtonElement>(`[data-scope="${scope}"]`) ?? null,
  };
}

/** Lets the overlay's frame (focus) and the effects run. */
async function drawn(): Promise<void> {
  await new Promise((resolve) => { requestAnimationFrame(() => { resolve(null); }); });
  await Promise.resolve();
}

describe("the robot on the shell's state", () => {
  it("reads the workspace's own headers by default, and every workspace's once the person chose so", async () => {
    topics.data = {
      "workspace/dev": byId([conversation("d1", "dev", "needs-you")]),
      conversations: byId([conversation("d1", "dev", "needs-you"), conversation("x1", "diet", "needs-you"), conversation("x2", "diet", "working")]),
    };
    const t = mount("dev");
    expect(t.badge()).toBe("1");
    t.button.click();
    await drawn();
    expect(t.rows()).toEqual(["d1"]);
    expect(t.chip("workspace")?.getAttribute("aria-pressed")).toBe("true");
    // No backend in this page: the list says it may be out of date.
    expect(t.pop()?.querySelector('[data-part="agents-offline"]')).not.toBeNull();

    t.chip("all")?.click();
    expect(localStorage.getItem(AGENTS_SCOPE_KEY)).toBe("all");
    expect(t.chip("all")?.getAttribute("aria-pressed")).toBe("true");
    expect(t.badge()).toBe("2");
    expect([...t.rows()].sort((a, b) => String(a).localeCompare(String(b)))).toEqual(["d1", "x1", "x2"]);

    t.chip("workspace")?.click();
    expect(localStorage.getItem(AGENTS_SCOPE_KEY)).toBe("workspace");
    expect(t.badge()).toBe("1");
  });

  it("shows every workspace outside any, with no toggle, and the workspace's again once in one", async () => {
    topics.data = {
      "workspace/dev": byId([conversation("d1", "dev", "needs-you")]),
      conversations: byId([conversation("d1", "dev", "needs-you"), conversation("x1", "diet", "needs-you")]),
    };
    const t = mount(null);
    expect(t.badge()).toBe("2");
    t.button.click();
    await drawn();
    expect(t.chip("all")).toBeNull();
    expect(t.rows()).toHaveLength(2);
    t.setSlug("dev");
    expect(t.badge()).toBe("1");
    expect(t.chip("workspace")?.getAttribute("aria-pressed")).toBe("true");
    // A workspace whose headers have not come yet: no count, and the list says it loads.
    t.setSlug("diet");
    expect(t.badge()).toBeNull();
    expect(t.pop()?.querySelector('[data-part="agents-loading"]')).not.toBeNull();
  });

  it("closes when the bell opens, and closes the bell when it opens", async () => {
    topics.data = { "workspace/dev": {} };
    const t = mount("dev");
    t.button.click();
    await drawn();
    expect(t.pop()).not.toBeNull();
    setBellOpen(true);
    await drawn();
    expect(t.pop()).toBeNull();
    t.button.click();
    await drawn();
    expect(bellOpen()).toBe(false);
    expect(t.pop()).not.toBeNull();
    t.button.click();
    await drawn();
    expect(t.pop()).toBeNull();
  });
});
