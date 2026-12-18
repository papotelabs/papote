// @vitest-environment jsdom
// The end's link (state/conversationEnd.ts, ui/dock/EndSettled.tsx): the toast's action opens the
// pull request the end made, in the system browser; the inline form under a finish card shows the
// outcome and that link once its end returned one, and a result with no link is unchanged.

import type { ConversationEndResult } from "@bindings/ConversationEndResult";
import type { EndPlan } from "@bindings/EndPlan";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const fakes = vi.hoisted(() => ({
  request: vi.fn<(method: string, params: Record<string, unknown>) => Promise<unknown>>(),
  openExternal: vi.fn<(url: string) => Promise<string>>(() => Promise.resolve("browser")),
}));
vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  useConversation: () => () => ({ status: "loading", error: null, errorCode: null, data: undefined }),
}));
vi.mock("../src/state/external", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  openExternal: fakes.openExternal,
}));

const { InlineEnd } = await import("../src/ui/dock/EndDialog");
const { closeEnd, endOutcome, endSettledOf, endedToast, openEnd } = await import("../src/state/conversationEnd");
const { toasts } = await import("../src/state/toasts");
const { connection } = await import("../src/state/client");
vi.spyOn(connection, "request").mockImplementation(((method: string, params: Record<string, unknown>) => fakes.request(method, params)));

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
afterEach(() => {
  closeEnd();
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  for (const t of [...toasts.list]) toasts.dismiss(t.id);
  fakes.request.mockReset();
  fakes.openExternal.mockClear();
});

const url = "https://github.com/papotelabs/papote/pull/12";
const link = { title: "Pull request #12", url };
const pullRequest = { id: "pull-request", title: "End, push and open a pull request", icon: "git-pull-request" };
const result = (over: Partial<ConversationEndResult> = {}): ConversationEndResult =>
  ({ conversation: { id: "c" }, message: `Pull request #12 opened: ${url}`, link, ...over }) as ConversationEndResult;
const flush = async () => { for (let i = 0; i < 4; i++) await new Promise((r) => setTimeout(r, 0)); };
const views = () => toasts.list.flatMap((t) => (t.kind === "view" ? [{ id: t.id, ...t.view }] : []));

describe("endOutcome", () => {
  it("drops the link's address the message ends with", () => {
    expect(endOutcome(result())).toBe("Pull request #12 opened");
  });
  it("keeps a message that does not end with it, or has no link", () => {
    expect(endOutcome(result({ message: "Opened, see below" }))).toBe("Opened, see below");
    expect(endOutcome({ message: `Pushed: ${url}` })).toBe(`Pushed: ${url}`);
    expect(endOutcome({})).toBe("");
  });
});

describe("the end's toast", () => {
  it("with a link, offers it as its action, opened in the system browser", () => {
    endedToast(result());
    const [toast] = views();
    expect(toast).toMatchObject({ text: "Pull request #12 opened", tone: "success", action: "Pull request #12", href: url });
    if (toast === undefined) throw new Error("no toast");
    toasts.act(toast.id);
    expect(fakes.openExternal).toHaveBeenCalledWith(url);
    expect(views()).toEqual([]);
  });
  it("with a link and no words, still says the conversation ended", () => {
    endedToast(result({ message: undefined }));
    expect(views()[0]).toMatchObject({ text: "The conversation has ended.", action: "Pull request #12" });
  });
  it("without a link, is the message and warnings, with no action, as before", () => {
    endedToast(result({ link: undefined, message: "Merged into main", warnings: ["The branch was kept"] }));
    expect(views()[0]).toMatchObject({ text: "Merged into main\nThe branch was kept", tone: "warning", action: null });
    expect(views()[0]?.href).toBeUndefined();
  });
  it("without a link or words, shows nothing", () => {
    endedToast(result({ link: undefined, message: " " }));
    expect(views()).toEqual([]);
  });
});

describe("the inline form once ended", () => {
  const plan: EndPlan = { summary: "", warnings: [], blockers: [], options: [{ id: "title", title: "Title", kind: "text", value: "Add a fourth end" }] };
  function serve(end: ConversationEndResult): void {
    fakes.request.mockImplementation((method) => {
      if (method === "conversation.endPlan") return Promise.resolve({ plan });
      if (method === "conversation.end") return Promise.resolve(end);
      return Promise.reject(new Error(`unexpected ${method}`));
    });
  }
  async function endInline(end: ConversationEndResult): Promise<void> {
    serve(end);
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(InlineEnd, { card: "f1" }), host);
    openEnd({ conversation: "c", action: pullRequest, card: null, inline: "f1" });
    await flush();
    document.querySelector<HTMLButtonElement>('[data-end-inline] [data-action="end"]')?.click();
    await flush();
  }

  it("shows the outcome and a real link to what the end made", async () => {
    await endInline(result({ warnings: ["The worktree was kept"] }));
    expect(document.querySelector("[data-end-inline]")).toBeNull();
    const settled = document.querySelector<HTMLElement>("[data-end-settled]");
    expect(settled?.getAttribute("aria-label")).toBe("End, push and open a pull request: done");
    expect(settled?.querySelector("[data-end-outcome]")?.textContent).toBe("Pull request #12 opened");
    const a = settled?.querySelector<HTMLAnchorElement>("a[data-end-link]");
    expect(a?.getAttribute("href")).toBe(url);
    expect(a?.textContent).toContain("Pull request #12");
    expect(settled?.querySelector("[data-end-warnings]")?.textContent).toContain("The worktree was kept");
  });

  it("forgets it when a new end opens under the same card", async () => {
    await endInline(result({ message: undefined }));
    expect(document.querySelector("[data-end-outcome]")).toBeNull();
    expect(endSettledOf("f1")).not.toBeNull();
    openEnd({ conversation: "c", action: pullRequest, card: null, inline: "f1" });
    await flush();
    expect(endSettledOf("f1")).toBeNull();
    expect(document.querySelector("[data-end-settled]")).toBeNull();
    expect(document.querySelector("[data-end-inline]")).not.toBeNull();
  });

  it("with no link, goes as before", async () => {
    await endInline(result({ link: undefined, message: "Pushed to origin" }));
    expect(document.querySelector("[data-end-inline]")).toBeNull();
    expect(document.querySelector("[data-end-settled]")).toBeNull();
    expect(endSettledOf("f1")).toBeNull();
  });
});
