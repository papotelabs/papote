// @vitest-environment jsdom
// The end's link (state/conversationEnd.ts): the toast's action opens the pull request the end
// made, in the system browser; a result with no link is a plain toast.

import type { ConversationEndResult } from "@bindings/ConversationEndResult";
import { afterEach, describe, expect, it, vi } from "vitest";

const fakes = vi.hoisted(() => ({
  openExternal: vi.fn<(url: string) => Promise<string>>(() => Promise.resolve("browser")),
}));
vi.mock("../src/state/external", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  openExternal: fakes.openExternal,
}));

const { endOutcome, endedToast } = await import("../src/state/conversationEnd");
const { toasts } = await import("../src/state/toasts");

afterEach(() => {
  for (const t of [...toasts.list]) toasts.dismiss(t.id);
  fakes.openExternal.mockClear();
});

const url = "https://github.com/papotelabs/papote/pull/12";
const link = { title: "Pull request #12", url };
const result = (over: Partial<ConversationEndResult> = {}): ConversationEndResult =>
  ({ conversation: { id: "c" }, message: `Pull request #12 opened: ${url}`, link, ...over }) as ConversationEndResult;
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
