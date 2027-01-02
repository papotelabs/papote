// @vitest-environment jsdom
// An end action that ends at once (state/endNow.ts): chosen from a menu or a card, an `immediate`
// action (Git's discard) runs `conversation.end` with no options, no plan and no dialog; its menu
// item has no "…"; a second choice while it runs does nothing; its answer is the end's toast and
// a refusal an error toast in the plugin's words, the conversation left as it was. Any other
// action still opens the dialog. Drawn under its safe title ("End and clean up", from a check up
// to 15 s old), it ends with `onlyIfNothingLost`, the plugin's `would-lose` refusal taken as work
// found; through a card, whose options the core checks, the plan is asked again first.

import type { EndAction } from "@bindings/EndAction";
import { afterEach, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { connection } from "../src/state/client";
import { closeEnd, endRequest } from "../src/state/conversationEnd";
import { chooseEnd, drawnAsSafe, endingNow, resetEndNow } from "../src/state/endNow";
import { endLoses, noteEndLoses, resetEndSafety, shownEnd } from "../src/state/endSafety";
import { toasts } from "../src/state/toasts";
import { endItem } from "../src/ui/dock/dockMenus";

const discard: EndAction = { id: "discard", title: "End and discard", danger: true, immediate: true, safeTitle: "End and clean up" };
const merge: EndAction = { id: "merge", title: "End and merge" };

const views = () => toasts.list.flatMap((t) => (t.kind === "view" ? [t.view] : []));

/** `conversation.end`, held until `settle` is called. */
function holdEnd() {
  let settle: (outcome: () => Promise<unknown>) => void = () => undefined;
  const request = vi.spyOn(connection, "request").mockImplementation((method) => {
    if (method !== "conversation.end") return Promise.reject(new Error(`unexpected ${method}`));
    return new Promise((resolve, reject) => { settle = (outcome) => { outcome().then(resolve, reject); }; });
  });
  return { request, settle: (outcome: () => Promise<unknown>) => { settle(outcome); } };
}

afterEach(() => {
  vi.restoreAllMocks();
  closeEnd();
  resetEndNow();
  resetEndSafety();
  for (const t of [...toasts.list]) toasts.dismiss(t.id);
});

describe("an action that ends at once", () => {
  it("runs conversation.end with no options, asks no plan and opens no dialog", async () => {
    const { request, settle } = holdEnd();
    chooseEnd({ conversation: "c", action: discard, card: null });
    expect(request.mock.calls).toEqual([["conversation.end", { conversation: "c", action: "discard" }]]);
    expect(endRequest()).toBeNull();
    settle(() => Promise.resolve({ conversation: { id: "c" }, message: "Worktree papote/fix removed." }));
    await vi.waitFor(() => { expect(views().map((v) => v.text)).toEqual(["Worktree papote/fix removed."]); });
    expect(endingNow("c")).toBe(false);
  });

  it("answers a card's choice with the card, at once", () => {
    const { request } = holdEnd();
    chooseEnd({ conversation: "c", action: discard, card: "k1" });
    expect(request.mock.calls).toEqual([["conversation.end", { conversation: "c", action: "discard", card: "k1" }]]);
  });

  it("does nothing on a second choice while it runs, and says it is under way", async () => {
    const { request, settle } = holdEnd();
    chooseEnd({ conversation: "c", action: discard, card: null });
    chooseEnd({ conversation: "c", action: discard, card: null });
    expect(request).toHaveBeenCalledTimes(1);
    expect(endingNow("c")).toBe(true);
    expect(endingNow("other")).toBe(false);
    settle(() => Promise.resolve({ conversation: { id: "c" } }));
    await vi.waitFor(() => { expect(endingNow("c")).toBe(false); });
  });

  it("says a refusal in the plugin's words in an error toast", async () => {
    const { settle } = holdEnd();
    chooseEnd({ conversation: "c", action: discard, card: null });
    settle(() => Promise.reject(new RpcFailure({ code: codes.conflict, message: "end refused", data: { reason: "locked", message: "The worktree is locked by another process." } })));
    await vi.waitFor(() => { expect(views()).toMatchObject([{ tone: "danger", text: "The worktree is locked by another process." }]); });
    expect(endingNow("c")).toBe(false);
    expect(endRequest()).toBeNull();
  });

  it("says a failed call too", async () => {
    const { settle } = holdEnd();
    chooseEnd({ conversation: "c", action: discard, card: null });
    settle(() => Promise.reject(new Error("socket closed")));
    await vi.waitFor(() => { expect(views()).toMatchObject([{ tone: "danger", text: "socket closed" }]); });
  });

  it("leaves any other action to the dialog", () => {
    const request = vi.spyOn(connection, "request");
    chooseEnd({ conversation: "c", action: merge, card: null });
    expect(endRequest()).toEqual({ conversation: "c", action: merge, card: null });
    expect(request).not.toHaveBeenCalled();
  });
});

describe("an action that ends at once, drawn under its safe title", () => {
  /** The plan answers `plan`; `conversation.end` answers `end`. */
  function serve(plan: () => Promise<unknown>, end: () => Promise<unknown> = () => Promise.resolve({ conversation: { id: "c" } })) {
    return vi.spyOn(connection, "request").mockImplementation((method) => {
      if (method === "conversation.endPlan") return plan();
      if (method === "conversation.end") return end();
      return Promise.reject(new Error(`unexpected ${method}`));
    });
  }
  const planOf = (loses?: boolean) => ({ plan: { summary: "", warnings: [], blockers: [], options: [], ...(loses === undefined ? {} : { loses }) } });
  const methods = (request: ReturnType<typeof serve>) => request.mock.calls.map(([m]) => m);
  const wouldLose = () => Promise.reject(new RpcFailure({ code: codes.conflict, message: "end refused", data: { reason: "would-lose", message: "This worktree now holds unsaved work." } }));

  it("ends with onlyIfNothingLost, with no plan asked first", async () => {
    const request = serve(() => Promise.resolve(planOf(false)));
    chooseEnd({ conversation: "c", action: discard, card: null }, true);
    expect(endingNow("c")).toBe(true);
    expect(request.mock.calls).toEqual([["conversation.end", { conversation: "c", action: "discard", options: { onlyIfNothingLost: true } }]]);
    await vi.waitFor(() => { expect(endingNow("c")).toBe(false); });
  });

  it("takes the plugin's would-lose refusal as work found: the real title again, and a toast saying why", async () => {
    noteEndLoses("c", "discard", null, false);
    serve(() => Promise.resolve(planOf(false)), wouldLose);
    chooseEnd({ conversation: "c", action: discard, card: null }, true);
    await vi.waitFor(() => { expect(views()).toMatchObject([{ tone: "danger", text: "Nothing was done: the folder now holds unsaved work, and End and discard deletes it." }]); });
    expect(shownEnd("c", discard)).toBe(discard);
    expect(endingNow("c")).toBe(false);
  });

  it("says another refusal in the plugin's words", async () => {
    serve(() => Promise.resolve(planOf(false)), () => Promise.reject(new RpcFailure({ code: codes.conflict, message: "end refused", data: { reason: "locked", message: "The worktree is locked." } })));
    chooseEnd({ conversation: "c", action: discard, card: null }, true);
    await vi.waitFor(() => { expect(views()).toMatchObject([{ tone: "danger", text: "The worktree is locked." }]); });
  });

  it("goes by what was drawn, not by the check known at the click: drawn red, it runs with no option", () => {
    // The check landed after the menu was drawn under the real title.
    noteEndLoses("c", "discard", null, false);
    const request = serve(() => Promise.resolve(planOf(false)));
    chooseEnd({ conversation: "c", action: discard, card: null }, false);
    expect(request.mock.calls).toEqual([["conversation.end", { conversation: "c", action: "discard" }]]);
  });

  it("through a card, asks the plan again, and ends when it still loses nothing", async () => {
    const request = serve(() => Promise.resolve(planOf(false)));
    chooseEnd({ conversation: "c", action: discard, card: "k1" }, true);
    await vi.waitFor(() => { expect(methods(request)).toEqual(["conversation.endPlan", "conversation.end"]); });
    // The core checks a card's options against its stored plan: none is sent.
    expect(request.mock.calls[1]).toEqual(["conversation.end", { conversation: "c", action: "discard", card: "k1" }]);
    await vi.waitFor(() => { expect(endingNow("c")).toBe(false); });
  });

  it("through a card, runs nothing when the folder now holds unsaved work", async () => {
    noteEndLoses("c", "discard", "k1", false);
    const request = serve(() => Promise.resolve(planOf(true)));
    chooseEnd({ conversation: "c", action: discard, card: "k1" }, true);
    await vi.waitFor(() => { expect(views()).toMatchObject([{ tone: "danger", text: "Nothing was done: the folder now holds unsaved work, and End and discard deletes it." }]); });
    expect(methods(request)).toEqual(["conversation.endPlan"]);
    expect(endLoses("c", "discard", "k1")).toBe(true);
  });

  it("through a card, runs nothing when the plan cannot be read", async () => {
    noteEndLoses("c", "discard", "k1", false);
    const request = serve(() => Promise.reject(new Error("socket closed")));
    chooseEnd({ conversation: "c", action: discard, card: "k1" }, true);
    await vi.waitFor(() => { expect(views().map((v) => v.text)).toEqual([expect.stringContaining("could not be checked, and End and discard deletes any. socket closed")]); });
    expect(methods(request)).toEqual(["conversation.endPlan"]);
    expect(endLoses("c", "discard", "k1")).toBeUndefined();
  });
});

describe("whether an item was drawn under its safe title", () => {
  it("compares the drawn title with the declared safe one", () => {
    expect(drawnAsSafe(discard, { title: "End and clean up" })).toBe(true);
    expect(drawnAsSafe(discard, discard)).toBe(false);
    expect(drawnAsSafe(merge, { title: "End and merge" })).toBe(false);
  });
});

describe("an end action's menu item", () => {
  it("has no ellipsis when it ends at once, keeping its colour; one when a dialog follows", () => {
    expect(endItem(discard)).toMatchObject({ label: "End and discard", danger: true });
    expect(endItem({ ...discard, title: "End and clean up", danger: false })).toMatchObject({ label: "End and clean up", danger: false });
    expect(endItem(merge).label).toBe("End and merge…");
  });
});
