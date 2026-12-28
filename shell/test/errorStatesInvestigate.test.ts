// @vitest-environment jsdom
// Investigate beside more error states: a toast of a view and of the app, a notification card whose
// press failed, a plugin view that failed, a refused install, and the message builder's edges.

import type { Card } from "@bindings/Card";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const startConversation = vi.hoisted(() => vi.fn<(workspace: string | null, text: string) => Promise<string>>(() => Promise.resolve("c_new")));
const answerCard = vi.hoisted(() => vi.fn<(id: string, answer: unknown) => Promise<void>>(() => Promise.reject(new Error("the server is gone"))));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), startConversation, answerCard }));
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate: () => undefined, framedWorkspace: () => "dev" }));

import { buildInvestigateMessage } from "../src/state/investigate";
import { toasts } from "../src/state/toasts";
import { CardView } from "../src/ui/cards/CardView";
import { Toasts } from "../src/ui/frame/Toasts";
import { ViewFailed } from "../src/ui/plugins/ViewFailed";
import { SourceRefused } from "../src/ui/settings/SourceInstallParts";

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; startConversation.mockClear(); answerCard.mockClear(); });

function mount(draw: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(draw as () => Element, host);
  return host;
}
const flush = () => new Promise((r) => setTimeout(r, 0));
const buttons = (root: ParentNode) => Array.from(root.querySelectorAll<HTMLButtonElement>('[data-action="investigate"]'));
/** Presses the last Investigate under `root` and answers the message it sent. */
async function investigated(root: ParentNode): Promise<string> {
  buttons(root).at(-1)?.click();
  await flush();
  expect(startConversation).toHaveBeenCalledTimes(1);
  return startConversation.mock.calls[0]?.[1] ?? "";
}

describe("a toast", () => {
  it("a view's failure that carries its cause investigates with its text, the cause and where it is from", async () => {
    const host = mount(() => createComponent(Toasts, {}));
    const id = toasts.pushView({}, null, "Dice", { text: "The roll failed", tone: "danger", cause: "dice: exit 2" }, null);
    const text = await investigated(host);
    toasts.dismiss(id);
    expect(text).toContain("The roll failed");
    expect(text).toContain("- From: Dice");
    expect(text).toContain("- Cause: dice: exit 2");
  });

  it("a calm toast, a danger one without a cause and a cause on a calm one offer none", () => {
    const host = mount(() => createComponent(Toasts, {}));
    const ids = [
      toasts.pushView({}, null, "Dice", { text: "Rolled a 6" }, null),
      toasts.pushView({}, null, "Dice", { text: "Give the roll a name", tone: "danger" }, null),
      toasts.pushView({}, null, "Dice", { text: "Rolled a 6", tone: "success", cause: "none" }, null),
    ];
    expect(buttons(host)).toHaveLength(0);
    for (const id of ids) toasts.dismiss(id);
  });

  it("the app's danger toast investigates with its title and detail", async () => {
    const host = mount(() => createComponent(Toasts, {}));
    const id = toasts.pushApp({}, "rebuild", { title: "The rebuild failed", detail: "error[E0432]", tone: "danger" }, null);
    const text = await investigated(host);
    toasts.dismiss(id);
    expect(text).toContain("The rebuild failed\nerror[E0432]");
  });
});

