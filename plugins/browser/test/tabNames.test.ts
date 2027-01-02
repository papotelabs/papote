// The conversations' names in the strip, the banner and the share dialog (review M3 and L7): read
// again when a tab list names a conversation not known yet, a failed read retried after a wait that
// grows (never on each poll), "Conversation …id" while a title is unknown, and the short id added
// when two conversations have the same title.

import { describe, expect, it, vi } from "vitest";
import { agentPage, backend, calls, lifecycle, menuItem, person, rightClick, send, settled, shell, start, tabByLabel, type World } from "./harness.ts";

lifecycle();

/** The backend reads the list again: the shell hides and shows the tab, which reads at once. */
async function reread(): Promise<void> {
  shell.shown(false);
  shell.shown(true);
  await settled();
}

const reads = () => calls("page.conversations").length;
const markOf = (label: string) => (tabByLabel(label).props.mark as { text?: string } | undefined)?.text;

describe("a conversation the names do not know yet", () => {
  it("is read again when a tab list names it, and named by its title", async () => {
    const w: World = { tabs: [person(1), agentPage("c_abc123def")], active: "t1", conversations: [{ id: "c_abc123def", title: "Fix layout" }] };
    await start(backend(w));
    expect(markOf("serde")).toBe("Fix layout");
    w.conversations = [...(w.conversations ?? []), { id: "c_later456", title: "Write docs" }];
    w.tabs = [...w.tabs, agentPage("c_later456", { title: "docs" })];
    await reread();
    expect(markOf("docs")).toBe("Write docs");
    expect(reads()).toBe(2);
    // Known now: the next reads of the list read no names.
    await reread();
    expect(reads()).toBe(2);
  });

  it("says Conversation and its short id while its title is unknown, and does not read again for it", async () => {
    const w: World = { tabs: [person(1), agentPage("c_abc123def")], active: "t1", conversations: [] };
    await start(backend(w));
    expect(markOf("serde")).toBe("Conversation …123def");
    await send(shell.one("ui-tabs"), "select", { key: "c_abc123def" });
    expect(shell.one("ui-callout").props.title).toBe("Conversation …123def's page");
    await reread();
    await reread();
    expect(reads()).toBe(1);
  });

  it("keeps Untitled for a listed conversation whose title is empty", async () => {
    await start(backend({ tabs: [person(1), agentPage("c_abc123def")], active: "t1", conversations: [{ id: "c_abc123def", title: "" }] }));
    expect(markOf("serde")).toBe("Untitled conversation (…123def)");
  });
});

describe("a failed read of the names", () => {
  it("is tried again after a wait, not on every poll, and the title shows once read", async () => {
    vi.useFakeTimers();
    let fail = 2;
    const w: World = { tabs: [person(1), agentPage("c_abc123def")], active: "t1", conversations: [{ id: "c_abc123def", title: "Fix layout" }] };
    const handlers = backend(w);
    const list = handlers["page.conversations"] as () => unknown;
    await start({ ...handlers, "page.conversations": () => { if (fail > 0) { fail -= 1; throw new Error("core busy"); } return list(); } });
    expect(reads()).toBe(1);
    expect(markOf("serde")).toBe("Conversation …123def");
    // The list is read each second; the names only after the wait.
    await vi.advanceTimersByTimeAsync(1000);
    expect(reads()).toBe(1);
    await vi.advanceTimersByTimeAsync(1500);
    expect(reads()).toBe(2);
    // The wait grows after a second failure.
    await vi.advanceTimersByTimeAsync(2500);
    expect(reads()).toBe(2);
    await vi.advanceTimersByTimeAsync(2000);
    await vi.waitFor(() => { expect(reads()).toBe(3); });
    await settled();
    expect(markOf("serde")).toBe("Fix layout");
    await vi.advanceTimersByTimeAsync(5000);
    expect(reads()).toBe(3);
  });
});

describe("two conversations with the same title", () => {
  const twins = (): World => ({
    tabs: [person(1, { shares: [{ conversation: "c_first111", level: "read", site: "localhost:5171", duration: "untilStopped" }] }), agentPage("c_second22")],
    active: "t1",
    conversations: [{ id: "c_first111", title: "Claude · Fix" }, { id: "c_second22", title: "Claude · Fix" }, { id: "c_third333", title: "Codex · Tests" }],
  });

  it("are told apart by their short id in the strip and the banner", async () => {
    await start(backend(twins()));
    expect(markOf("serde")).toBe("Claude · Fix (…cond22)");
    expect(shell.one("ui-callout").props.title).toBe("Shared with Claude · Fix (…rst111)");
  });

  it("are told apart in the share dialog, and a title no other has stays as it is", async () => {
    await start(backend(twins()));
    await rightClick("t1");
    await send(menuItem("Share with an agent…"), "select");
    const labels = (shell.one("ui-select").props.options as { label: string }[]).map((o) => o.label);
    expect(labels).toEqual(["Claude · Fix (…rst111)", "Claude · Fix (…cond22)", "Codex · Tests"]);
  });
});
