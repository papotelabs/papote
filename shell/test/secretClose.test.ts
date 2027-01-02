// @vitest-environment jsdom
// Closing a secret conversation (state/secretClose.ts, ui/dock/SecretCloseDialog.tsx): the person is
// asked only when it holds something beyond Papote's start notice; the dialog says its content and
// its child conversations are wiped for good; Keep open leaves it, Close and wipe deletes it with no
// Undo. The start notice itself is read as a notice (papoteNotice.ts), not as the person's words.

import type { Message } from "@bindings/Message";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

interface Hoisted {
  deleted: string[];
  states: string[];
  snapshot: { messages: Record<string, Message> } | undefined;
  list: Record<string, unknown>;
  own: Record<string, Record<string, unknown>>;
}

const h = vi.hoisted((): Hoisted => ({ deleted: [], states: [], snapshot: undefined, list: {}, own: {} }));

vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  deleteConversation: (id: string) => { h.deleted.push(id); return Promise.resolve(0); },
  setConversationState: (id: string, state: string) => { h.states.push(`${id}:${state}`); return Promise.resolve(); },
  knownConversation: (id: string) => h.list[id],
  workspaces: { get list() { return Object.keys(h.own).map((slug) => ({ slug })); } },
  topics: {
    peek: (topic: string) => {
      if (topic === "conversations") return { conversations: h.list };
      if (topic.startsWith("workspace/")) return { conversations: h.own[topic.slice("workspace/".length)] ?? {} };
      return topic.startsWith("conversation/") ? h.snapshot : undefined;
    },
  },
}));

const { answerWipe, childrenOf, closeSecret, holdsContent, wipeRequest } = await import("../src/state/secretClose");
const { deleteManyWithUndo, deleteWithUndo } = await import("../src/state/conversationDelete");
const { draftOf, dropDraft, setDraft } = await import("../src/state/drafts");
const { draftFiles, draftImages } = await import("../src/state/attach");
const { markSecret } = await import("../src/state/secretConversation");
const { SecretCloseDialog } = await import("../src/ui/dock/SecretCloseDialog");
const { parseSecretNotice } = await import("../src/ui/dock/papoteNotice");
const { markedOf } = await import("../src/ui/dock/markedMessage");
const { setStateWithUndo, setStatesWithUndo } = await import("../src/state/conversationStateUndo");
const { toasts } = await import("../src/state/toasts");

const shown = () => toasts.list.flatMap((t) => (t.kind === "view" ? [t.view] : []));
const target = (id: string) => ({ id, title: `Secret title ${id}`, state: "your-turn" }) as never;

const NOTICE = "[message from another conversation: this conversation is secret]\nKept in memory only: it is lost when Papote restarts.\n[end of message from another conversation]";
const message = (id: string, role: "user" | "assistant", text: string): Message => ({ id, role, blocks: [{ type: "text", text }] }) as unknown as Message;
const header = (id: string, over: Record<string, unknown> = {}) => ({ id, title: `T-${id}`, secret: true, messageCount: 1, ...over });

beforeEach(() => {
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
  h.deleted = [];
  h.states = [];
  for (const t of [...toasts.list]) toasts.dismiss(t.id);
  h.snapshot = undefined;
  h.list = {};
  h.own = {};
});
afterEach(() => {
  answerWipe(false);
  document.body.innerHTML = "";
});

describe("the start notice", () => {
  it("is read from the core's markers, and only exactly", () => {
    expect(parseSecretNotice(NOTICE)).toBe("Kept in memory only: it is lost when Papote restarts.");
    expect(parseSecretNotice(NOTICE.replace("secret]", "secret and more]"))).toBeNull();
    expect(parseSecretNotice("this conversation is secret")).toBeNull();
    expect(markedOf(message("m", "user", NOTICE))).toEqual({ kind: "secret", body: "Kept in memory only: it is lost when Papote restarts." });
    expect(markedOf(message("m", "assistant", NOTICE))).toBeNull();
  });
});

