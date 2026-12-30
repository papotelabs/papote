// @vitest-environment jsdom
// An address that names nothing has one drawing (ui/brand/NotFound.tsx): a status in neutral
// colours with one way back, for an unknown workspace, `/c/<id>`, conversation in the panel and
// tab. It is told by the failure's code, never by its words; a read that failed for another reason
// stays a danger notice that says why. And Home's small words: the demo strip, the line of
// `/conversations` with no conversation open.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { codes } from "../src/api/rpc";

const h = vi.hoisted(() => {
  const topic: { status: string; error: string; errorCode: number | null; data: undefined } = { status: "error", error: "", errorCode: null, data: undefined };
  return { topic, find: () => Promise.resolve<string | null>(null), navigated: [] as string[] };
});
vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  useWorkspace: () => () => h.topic,
  useConversation: () => () => h.topic,
  workspaceOf: () => h.find(),
}));
vi.mock("../src/state/router", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/router")>()),
  route: () => ({ name: "workspace", slug: "test", tab: "nope", path: [] }),
  navigate: (to: string) => { h.navigated.push(to); },
}));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: { plugins: {} } }),
}));

const { TopicFailure } = await import("../src/state/workspaceOf");
const { Entry } = await import("../src/ui/App");
const { NotFound, namesNothing } = await import("../src/ui/brand/NotFound");
const { ConversationView } = await import("../src/ui/dock/ConversationView");
const { FullConversation } = await import("../src/ui/dock/FullConversation");
const { DemoStrip } = await import("../src/ui/dock/ProviderNotes");
const { WorkArea } = await import("../src/ui/frame/WorkArea");
const { WorkspaceView } = await import("../src/ui/frame/WorkspaceView");

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; h.navigated.length = 0; });

function mount(view: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => view() as never, host);
  return host;
}
const failing = (errorCode: number | null, error: string) => { h.topic = { status: "error", error, errorCode, data: undefined }; };
/** The not-found state of `name` in `host`: its words and where its way back leads. */
function notFound(host: HTMLElement, name: string): { role: string | null; title: string; line: string; back: string; href: string | null } | null {
  const el = host.querySelector(`[data-empty="not-found-${name}"]`);
  if (!el) return null;
  const back = el.querySelector('[data-action="not-found-back"]');
  return { role: el.getAttribute("role"), title: el.querySelector("h1, h2, h3")?.textContent ?? "", line: el.querySelector("p")?.textContent ?? "", back: back?.textContent ?? "", href: back?.getAttribute("href") ?? null };
}

