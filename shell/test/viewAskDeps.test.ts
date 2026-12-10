// @vitest-environment jsdom
// A view's asks bound to its workspace and plugin (state/viewAsks.ts): the shell sends them with
// the names it drew the view with, opens the proposed conversation, and relays `turn.ended` to the
// listeners of that workspace only, holding its topic while one listens.

import type { TurnEndedParams } from "@bindings/TurnEndedParams";
import { describe, expect, it, vi } from "vitest";

const h = vi.hoisted(() => ({
  requests: [] as { method: string; params: unknown }[],
  navigated: [] as string[],
  acquired: [] as string[],
  released: [] as string[],
  turnEnded: null as ((e: TurnEndedParams) => void) | null,
}));

vi.mock("../src/state/client", () => ({
  connection: {
    request: (method: string, params: unknown) => {
      h.requests.push({ method, params });
      return Promise.resolve(method === "conversation.propose" ? { conversation: "c_new" } : {});
    },
    onTurnEnded: (fn: (e: TurnEndedParams) => void) => { h.turnEnded = fn; return () => undefined; },
  },
  topics: {
    acquire: (topic: string) => {
      h.acquired.push(topic);
      return { state: { status: "loading" }, release: () => { h.released.push(topic); } };
    },
  },
}));
vi.mock("../src/state/router", () => ({
  framedWorkspace: () => null,
  navigate: (to: string) => { h.navigated.push(to); },
}));

const { viewAskDeps } = await import("../src/state/viewAsks");

describe("a view's asks, bound", () => {
  it("propose with the view's workspace and plugin, then open the new conversation", async () => {
    const deps = viewAskDeps("dev", "runner");
    await expect(deps.propose({ agent: "rust.writer", task: "Fix it" })).resolves.toEqual({ conversation: "c_new" });
    expect(h.requests.at(-1)).toEqual({ method: "conversation.propose", params: { workspace: "dev", plugin: "runner", agent: "rust.writer", task: "Fix it" } });
    expect(h.navigated.at(-1)).toBe("/w/dev?c=c_new");
  });

  it("notify with the view's workspace and plugin", async () => {
    await viewAskDeps("dev", "runner").notify({ title: "Done", action: { label: "Open", link: "/w/dev/runner" } });
    expect(h.requests.at(-1)).toEqual({ method: "plugin.notify", params: { workspace: "dev", plugin: "runner", title: "Done", action: { label: "Open", link: "/w/dev/runner" } } });
  });

  it("relay turn ends of the view's workspace alone, its topic held while one listens", () => {
    const heard = vi.fn();
    const stop = viewAskDeps("dev", "runner").watchTurns(heard);
    expect(h.acquired).toEqual(["workspace/dev"]);
    h.turnEnded?.({ workspace: "diet", conversation: "c_9", turn: "r_9", outcome: "completed" });
    h.turnEnded?.({ workspace: "dev", conversation: "c_1", turn: "r_1", outcome: "closed" });
    expect(heard.mock.calls).toEqual([[{ conversation: "c_1", outcome: "closed" }]]);
    stop();
    expect(h.released).toEqual(["workspace/dev"]);
  });
});
