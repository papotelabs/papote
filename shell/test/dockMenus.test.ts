// The conversation side's right-click menus as data (ui/dock/dockMenus.ts, ui/cards/cardMenus.ts):
// which items each place offers, in which groups, which are disabled and what they copy.

import type { Card } from "@bindings/Card";
import type { WorkingFolder } from "@bindings/WorkingFolder";
import { describe, expect, it, vi } from "vitest";
import { SEPARATOR, isSubmenu, tidy, type MenuAction, type MenuEntry } from "../src/ui/lib/contextMenu";
import {
  commandEntries, conversationLink, copyConversationEntries, emptyListEntries, headEntries, imageEntries, messageEntries, nameEntries, tagEntries, toolsItem,
} from "../src/ui/dock/dockMenus";
import {
  cardFrameEntries, cardJson, confirmationEntries, fallbackCardEntries, questionEntries, refusedEntries, secretEntries,
} from "../src/ui/cards/cardMenus";
import { conversationOffers } from "../src/state/conversationMenu";

const noop = () => undefined;
const ids = (entries: readonly MenuEntry[]): string[] => tidy(entries).map((e) => (e === SEPARATOR ? "|" : e.id));
const action = (entries: readonly MenuEntry[], id: string): MenuAction => {
  const found = entries.find((e): e is MenuAction => e !== SEPARATOR && !isSubmenu(e) && e.id === id);
  if (!found) throw new Error(`no ${id}`);
  return found;
};
const disabled = (entries: readonly MenuEntry[]) =>
  entries.filter((e): e is MenuAction => e !== SEPARATOR && !isSubmenu(e) && e.disabled === true).map((e) => e.id);

describe("conversationLink", () => {
  it("is the entry address on the window's origin", () => {
    expect(conversationLink("http://127.0.0.1:1430", "c_1")).toBe("http://127.0.0.1:1430/c/c_1");
  });
  it("carries a message as the fragment", () => {
    expect(conversationLink("http://localhost:1420", "c_1", "m_9")).toBe("http://localhost:1420/c/c_1#m_9");
  });
  it("escapes an id", () => {
    expect(conversationLink("http://localhost", "a/b")).toBe("http://localhost/c/a%2Fb");
  });
});

describe("copyConversationEntries", () => {
  it("copies the link, then the id", () => {
    const copy = vi.fn();
    const entries = copyConversationEntries("http://x/c/c_1", "c_1", copy);
    expect(ids(entries)).toEqual(["copy-link", "copy-id"]);
    action(entries, "copy-link").run();
    action(entries, "copy-id").run();
    // Each names what it copied, so its caller can say so in a toast.
    expect(copy.mock.calls).toEqual([["http://x/c/c_1", "link"], ["c_1", "id"]]);
  });
});