describe("the not-found state", () => {
  it("is a status with a title, a line and a link back; or a button when it has no address to lead to", () => {
    const pressed = vi.fn();
    const host = mount(() => [
      createComponent(NotFound, { title: "Nothing lives at this address", line: "The address may be mistyped.", action: "Go to Home", href: "/", name: "address" }),
      createComponent(NotFound, { title: "Gone", action: "Back to the list", onAction: pressed, level: 3, area: "pane", name: "row" }),
    ]);
    expect(notFound(host, "address")).toEqual({ role: "status", title: "Nothing lives at this address", line: "The address may be mistyped.", back: "Go to Home", href: "/" });
    expect(host.querySelector('[data-empty="not-found-address"] a')?.tagName).toBe("A");
    expect(host.querySelector('[role="alert"]')).toBeNull();
    host.querySelector<HTMLElement>('[data-empty="not-found-row"] button')?.click();
    expect(pressed).toHaveBeenCalledTimes(1);
  });

  it("is told by the code: no such thing, or a name that could never be one", () => {
    expect([codes.notFound, codes.invalidParams].map(namesNothing)).toEqual([true, true]);
    expect([codes.internal, codes.disconnected, codes.timeout, null, undefined].map(namesNothing)).toEqual([false, false, false, false, false]);
  });

  it("stands for an unknown workspace; a workspace that could not be read is a danger notice with why", () => {
    failing(codes.notFound, "no such workspace: nope");
    const host = mount(() => createComponent(WorkspaceView, { slug: "nope" }));
    expect(notFound(host, "workspace")).toEqual({ role: "status", title: "There is no workspace “nope”", line: "It may have been deleted, or the address is mistyped.", back: "Go to Home", href: "/" });
    expect(host.querySelector("[data-view-error]")).toBeNull();
    dispose?.();
    failing(codes.internal, "the store is locked.");
    const failed = mount(() => createComponent(WorkspaceView, { slug: "test" }));
    expect(notFound(failed, "workspace")).toBeNull();
    const notice = failed.querySelector('[data-view-error="workspace"]');
    expect(notice?.getAttribute("role")).toBe("alert");
    expect(notice?.textContent).toBe("This workspace could not be opened: the store is locked. Go to Home");
    // Its page's one level-one heading, read by screen readers alone.
    expect([...failed.querySelectorAll("main h1.sr-only")].map((h1) => h1.textContent)).toEqual(["Workspace “test”"]);
  });

  it("stands for an unknown conversation in the panel, with a button back to the list", () => {
    failing(codes.notFound, "no such conversation");
    const host = mount(() => createComponent(ConversationView, { id: "c_gone", frame: null, full: false }));
    expect(notFound(host, "conversation")).toMatchObject({ role: "status", title: "This conversation does not exist", back: "Back to the list", href: null });
    host.querySelector<HTMLElement>('[data-action="not-found-back"]')?.click();
    expect(h.navigated).toHaveLength(1);
    dispose?.();
    failing(codes.timeout, "no answer");
    const failed = mount(() => createComponent(ConversationView, { id: "c_slow", frame: null, full: false }));
    expect(notFound(failed, "conversation")).toBeNull();
    expect(failed.querySelector('[data-view-error="conversation"]')?.textContent).toBe("This conversation could not be opened: no answer.");
  });

  it("stands for an unknown `/c/<id>` by the failure's code, whatever its words", async () => {
    for (const code of [codes.notFound, codes.invalidParams]) {
      h.find = () => Promise.reject(new TopicFailure("the words do not matter", code));
      const host = mount(() => createComponent(Entry, { conversation: "c_nope" }));
      await vi.waitFor(() => { expect(notFound(host, "conversation")).toMatchObject({ title: "This conversation does not exist", back: "Go to Home", href: "/" }); });
      dispose?.();
    }
    // Words that say "not found" under another code are a failure, as is an error that is no topic's.
    for (const failure of [new TopicFailure("No such conversation.", codes.internal), new Error("No such conversation.")]) {
      h.find = () => Promise.reject(failure);
      const host = mount(() => createComponent(Entry, { conversation: "c_1" }));
      await vi.waitFor(() => { expect(host.querySelector('[data-view-error="conversation"]')?.textContent).toBe("This conversation could not be opened: No such conversation. Go to Home"); });
      expect(notFound(host, "conversation")).toBeNull();
      dispose?.();
    }
    expect(h.navigated).toEqual([]);
  });

  it("is the page's one main landmark where the page draws none of its own", async () => {
    failing(codes.notFound, "no such workspace: nope");
    const host = mount(() => createComponent(WorkspaceView, { slug: "nope" }));
    expect(host.querySelectorAll("main")).toHaveLength(1);
    expect(host.querySelector("main [data-empty='not-found-workspace']")).not.toBeNull();
    dispose?.();
    h.find = () => Promise.reject(new TopicFailure("gone", codes.notFound));
    const entry = mount(() => createComponent(Entry, { conversation: "c_nope" }));
    await vi.waitFor(() => { expect(entry.querySelector("main [data-empty='not-found-conversation']")).not.toBeNull(); });
    expect(entry.querySelectorAll("main")).toHaveLength(1);
    dispose?.();
    // A tab not found sits in the work area's own main: no second one.
    expect(mount(() => createComponent(WorkArea, { slug: "test", name: "Test" })).querySelectorAll("main")).toHaveLength(1);
  });

  it("stands for an unknown tab, leading to the workspace's first tab", () => {
    const host = mount(() => createComponent(WorkArea, { slug: "test", name: "Test" }));
    expect(notFound(host, "tab")).toEqual({ role: "status", title: "There is no tab “nope” in this workspace", line: "Its plugin may have been removed, or the address is mistyped.", back: "Go to its first tab", href: "/w/test" });
  });
});

describe("Home's words", () => {
  it("the demo strip says it in one sentence, with a link to Settings' providers page and no command", () => {
    const host = mount(() => createComponent(DemoStrip, { provider: "demo" }));
    const strip = host.querySelector('[data-notice="demo"]');
    expect(strip?.textContent).toBe("Demo: no AI model is connected, so replies only repeat your message. Connect one in Settings › Agents & models › Providers.");
    expect(strip?.querySelector('[data-notice-link="providers"]')?.getAttribute("href")).toBe("/settings/agents/providers");
    expect(strip?.querySelector("code")).toBeNull();
    expect(strip?.textContent).not.toMatch(/--provider|PAPOTE_|papote-app/);
  });

  it("the page with no conversation open names the list's button as one piece that never splits", () => {
    const host = mount(() => createComponent(FullConversation, {}));
    const none = host.querySelector('[data-empty="no-conversation-open"]');
    expect(none?.querySelector("p")?.textContent).toBe("Pick one in the list, or start one with ＋ New.");
    const button = Array.from(none?.querySelectorAll("span") ?? []).find((s) => s.textContent === "＋ New");
    expect(button?.classList.contains("whitespace-nowrap")).toBe(true);
  });
});