describe("a notification card whose press could not be recorded", () => {
  const notification = (): Card => ({
    id: "n1", conversationId: "c_1", owner: "papote", toolCallId: null, turnId: "t", createdAt: 0, settledAt: null,
    kind: "notification", status: null, outcome: null, fallback: "",
    data: { title: "Conversation prepared", body: "Review it", action: { label: "Open conversation", link: "/w/dev?c=c_prepared" } },
  });
  const press = async (host: HTMLElement) => {
    host.querySelector<HTMLButtonElement>('[data-action="notify-action"]')?.click();
    await flush();
    await flush();
  };

  it("investigates with the failure, the card, the button and the conversation", async () => {
    const host = mount(() => createComponent(CardView, { card: notification(), settings: null, workspace: "dev" }));
    await press(host);
    expect(answerCard).toHaveBeenCalledTimes(1);
    const text = await investigated(host);
    expect(text).toContain("the server is gone");
    expect(text).toContain("- Code: `route`");
    expect(text).toContain("- Card kind: notification");
    expect(text).toContain("- Title: Conversation prepared");
    expect(text).toContain("- Button: Open conversation");
    expect(text).toContain("- Conversation: c_1");
    expect(text).not.toContain("- Plugin:");
  });

  it("offers none before anything failed", () => {
    const host = mount(() => createComponent(CardView, { card: notification(), settings: null, workspace: "dev" }));
    expect(buttons(host)).toHaveLength(0);
  });
});

describe("a plugin view that failed", () => {
  it("investigates with the plugin's name, reason, id and view", async () => {
    const host = mount(() => createComponent(ViewFailed, { pluginName: "Git", reason: "worker died", plugin: "git", view: "tab:changes", onReload: () => undefined }));
    const text = await investigated(host);
    expect(text).toContain("Git's view failed: worker died");
    expect(text).toContain("`git`");
    expect(text).toContain("- Plugin name: Git");
    expect(text).toContain("- View: tab:changes");
  });

  it("leaves out the plugin and the view when unknown", async () => {
    const host = mount(() => createComponent(ViewFailed, { pluginName: "Git", reason: "worker died", compact: true, onReload: () => undefined }));
    const text = await investigated(host);
    expect(text).not.toContain("- Plugin:");
    expect(text).not.toContain("- View:");
  });
});

describe("a refused download", () => {
  it("investigates with the heading and the refusal", async () => {
    const host = mount(() => createComponent(SourceRefused, {
      name: "Rust", source: "gone", refusal: null, unknownSource: true, message: "", children: "Back",
    }));
    const text = await investigated(host);
    expect(text).toContain("- Page or section: Install from a marketplace source");
    expect(text).not.toContain("- Refusal:");
  });
});

describe("the Investigate button while a start is under way", () => {
  it("ignores a second press", async () => {
    let finish: (id: string) => void = () => undefined;
    startConversation.mockImplementationOnce(() => new Promise<string>((resolve) => { finish = resolve; }));
    const host = mount(() => createComponent(ViewFailed, { pluginName: "Git", reason: "x", onReload: () => undefined }));
    const [button] = buttons(host);
    button?.click();
    button?.click();
    finish("c_new");
    await flush();
    expect(startConversation).toHaveBeenCalledTimes(1);
  });
});

describe("the investigation message", () => {
  const base = { surface: "settings", message: "boom", at: "2026-12-18T10:00:00.000Z" } as const;

  it("puts a detail on one line", () => {
    const text = buildInvestigateMessage({ ...base, details: { Path: "a \n\n b", Lines: "first\n  second  \nthird", Trail: "end\n" } });
    expect(text).toContain("- Path: a b\n");
    expect(text).toContain("- Lines: first second third\n");
    expect(text).toContain("- Trail: end \n");
  });

  it("keeps a one-line detail as it is", () => {
    expect(buildInvestigateMessage({ ...base, details: { Path: "C:/a b" } })).toContain("- Path: C:/a b\n");
  });

  it("writes a plugin id holding backticks as safe inline code", () => {
    expect(buildInvestigateMessage({ ...base, plugin: "a`b" })).toContain("- Plugin: `` a`b ``");
  });

  it("gives arguments JSON cannot write as text", () => {
    const loop: Record<string, unknown> = {};
    loop.self = loop;
    for (const args of [loop, () => 1]) {
      const text = buildInvestigateMessage({ ...base, tool: { name: "git.status", args } });
      expect(text).toContain("`git.status`");
      expect(text).toMatch(/```text\n[\s\S]+\n```\n$/);
    }
  });
});