describe("headEntries", () => {
  const act = { resume: noop, fullView: noop, worktree: noop, move: noop, compact: noop, compactWith: noop, learn: noop, exportFile: noop, setState: noop, end: noop, rename: noop, editTags: noop, remove: noop };
  it("holds the shared items, then Copy link and Copy id", () => {
    const offers = conversationOffers({ workspace: null, state: "your-turn" }, { frame: null, full: false });
    expect(ids(headEntries(offers, act, "l", "c", noop))).toEqual([
      "open-full-view", "move", "|", "rename", "edit-tags", "state-done", "state-ended", "|", "compact", "compact-with", "learn", "export", "|", "delete", "|", "copy-link", "copy-id",
    ]);
    expect(action(headEntries(offers, act, "l", "c", noop), "learn").disabled).toBe(true);
  });
  it("offers Tools… after Edit tags… when given, with how many were changed here", () => {
    const open = vi.fn();
    const offers = conversationOffers({ workspace: null, state: "your-turn" }, { frame: null, full: false });
    const entries = headEntries(offers, { ...act, tools: { changed: 2, open } }, "l", "c", noop);
    expect(ids(entries).slice(3, 6)).toEqual(["rename", "edit-tags", "tools"]);
    const tools = action(entries, "tools");
    expect([tools.label, tools.detail, tools.icon]).toEqual(["Tools…", "2 changed", "tools"]);
    tools.run();
    expect(open).toHaveBeenCalledOnce();
  });
  it("words Tools… with no detail when nothing was changed, and one change in the singular", () => {
    expect(toolsItem(0)).toEqual({ label: "Tools…", detail: undefined });
    expect(toolsItem(1).detail).toBe("1 changed");
  });
  it("draws Mark done and End conversation as acts, not as a ticked and an unticked box", () => {
    const offers = conversationOffers({ workspace: null, state: "your-turn" }, { frame: null, full: false });
    const entries = headEntries(offers, act, "l", "c", noop);
    expect(action(entries, "state-done").icon).toBe("circle-check");
    expect(action(entries, "state-ended").icon).toBe("circle-stop");
  });
  it("leaves out full view and move in a workspace, and greys what a running turn forbids", () => {
    const offers = conversationOffers({ workspace: "dev", state: "working" }, { frame: "dev", full: false });
    const entries = headEntries(offers, act, "l", "c", noop);
    expect(ids(entries)).toEqual(["rename", "edit-tags", "state-ended", "|", "compact", "compact-with", "learn", "export", "|", "delete", "|", "copy-link", "copy-id"]);
    expect(disabled(entries)).toEqual(["rename", "edit-tags", "state-ended", "compact", "compact-with", "learn", "delete"]);
  });
  it("offers the worktree next to Open in full view, and its main checkout once shown", () => {
    const worktree = vi.fn();
    const workingFolder = { path: ".papote/work/feature-x", label: "worktree feature-x", plugin: "git" } as WorkingFolder;
    const make = (shown: string | null, frame: string | null = "dev") =>
      headEntries(conversationOffers({ workspace: "dev", state: "your-turn", workingFolder }, { frame, full: false, worktree: shown }), { ...act, worktree }, "l", "c", noop);
    const show = make(null, null);
    expect(ids(show).slice(0, 2)).toEqual(["open-full-view", "worktree"]);
    expect(action(show, "worktree").label).toBe("Switch to branch / worktree");
    expect(action(show, "worktree").icon).toBe("folder-git-2");
    action(show, "worktree").run();
    expect(worktree).toHaveBeenLastCalledWith("feature-x");
    const main = make("feature-x");
    expect(action(main, "worktree").label).toBe("Back to main");
    action(main, "worktree").run();
    expect(worktree).toHaveBeenLastCalledWith(null);
    // On Home the tabs are no workspace's: the worktree is not shown there, whatever `wt` says.
    expect(action(make("feature-x", null), "worktree").label).toBe("Switch to branch / worktree");
  });
  it("leaves the worktree item out without a worktree folder", () => {
    const offers = conversationOffers({ workspace: "dev", state: "your-turn" }, { frame: "dev", full: false });
    expect(ids(headEntries(offers, act, "l", "c", noop))).not.toContain("worktree");
  });
  it("hands the chosen state offer on", () => {
    const setState = vi.fn();
    const offers = conversationOffers({ workspace: "dev", state: "done" }, { frame: "dev", full: false });
    action(headEntries(offers, { ...act, setState }, "l", "c", noop), "state-reopen").run();
    expect(setState).toHaveBeenCalledWith(expect.objectContaining({ action: "reopen", to: "your-turn" }));
  });
  it("puts the folder's end actions in place of End conversation, each opening its dialog", () => {
    const end = vi.fn();
    const discard = { id: "discard", title: "End and discard", danger: true, icon: "trash-2" };
    const merge = { id: "merge", title: "End and merge into the current branch" };
    const offers = conversationOffers({ workspace: "dev", state: "your-turn" }, { frame: "dev", full: false }, [merge, discard]);
    const entries = headEntries(offers, { ...act, end }, "l", "c", noop);
    expect(ids(entries).slice(0, 6)).toEqual(["rename", "edit-tags", "state-done", "end-merge", "end-discard", "|"]);
    const item = action(entries, "end-discard");
    expect(item.label).toBe("End and discard…");
    expect(item.danger).toBe(true);
    expect(item.icon).toBe("trash-2");
    expect(action(entries, "end-merge").icon).toBe("circle-stop");
    item.run();
    expect(end).toHaveBeenCalledWith(discard);
  });
  it("titles an end action that ends at once without the ellipsis a dialog would follow", () => {
    const discard = { id: "discard", title: "End and discard", danger: true, immediate: true };
    const offers = conversationOffers({ workspace: "dev", state: "your-turn" }, { frame: "dev", full: false }, [discard]);
    const item = action(headEntries(offers, act, "l", "c", noop), "end-discard");
    expect(item.label).toBe("End and discard");
    expect(item.danger).toBe(true);
  });
});