describe("whether a secret conversation holds something", () => {
  it("does not count the start notice, from its snapshot", () => {
    h.snapshot = { messages: { m1: message("m1", "user", NOTICE) } };
    expect(holdsContent("c_a")).toBe(false);
    h.snapshot = { messages: { m1: message("m1", "user", NOTICE), m2: message("m2", "user", "hello") } };
    expect(holdsContent("c_a")).toBe(true);
  });

  it("reads the header's count when it is not open: the notice is one, a child has none; unknown asks", () => {
    h.list = { top: header("top"), topMore: header("topMore", { messageCount: 3 }), kid: header("kid", { preparedBy: { conversation: "top" } }) };
    expect(holdsContent("top")).toBe(false);
    expect(holdsContent("topMore")).toBe(true);
    expect(holdsContent("kid")).toBe(true);
    expect(holdsContent("nobody")).toBe(true);
  });

  it("counts the conversations started from it, through those it started", () => {
    h.list = {
      top: header("top"),
      a: header("a", { preparedBy: { conversation: "top" } }),
      b: header("b", { preparedBy: { conversation: "a" } }),
      other: header("other"),
    };
    expect(childrenOf("top").map((c) => c.id).sort()).toEqual(["a", "b"]);
    expect(childrenOf("other")).toEqual([]);
  });

  it("reads them from the workspace's own list too, when Home's is not held", () => {
    h.own = { dev: { top: header("top"), a: header("a", { preparedBy: { conversation: "top" } }), b: header("b", { preparedBy: { conversation: "a" } }) } };
    expect(childrenOf("top").map((c) => c.id).sort()).toEqual(["a", "b"]);
    h.list = { a: header("a", { preparedBy: { conversation: "top" } }) };
    expect(childrenOf("top")).toHaveLength(2);
  });

  it("counts an unsent draft or an attachment as content, even with only the start notice", () => {
    h.list = { c_dr: header("c_dr") };
    expect(holdsContent("c_dr")).toBe(false);
    setDraft("c_dr", "  ");
    expect(holdsContent("c_dr")).toBe(false);
    setDraft("c_dr", "my draft");
    expect(holdsContent("c_dr")).toBe(true);
    dropDraft("c_dr");
    const files = vi.spyOn(draftFiles, "filesOf").mockReturnValue([{ key: "f" }] as never);
    expect(holdsContent("c_dr")).toBe(true);
    files.mockRestore();
    const images = vi.spyOn(draftImages, "imagesOf").mockReturnValue([{ key: "i" }] as never);
    expect(holdsContent("c_dr")).toBe(true);
    images.mockRestore();
    expect(holdsContent("c_dr")).toBe(false);
  });
});

describe("closing", () => {
  it("wipes at once, with no question, when it holds nothing", async () => {
    h.list = { c_empty: header("c_empty") };
    await expect(closeSecret("c_empty", "T")).resolves.toBe(true);
    expect(wipeRequest()).toBeNull();
    expect(h.deleted).toEqual(["c_empty"]);
  });

  it("asks when it holds messages: Keep open leaves it, Close and wipe deletes it", async () => {
    h.list = { c_full: header("c_full", { messageCount: 4 }), kid: header("kid", { preparedBy: { conversation: "c_full" } }) };
    const kept = closeSecret("c_full", "Salary review");
    expect(wipeRequest()).toEqual({ id: "c_full", title: "Salary review", children: 1 });
    answerWipe(false);
    await expect(kept).resolves.toBe(false);
    expect(h.deleted).toEqual([]);
    const wiped = closeSecret("c_full", "Salary review");
    answerWipe(true);
    await expect(wiped).resolves.toBe(true);
    expect(h.deleted).toEqual(["c_full"]);
  });

  it("goes through the delete of the menus, which never offers Undo for it", async () => {
    h.list = { c_menu: header("c_menu") };
    markSecret("c_menu");
    await deleteWithUndo("c_menu", "T");
    expect(h.deleted).toEqual(["c_menu"]);
    expect(shown().map((v) => [v.text, v.action])).toEqual([["Secret conversation wiped", null]]);
  });

  it("wipes the drafts of the conversations started from it too", async () => {
    h.list = { top: header("top"), kid: header("kid", { preparedBy: { conversation: "top" } }) };
    setDraft("kid", "unsent words");
    setDraft("top", "more words");
    const closing = closeSecret("top", "T");
    answerWipe(true);
    await closing;
    expect(draftOf("kid")).toBe("");
    expect(draftOf("top")).toBe("");
  });

  it("deletes several at once: each done, one toast, no Undo, none for a kept one", async () => {
    h.list = { s1: header("s1"), s2: header("s2", { messageCount: 3 }), p1: header("p1", { secret: false }) };
    markSecret("s1");
    markSecret("s2");
    const pending = deleteManyWithUndo(["s1", "s2", "p1"]);
    await vi.waitFor(() => { expect(wipeRequest()?.id).toBe("s2"); });
    answerWipe(false);
    const result = await pending;
    expect(h.deleted.sort()).toEqual(["p1", "s1"]);
    expect(result.done.map((d) => d.id).sort()).toEqual(["p1", "s1"]);
    const views = shown();
    expect(views.map((v) => v.text)).toContain("Secret conversation wiped");
    expect(views.filter((v) => v.text === "Secret conversation wiped").map((v) => v.action)).toEqual([null]);
  });

  it("answers done for a secret one alone, with no Undo toast of its own", async () => {
    h.list = { s3: header("s3") };
    markSecret("s3");
    const result = await deleteManyWithUndo(["s3"]);
    expect(result.done.map((d) => d.id)).toEqual(["s3"]);
    expect(shown().map((v) => [v.text, v.action])).toEqual([["Secret conversation wiped", null]]);
  });
});

