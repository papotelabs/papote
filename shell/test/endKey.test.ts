// @vitest-environment jsdom
// The shell key `end=<action>` (ui/dock/EndDialog.tsx's EndKey): it opens the end dialog for the
// open conversation, on the folder filler's pending card that offers the action, then leaves the
// address; an action the conversation does not have only leaves the address. An action that ends
// at once from a menu (`immediate`, discard) still only opens the dialog: a link never ends it.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

const [turnState, setTurnState] = createSignal("your-turn");
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  const ready = (data: unknown) => () => ({ status: "ready", error: null, errorCode: null, data });
  const header = { id: "c_1", workspace: "dev", get state() { return turnState(); }, ownWorkingFolder: true, workingFolder: { plugin: "git", path: ".papote/work/fix", label: "worktree papote/fix" } };
  const card = {
    id: "k1", conversationId: "c_1", owner: "papote", kind: "confirmation", status: "pending",
    data: { source: "plugin", action: "Finish", details: "", why: "hard-to-undo", plugin: { id: "git", name: "Git" }, choices: [{ id: "merge", title: "Merge" }, { id: "push", title: "Push" }] },
  };
  const plugins = { plugins: { git: { id: "git", added: {}, workingFolder: [{ handler: "worktree", end: [{ id: "merge", title: "End and merge" }, { id: "discard", title: "End and discard", immediate: true }] }] } } };
  return {
    ...real,
    useConversation: (id: () => string | null) => () => (id() === "c_1" ? ready({ conversation: header, cards: { k1: card } })() : ready(undefined)()),
    useTopic: (name: () => string | null) => () => ready(name() === "workspace/dev/plugins" ? plugins : undefined)(),
  };
});

const { EndKey } = await import("../src/ui/dock/EndDialog");
const { endRequest, closeEnd } = await import("../src/state/conversationEnd");
const { navigate } = await import("../src/state/router");
const { endingNow } = await import("../src/state/endNow");

let dispose: (() => void) | undefined;
afterEach(() => { setTurnState("your-turn"); closeEnd(); dispose?.(); dispose = undefined; });
const flush = () => new Promise((r) => setTimeout(r, 0));

describe("the shell key end", () => {
  it("opens the dialog on the pending card offering the action, then leaves the address", async () => {
    navigate("/w/dev/files?c=c_1&end=merge");
    dispose = render(() => createComponent(EndKey, {}), document.body.appendChild(document.createElement("div")));
    await flush();
    expect(endRequest()).toEqual({ conversation: "c_1", action: { id: "merge", title: "End and merge" }, card: "k1" });
    expect(location.search).toBe("?c=c_1");
  });

  it("opens it with no card when none offers the action, and ignores an action it lacks", async () => {
    navigate("/w/dev/files?c=c_1&end=discard");
    dispose = render(() => createComponent(EndKey, {}), document.body.appendChild(document.createElement("div")));
    await flush();
    expect(endRequest()?.card).toBeNull();
    closeEnd();
    navigate("/w/dev/files?c=c_1&end=rebase");
    await flush();
    expect(endRequest()).toBeNull();
    expect(location.search).toBe("?c=c_1");
  });

  it("opens the dialog for an action that ends at once from a menu, never ending it by itself", async () => {
    const { connection } = await import("../src/state/client");
    const request = vi.spyOn(connection, "request");
    navigate("/w/dev/files?c=c_1&end=discard", { exact: true });
    dispose = render(() => createComponent(EndKey, {}), document.body.appendChild(document.createElement("div")));
    await flush();
    expect(endRequest()).toEqual({ conversation: "c_1", action: { id: "discard", title: "End and discard", immediate: true }, card: null });
    expect(endingNow("c_1")).toBe(false);
    expect(request.mock.calls.some(([method]) => method === "conversation.end")).toBe(false);
    request.mockRestore();
  });

  it("takes the key out of a bare workspace address too, keeping the conversation, worktree and fragment", async () => {
    navigate("/w/dev?c=c_1&wt=fix&end=merge#m_1", { exact: true });
    dispose = render(() => createComponent(EndKey, {}), document.body.appendChild(document.createElement("div")));
    await flush();
    expect(endRequest()?.action.id).toBe("merge");
    expect(location.pathname + location.search + location.hash).toBe("/w/dev?c=c_1&wt=fix#m_1");
  });

  it("drops a key that names no conversation", async () => {
    navigate("/w/dev/files?end=merge", { exact: true });
    dispose = render(() => createComponent(EndKey, {}), document.body.appendChild(document.createElement("div")));
    await flush();
    expect(endRequest()).toBeNull();
    expect(location.search).toBe("");
  });

  it("keeps the key while the conversation is working with no card to answer, and opens the dialog when the turn ends", async () => {
    setTurnState("working");
    navigate("/w/dev/files?c=c_1&end=discard", { exact: true });
    dispose = render(() => createComponent(EndKey, {}), document.body.appendChild(document.createElement("div")));
    await flush();
    expect(endRequest()).toBeNull();
    expect(location.search).toBe("?c=c_1&end=discard");
    setTurnState("your-turn");
    await flush();
    expect(endRequest()?.action.id).toBe("discard");
    expect(location.search).toBe("?c=c_1");
  });
});