describe("messageEntries", () => {
  it("reads Copy text, Copy as Markdown | Copy link to message, each copying its own", () => {
    const copy = vi.fn();
    const entries = messageEntries({ text: "see Main", markdown: "see [[Main]]", link: "L" }, copy);
    expect(ids(entries)).toEqual(["copy-text", "copy-markdown", "|", "copy-message-link"]);
    for (const id of ["copy-text", "copy-markdown", "copy-message-link"]) action(entries, id).run();
    expect(copy.mock.calls).toEqual([["see Main"], ["see [[Main]]"], ["L", "messageLink"]]);
  });
  it("greys the text items of a message without text, not its link", () => {
    expect(disabled(messageEntries({ text: "", markdown: "  ", link: "L" }, noop))).toEqual(["copy-text", "copy-markdown"]);
  });
});

describe("commandEntries", () => {
  const act = { copyCommand: noop, copyOutput: noop, toggle: noop };
  it("offers Show output while the viewer is closed", () => {
    expect(ids(commandEntries({ command: "ls", open: false }, act))).toEqual(["copy-command", "copy-output", "|", "show-output"]);
  });
  it("offers Hide output while it is open", () => {
    expect(ids(commandEntries({ command: "ls", open: true }, act))).toEqual(["copy-command", "copy-output", "|", "hide-output"]);
  });
});

describe("imageEntries", () => {
  it("has no Remove on a sent message's image", () => {
    expect(ids(imageEntries({ open: noop, copy: noop }))).toEqual(["image-open", "|", "image-copy"]);
  });
  it("has Remove on a draft's, and greys what a not yet loaded image cannot do", () => {
    const entries = imageEntries({ open: null, copy: null, remove: noop });
    expect(ids(entries)).toEqual(["image-open", "|", "image-copy", "|", "image-remove"]);
    expect(disabled(entries)).toEqual(["image-open", "image-copy"]);
  });
});

describe("the one-item menus", () => {
  it("copy a name, a tag as #tag, and start a conversation", () => {
    const copy = vi.fn();
    const start = vi.fn();
    action(nameEntries("Assistant", copy), "copy-name").run();
    action(tagEntries("bug", copy), "copy-tag").run();
    action(emptyListEntries(start), "new-conversation").run();
    expect(copy.mock.calls).toEqual([["Assistant"], ["#bug"]]);
    expect(start).toHaveBeenCalledOnce();
  });
});

describe("questionEntries", () => {
  const act = { submit: noop, toggle: noop };
  const questions = (n: number) => Array.from({ length: n }, (_, i) => ({ header: `Q${i}`, dismissed: i === 0 }));
  it("lists Submit | each Dismiss, Undo dismiss for one dismissed", () => {
    const entries = questionEntries({ answered: false, busy: false, canSubmit: true, questions: questions(2) }, act);
    expect(ids(entries)).toEqual(["question-submit", "|", "question-dismiss-0", "question-dismiss-1"]);
    expect(action(entries, "question-dismiss-0").label).toBe("Undo dismiss: Q0");
    expect(action(entries, "question-dismiss-1").label).toBe("Dismiss: Q1");
  });
  it("puts more than three Dismiss items in a submenu", () => {
    expect(ids(questionEntries({ answered: false, busy: false, canSubmit: true, questions: questions(4) }, act))).toEqual(["question-submit", "|", "question-dismiss"]);
  });
  it("greys Submit until it can be sent, and all once answered", () => {
    expect(disabled(questionEntries({ answered: false, busy: false, canSubmit: false, questions: questions(1) }, act))).toEqual(["question-submit"]);
    const answered = questionEntries({ answered: true, busy: false, canSubmit: true, questions: questions(1) }, act);
    expect(disabled(answered)).toEqual(["question-submit", "question-dismiss-0"]);
    expect(action(answered, "question-submit").detail).toBe("Already answered");
  });
});