describe("ending a secret conversation (End, the composer, the bulk menu)", () => {
  it("asks first when it holds messages; Keep open ends nothing", async () => {
    h.list = { c_end: header("c_end", { messageCount: 3 }) };
    markSecret("c_end");
    const pending = setStateWithUndo(target("c_end"), "ended");
    expect(wipeRequest()?.id).toBe("c_end");
    answerWipe(false);
    await expect(pending).resolves.toBe("cancelled");
    expect(h.states).toEqual([]);
    expect(shown()).toEqual([]);
  });

  it("answers applied once ended, so the composer goes back only then", async () => {
    h.list = { c_end4: header("c_end4", { messageCount: 3 }) };
    markSecret("c_end4");
    const pending = setStateWithUndo(target("c_end4"), "ended");
    answerWipe(true);
    await expect(pending).resolves.toBe("applied");
    await expect(setStateWithUndo(target("c_plain2"), "done")).resolves.toBe("applied");
  });

  it("wipes on Close and wipe, with a generic toast that has no title and no Undo", async () => {
    h.list = { c_end2: header("c_end2", { messageCount: 3 }) };
    markSecret("c_end2");
    const pending = setStateWithUndo(target("c_end2"), "ended");
    answerWipe(true);
    await pending;
    expect(h.states).toEqual(["c_end2:ended"]);
    expect(shown().map((v) => [v.text, v.action])).toEqual([["Secret conversation wiped", null]]);
  });

  it("asks nothing for an empty one, and a plain conversation keeps its Undo toast", async () => {
    h.list = { c_end3: header("c_end3") };
    markSecret("c_end3");
    await setStateWithUndo(target("c_end3"), "ended");
    expect(wipeRequest()).toBeNull();
    await setStateWithUndo(target("c_plain"), "ended");
    const views = shown();
    expect(views.map((v) => v.text)).toEqual(["Secret conversation wiped", "“Secret title c_plain” ended"]);
    expect(views[1]?.action).toBe("Undo");
  });

  it("wipes secret ones of a bulk End one by one, with one toast and no Undo for them", async () => {
    h.list = { s1: header("s1", { messageCount: 2 }), s2: header("s2", { messageCount: 2 }) };
    markSecret("s1");
    markSecret("s2");
    const pending = setStatesWithUndo([target("s1"), target("s2"), target("p1")], "ended");
    answerWipe(true);
    await vi.waitFor(() => { expect(wipeRequest()?.id).toBe("s2"); });
    answerWipe(false);
    const result = await pending;
    expect(h.states.sort()).toEqual(["p1:ended", "s1:ended"]);
    expect(result.done.map((d) => d.id).sort()).toEqual(["p1", "s1"]);
    expect(shown().map((v) => v.text)).toEqual(["Secret conversation wiped", "“Secret title p1” ended"]);
  });
});

describe("the confirmation", () => {
  it("names the conversation, says the content and its children are wiped, and has the two buttons", async () => {
    h.list = { c_dlg: header("c_dlg", { messageCount: 2 }), kid: header("kid", { preparedBy: { conversation: "c_dlg" } }), kid2: header("kid2", { preparedBy: { conversation: "c_dlg" } }) };
    const dispose = render(() => SecretCloseDialog(), document.body);
    const pending = closeSecret("c_dlg", "Salary review draft");
    const dialog = await vi.waitFor(() => {
      const d = document.querySelector<HTMLElement>('[data-dialog="close-secret"]');
      if (d === null) throw new Error("not open yet");
      return d;
    });
    expect(dialog.textContent).toContain("Close “Salary review draft”?");
    expect(dialog.textContent).toContain("wiped for good");
    expect(dialog.querySelector('[data-part="close-children"]')?.textContent).toBe("Its 2 child conversations are wiped with it. A turn in progress is stopped.");
    expect(dialog.querySelector('[data-action="keep-open"]')?.textContent).toBe("Keep open");
    dialog.querySelector<HTMLButtonElement>('[data-action="close-and-wipe"]')?.click();
    await expect(pending).resolves.toBe(true);
    expect(h.deleted).toEqual(["c_dlg"]);
    dispose();
  });
});
