// @vitest-environment jsdom
// An interrupted conversation counts as one that needs you where the frame counts them: the pane
// bar's Conversations button and the phone's bottom bar, on Home (ui/Home.tsx) and in a workspace
// (ui/frame/WorkspaceView.tsx). The bars are replaced by stubs that print the count they are given.

import type { Conversation } from "@bindings/Conversation";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

interface Hoisted {
  conversations: Record<string, unknown>;
  snapshot: () => { workspace: { slug: string; name: string; settings: object }; conversations: Record<string, unknown> };
}
const h = vi.hoisted((): Hoisted => ({
  conversations: {},
  snapshot: () => ({ workspace: { slug: "dev", name: "Dev", settings: {} }, conversations: h.conversations }),
}));

vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  useConversations: () => () => ({ status: "ready", error: null, errorCode: null, data: { conversations: h.conversations } }),
  useWorkspace: () => () => ({ status: "ready", error: null, errorCode: null, data: h.snapshot() }),
}));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: { plugins: {} } }),
}));
vi.mock("../src/ui/frame/PanelChrome", () => ({
  ConversationsRail: (p: { needsYou: number }) => () => `rail:${String(p.needsYou)};`,
  PhoneTabbar: (p: { needsYou: number }) => () => `phone:${String(p.needsYou)};`,
  Splitter: () => null,
  collapseRight: () => undefined,
}));
vi.mock("../src/ui/frame/Layout", () => ({
  CONVERSATIONS_PANE: "",
  FrameShell: (p: { children: unknown }) => p.children,
  PageColumn: (p: { children: unknown }) => p.children,
}));
vi.mock("../src/ui/dock/Dock", () => ({ Dock: () => null, ConversationList: () => null }));
vi.mock("../src/ui/dock/FullConversation", () => ({ FullConversation: () => null }));
vi.mock("../src/ui/frame/TabsRail", () => ({ TabsRail: () => null }));
vi.mock("../src/ui/frame/WorkArea", () => ({ WorkArea: () => null }));
vi.mock("../src/ui/frame/StatusBar", () => ({ StatusBar: () => null }));
vi.mock("../src/ui/plugins/InjectPlace", () => ({ InjectPlace: () => null }));
vi.mock("../src/ui/plugins/Replaceable", () => ({ Replaceable: (p: { children: unknown }) => p.children }));

const { Home } = await import("../src/ui/Home");
const { WorkspaceView } = await import("../src/ui/frame/WorkspaceView");

const conv = (id: string, state: string, workspace: string | null) => ({
  id, workspace, state, title: id, tags: [], provider: "demo", model: "default", createdAt: 0, updatedAt: 0, messageCount: 1,
}) as unknown as Conversation;

const mixed = (workspace: string | null) => ({
  a: conv("a", "interrupted", workspace),
  b: conv("b", "needs-you", workspace),
  c: conv("c", "your-turn", workspace),
  d: conv("d", "working", workspace),
});

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; h.conversations = {}; });

function mount(view: () => unknown): string {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => view() as never, host);
  return host.textContent;
}

describe("the needs-you count of Home", () => {
  it("counts an interrupted conversation with those that need you, in the rail and the phone's bar", () => {
    h.conversations = mixed(null);
    expect(mount(() => createComponent(Home, { full: true }))).toBe("rail:2;phone:2;");
  });

  it("counts none when nothing waits", () => {
    h.conversations = { c: conv("c", "your-turn", null), d: conv("d", "done", null) };
    expect(mount(() => createComponent(Home, { full: true }))).toBe("rail:0;phone:0;");
  });
});

describe("the needs-you count of a workspace", () => {
  it("counts an interrupted conversation with those that need you, in the rail and the phone's bar", () => {
    h.conversations = mixed("dev");
    expect(mount(() => createComponent(WorkspaceView, { slug: "dev" }))).toBe("rail:2;phone:2;");
  });

  it("counts only an interrupted one when it is alone", () => {
    h.conversations = { a: conv("a", "interrupted", "dev"), c: conv("c", "your-turn", "dev") };
    expect(mount(() => createComponent(WorkspaceView, { slug: "dev" }))).toBe("rail:1;phone:1;");
  });
});