describe("confirmationEntries and refusedEntries", () => {
  it("offer Confirm, Decline…, greyed while an answer is sent", () => {
    const entries = confirmationEntries({ answered: false, busy: true }, { confirm: noop, decline: noop });
    expect(ids(entries)).toEqual(["confirm", "decline"]);
    expect(disabled(entries)).toEqual(["confirm", "decline"]);
  });
  const facts = { answered: false, busy: false, waiting: false, file: false };
  it("offer Allow once only when the card does, and Never except for a file", () => {
    expect(ids(refusedEntries({ ...facts, allowOnce: true }, noop))).toEqual(["allow-once", "always-allow", "|", "keep-refused", "never"]);
    expect(ids(refusedEntries({ ...facts, allowOnce: false, file: true }, noop))).toEqual(["always-allow", "|", "keep-refused"]);
  });
  it("use a held card's words, as its buttons do", () => {
    const labels = refusedEntries({ ...facts, allowOnce: true, waiting: true }, noop).flatMap((e) => (typeof e === "object" ? [e.label] : []));
    expect(labels).toEqual(["Only this time", "Add and continue", "Decline", "Never"]);
  });
  it("press the button's choice", () => {
    const press = vi.fn();
    action(refusedEntries({ ...facts, allowOnce: false }, press), "never").run();
    expect(press).toHaveBeenCalledWith("never");
  });
});

describe("secretEntries", () => {
  const act = { show: noop, hide: noop, copy: noop };
  it("offers Show and Copy while hidden, Hide and Copy while shown", () => {
    expect(ids(secretEntries({ shown: false, busy: false, locked: false }, act))).toEqual(["secret-show", "secret-copy"]);
    expect(ids(secretEntries({ shown: true, busy: false, locked: false }, act))).toEqual(["secret-hide", "secret-copy"]);
  });
  it("greys Show and Copy while the store is locked", () => {
    expect(disabled(secretEntries({ shown: false, busy: false, locked: true }, act))).toEqual(["secret-show", "secret-copy"]);
  });
});

const base = {
  id: "k_1", conversationId: "c_1", owner: "papote", toolCallId: null, turnId: "r_1", createdAt: "2026-11-23T10:00:00Z",
  settledAt: null, fallback: "Confirm: deploy", status: "pending", outcome: null,
};
const confirmation = { ...base, kind: "confirmation", data: { action: "deploy" } } as unknown as Card;

describe("cardFrameEntries", () => {
  it("offers Copy text on a waiting card (its own menu has the buttons)", () => {
    expect(ids(cardFrameEntries(confirmation, noop))).toEqual(["card-copy-text"]);
  });
  it("shows a settled card's buttons disabled before Copy text", () => {
    const settled = { ...confirmation, status: "answered" } as Card;
    const entries = cardFrameEntries(settled, noop);
    expect(ids(entries)).toEqual(["confirm", "decline", "|", "card-copy-text"]);
    expect(disabled(entries)).toEqual(["confirm", "decline"]);
  });
  it("gives a plugin's card of a core kind's name no core buttons", () => {
    const plugin = { ...confirmation, owner: "dice", status: "answered" } as Card;
    expect(ids(cardFrameEntries(plugin, noop))).toEqual(["card-copy-text"]);
  });
  it("offers nothing for a card without text", () => {
    expect(ids(cardFrameEntries({ ...confirmation, fallback: " " }, noop))).toEqual([]);
  });
});

describe("fallbackCardEntries", () => {
  it("copies the record as JSON", () => {
    const copy = vi.fn();
    const unknown = { ...base, kind: "chart", data: { points: [1, 2] } } as unknown as Card;
    const entries = fallbackCardEntries(unknown, copy);
    expect(ids(entries)).toEqual(["card-copy-text", "card-copy-json"]);
    action(entries, "card-copy-json").run();
    expect(JSON.parse(String(copy.mock.calls[0]?.[0]))).toMatchObject({ id: "k_1", kind: "chart", owner: "papote", data: { points: [1, 2] } });
    expect(cardJson(unknown)).toContain("\"points\"");
  });
});
