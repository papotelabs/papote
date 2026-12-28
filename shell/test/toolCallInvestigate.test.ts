// @vitest-environment jsdom
// Investigate and Explain on a conversation's tool calls (ui/dock/Blocks.tsx, CommandStep.tsx) and
// on a notice (ui/frame/EntryActions.tsx): offered on a failure only, with what the call or notice knew.

import type { NotificationParams } from "@bindings/NotificationParams";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { ToolResult } from "../src/state/command";

const startConversation = vi.hoisted(() => vi.fn<(workspace: string | null, text: string) => Promise<string>>(() => Promise.resolve("c_new")));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), startConversation }));
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate: () => undefined, framedWorkspace: () => "dev" }));

import { BlockView } from "../src/ui/dock/Blocks";
import type { TurnView } from "../src/ui/dock/TurnLines";
import { EntryActions, noticeContext } from "../src/ui/frame/EntryActions";

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; startConversation.mockClear(); });

function mount(draw: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(draw as () => Element, host);
  return host;
}
const flush = () => new Promise((r) => setTimeout(r, 0));
const sent = () => startConversation.mock.calls[0]?.[1] ?? "";
const investigate = (host: HTMLElement) => host.querySelector<HTMLButtonElement>('[data-action="investigate"]');

const result = (over: Partial<ToolResult>): ToolResult => ({ type: "toolResult", toolCallId: "call_1", content: "boom", isError: true, ...over });
const turn = { agent: () => "Claude", isHead: () => false, live: () => ({ kind: "idle" }), done: () => undefined } as unknown as TurnView;

function call(res: ToolResult | undefined, name = "git.status"): HTMLElement {
  const block = { type: "toolCall", id: "call_1", name, input: { path: "a" } } as never;
  return mount(() => createComponent(BlockView, { block, last: false, conversation: "c_1", resultOf: () => res, turn }));
}

describe("a tool call line", () => {
  it("offers Investigate and Explain on a failure, and tells the tool, its plugin and arguments", async () => {
    const host = call(result({ failure: "secretStoreLocked" }));
    expect(host.querySelector('[data-action="explain"]')).not.toBeNull();
    investigate(host)?.click();
    await flush();
    expect(sent()).toContain("boom");
    expect(sent()).toContain("- Tool: `git.status`");
    expect(sent()).toContain("- Plugin: `git`");
    expect(sent()).toContain("- Code: `secretStoreLocked`");
    expect(sent()).toContain('"path": "a"');
    expect(sent()).toContain("a failed tool call line");
  });

  it("offers Explain alone on a call that succeeded or has no result yet", () => {
    for (const res of [result({ isError: false }), undefined]) {
      const host = call(res);
      expect(investigate(host)).toBeNull();
      expect(host.querySelector('[data-action="explain"]')).not.toBeNull();
      dispose?.();
      document.body.innerHTML = "";
    }
  });
});

describe("a command's line", () => {
  const command = { argv: ["cargo", "test"], exitCode: null, output: "o_1" };

  it("offers Investigate when the command did not run, and Explain under it", async () => {
    const host = call(result({ command }), "papote.run_trimmed");
    expect(host.querySelector('[data-action="explain"]')).not.toBeNull();
    investigate(host)?.click();
    await flush();
    expect(sent()).toContain("a failed command line in the conversation");
    expect(sent()).toContain("- Tool: `papote.run_trimmed`");
  });

  it("offers no Investigate for a command that ran, whatever its exit code", () => {
    const host = call(result({ isError: false, command: { ...command, exitCode: 1 } }), "papote.run_trimmed");
    expect(investigate(host)).toBeNull();
  });
});

const notice = (over: Partial<NotificationParams>): NotificationParams => ({ kind: "notice", title: "Refused", at: 0, ...over }) as unknown as NotificationParams;

describe("noticeContext", () => {
  it("tells the words, the conversation, the plugin, the refusal and the surface", () => {
    const ctx = noticeContext(notice({
      body: "git asked for a file",
      conversation: "c_1",
      workspace: "dev",
      refused: { plugin: "git", resource: "file", target: "C:/a.txt", access: "write" },
    }), "toast");
    expect(ctx).toMatchObject({
      surface: "toast",
      message: "Refused\ngit asked for a file",
      conversation: { id: "c_1" },
      plugin: "git",
      code: "notice",
      details: { Workspace: "dev", Refused: "file C:/a.txt (write)" },
    });
  });

  it("tells a missing program and a locked store, and leaves out what is absent", () => {
    const ctx = noticeContext(notice({ programMissing: { plugin: "rust", program: "cargo", reason: "not found" }, secretStoreLocked: true }), "bell");
    expect(ctx.plugin).toBe("rust");
    expect(ctx.message).toBe("Refused");
    expect(ctx.details).toEqual({ "Missing program": "cargo: not found", "Secret store": "locked" });
    expect(ctx).not.toHaveProperty("conversation");
  });

  it("tells a refusal with no access as its resource and target alone", () => {
    const ctx = noticeContext(notice({ refused: { plugin: "git", resource: "network", target: "https://x.test" } }), "bell");
    expect(ctx.details).toEqual({ Refused: "network https://x.test" });
  });
});

describe("a notice's actions", () => {
  const draw = (entry: NotificationParams, opens?: boolean) => mount(() => createComponent(EntryActions, { entry, class: "acts", ...(opens === undefined ? {} : { opens }) }));

  it("offers Investigate on a notice, from the toast", async () => {
    const host = draw(notice({ title: "Refused" }));
    investigate(host)?.click();
    await flush();
    expect(sent()).toContain("a toast");
  });

  it("offers Investigate in the bell, naming the bell", async () => {
    const host = draw(notice({ title: "Refused" }), false);
    investigate(host)?.click();
    await flush();
    expect(sent()).toContain("a bell entry");
  });

  it("sends a refusal to the plugin's settings, then Activity, with no Investigate", () => {
    const host = draw(notice({ workspace: "dev", refused: { plugin: "gemini", resource: "program", target: "gemini" } }));
    expect([...host.querySelectorAll<HTMLElement>("button")].map((b) => b.dataset.action)).toEqual(["entry-plugin-settings", "entry-activity"]);
    // No workspace lists the plugin here: its id stands for its name.
    expect(host.querySelector("[data-action=entry-plugin-settings]")?.textContent).toBe("Open gemini settings");
  });

  it("offers none on another kind of entry", () => {
    expect(investigate(draw(notice({ kind: "turn-finished" })))).toBeNull();
  });
});
