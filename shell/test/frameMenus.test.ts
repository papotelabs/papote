// The frame's right-click menus as data (ui/frame/frameMenus.ts): which items each place offers,
// in which groups, which are disabled or checked, and what they do.

import type { NotificationParams } from "@bindings/NotificationParams";
import { describe, expect, it, vi } from "vitest";
import { SEPARATOR, isSubmenu, tidy, type MenuAction, type MenuEntry, type MenuSubmenu } from "../src/ui/lib/contextMenu";
import {
  activityRowEntries, allTabsEntries, bellEntryEntries, bellHeadEntries, entryOpenOf, failedPluginEntries, railEntries, rowLabelOf, rowOpenOf, statusEntries, toastEntries,
} from "../src/ui/frame/frameMenus";

const noop = () => undefined;
const ids = (entries: readonly MenuEntry[]): string[] => tidy(entries).map((e) => (e === SEPARATOR ? "|" : e.id));
const action = (entries: readonly MenuEntry[], id: string): MenuAction => {
  const found = entries.find((e): e is MenuAction => e !== SEPARATOR && !isSubmenu(e) && e.id === id);
  if (!found) throw new Error(`no ${id}`);
  return found;
};
const submenu = (entries: readonly MenuEntry[], id: string): MenuSubmenu => {
  const found = entries.find((e): e is MenuSubmenu => e !== SEPARATOR && isSubmenu(e) && e.id === id);
  if (!found) throw new Error(`no ${id}`);
  return found;
};

function entry(over: Partial<NotificationParams> & Pick<NotificationParams, "kind">): NotificationParams {
  return { id: "n_1", at: 0, title: "Diet plan", read: false, ...over };
}

describe("allTabsEntries", () => {
  it("hides a shown tab, then resets the order", () => {
    const toggle = vi.fn();
    const reset = vi.fn();
    const entries = allTabsEntries({ title: "Files", hidden: false }, { toggle, reset });
    expect(ids(entries)).toEqual(["hide-tab", "|", "reset-tab-order"]);
    expect(action(entries, "hide-tab").label).toBe("Hide Files");
    action(entries, "hide-tab").run();
    action(entries, "reset-tab-order").run();
    expect(toggle).toHaveBeenCalledOnce();
    expect(reset).toHaveBeenCalledOnce();
  });
  it("shows a hidden one", () => {
    const entries = allTabsEntries({ title: "Files", hidden: true }, { toggle: noop, reset: noop });
    expect(action(entries, "show-tab").label).toBe("Show Files");
  });
});

describe("entryOpenOf", () => {
  it("opens the conversation of a needs-you whose card waits (no Answer of its own)", () => {
    expect(entryOpenOf(entry({ kind: "needs-you", conversation: "c_1", workspace: "diet" }))?.kind).toBe("open");
  });
  it("opens the conversation once it settled, and for a finished turn", () => {
    expect(entryOpenOf(entry({ kind: "needs-you", conversation: "c_1", settled: { status: "answered", at: 1_000 } }))?.kind).toBe("open");
    expect(entryOpenOf(entry({ kind: "turn-finished", conversation: "c_1" }))?.kind).toBe("open");
  });
  it("leads a notice to its workspace's Activity, even with a conversation", () => {
    const open = entryOpenOf(entry({ kind: "notice", workspace: "diet", conversation: "c_1" }));
    expect(open).toEqual({ kind: "activity", href: "/w/diet?rpane=activity", label: "See Activity" });
  });
  it("follows a plugin's notification's link (no conversation), labelled as its button", () => {
    const route = entry({ kind: "notify", workspace: "dev", title: "Runner: Build finished", action: { label: "Open runs", link: "/w/dev/runner/runs" } });
    expect(entryOpenOf(route)).toEqual({ kind: "link", href: "/w/dev/runner/runs", label: "Open runs" });
    const show = entry({ kind: "notify", workspace: "dev", action: { label: "Show", link: "show:/w/dev/runner#runs-list" } });
    expect(entryOpenOf(show)).toEqual({ kind: "link", href: "show:/w/dev/runner#runs-list", label: "Show" });
    // A command or an address Papote cannot open is no link to follow from the row.
    expect(entryOpenOf(entry({ kind: "notify", workspace: "dev", action: { label: "Run", command: "runner.start" } }))).toBeNull();
    expect(entryOpenOf(entry({ kind: "notify", workspace: "dev", action: { label: "Web", link: "https://example.com" } }))).toBeNull();
  });
  it("has nowhere to go without a conversation or a workspace", () => {
    expect(entryOpenOf(entry({ kind: "notice" }))).toBeNull();
    expect(entryOpenOf(entry({ kind: "notify", workspace: "diet" }))).toBeNull();
  });
});

describe("rowOpenOf", () => {
  it("opens the conversation from the row, a notify with a button of its own too", () => {
    expect(rowOpenOf(entry({ kind: "needs-you", conversation: "c_1", workspace: "diet" }))?.kind).toBe("open");
    const notify = entry({ kind: "notify", conversation: "c_1", workspace: "diet", action: { label: "Run", command: "files.open" } });
    expect(rowOpenOf(notify)?.href).toContain("c_1");
  });
  it("leads a plain notice's row to Activity, as its button", () => {
    expect(rowOpenOf(entry({ kind: "notice", workspace: "diet" }))).toEqual({ kind: "activity", href: "/w/diet?rpane=activity", label: "See Activity" });
  });
  it("names a plugin's notification's row by its button, and offers its link in the menu", () => {
    const n = entry({ kind: "notify", workspace: "dev", title: "Runner: Build finished", action: { label: "Open runs", link: "/w/dev/runner/runs" } });
    const o = rowOpenOf(n);
    if (o === null) throw new Error("no opening");
    expect(rowLabelOf(o, n.title)).toBe("Open runs: Runner: Build finished");
    const open = vi.fn();
    const entries = bellEntryEntries(n, { open, markRead: noop, dismiss: noop });
    expect(ids(entries)).toEqual(["entry-link", "|", "entry-mark-read", "entry-dismiss"]);
    expect(action(entries, "entry-link").label).toBe("Open runs");
    action(entries, "entry-link").run();
    expect(open).toHaveBeenCalledWith("/w/dev/runner/runs");
  });
  it("leaves a notice whose buttons do something else, and an entry with nowhere to go, unpressable", () => {
    expect(rowOpenOf(entry({ kind: "notice", workspace: "diet", secretStoreLocked: true }))).toBeNull();
    expect(rowOpenOf(entry({ kind: "notice", workspace: "diet", programMissing: { plugin: "git", program: "git", reason: "gone" } }))).toBeNull();
    expect(rowOpenOf(entry({ kind: "notify", workspace: "diet" }))).toBeNull();
  });
});

describe("bellEntryEntries", () => {
  it("opens the conversation, then marks read or removes", () => {
    const open = vi.fn();
    const markRead = vi.fn();
    const dismiss = vi.fn();
    const entries = bellEntryEntries(entry({ kind: "needs-you", conversation: "c_1", workspace: "diet" }), { open, markRead, dismiss });
    expect(ids(entries)).toEqual(["entry-open", "|", "entry-mark-read", "entry-dismiss"]);
    action(entries, "entry-open").run();
    expect(open).toHaveBeenCalledWith(expect.stringContaining("c_1"));
    action(entries, "entry-mark-read").run();
    expect(markRead).toHaveBeenCalledOnce();
    expect(action(entries, "entry-dismiss").label).toBe("Remove");
    action(entries, "entry-dismiss").run();
    expect(dismiss).toHaveBeenCalledOnce();
  });
  it("greys Mark read once read, and offers it and Remove alone with nowhere to go", () => {
    const entries = bellEntryEntries(entry({ kind: "notice", read: true }), { open: noop, markRead: noop, dismiss: noop });
    expect(ids(entries)).toEqual(["entry-mark-read", "entry-dismiss"]);
    expect(action(entries, "entry-mark-read").disabled).toBe(true);
    expect(action(entries, "entry-dismiss").disabled).toBeUndefined();
  });
});

describe("bellHeadEntries", () => {
  it("greys Mark all read with nothing unread, and Delete all with nothing to delete", () => {
    const act = { markAll: noop, deleteAll: vi.fn() };
    expect(ids(bellHeadEntries({ unread: 0, deletable: false }, act))).toEqual(["bell-mark-all", "|", "bell-delete-all"]);
    expect(action(bellHeadEntries({ unread: 0, deletable: false }, act), "bell-mark-all").disabled).toBe(true);
    expect(action(bellHeadEntries({ unread: 3, deletable: false }, act), "bell-mark-all").disabled).toBe(false);
    expect(action(bellHeadEntries({ unread: 0, deletable: false }, act), "bell-delete-all").disabled).toBe(true);
    const del = action(bellHeadEntries({ unread: 0, deletable: true }, act), "bell-delete-all");
    expect(del.disabled).toBe(false);
    expect(del.label).toBe("Delete all");
    del.run();
    expect(act.deleteAll).toHaveBeenCalledTimes(1);
  });
});

describe("toastEntries", () => {
  it("dismisses, then copies the text", () => {
    const dismiss = vi.fn();
    const copy = vi.fn();
    const entries = toastEntries("Saved", { dismiss, copy });
    expect(ids(entries)).toEqual(["toast-dismiss", "|", "toast-copy"]);
    action(entries, "toast-dismiss").run();
    action(entries, "toast-copy").run();
    expect(dismiss).toHaveBeenCalledOnce();
    expect(copy).toHaveBeenCalledWith("Saved");
  });
  it("greys Copy text without text", () => {
    expect(action(toastEntries("", { dismiss: noop, copy: noop }), "toast-copy").disabled).toBe(true);
  });
});

describe("activityRowEntries", () => {
  const filters = { outcome: "refused" as const, plugin: "git", plugins: [{ id: "git", name: "Git" }, { id: "web", name: "Web" }] };
  it("copies the target and the reason, then the filters", () => {
    const copy = vi.fn();
    const entries = activityRowEntries({ target: "https://x:443/", reason: "not granted" }, filters, { copy, setOutcome: noop, setPlugin: noop });
    expect(ids(entries)).toEqual(["copy-target", "copy-reason", "|", "activity-filter"]);
    action(entries, "copy-target").run();
    action(entries, "copy-reason").run();
    expect(copy.mock.calls).toEqual([["https://x:443/"], ["not granted"]]);
  });
  it("leaves Copy reason out without one", () => {
    expect(ids(activityRowEntries({ target: "t" }, filters, { copy: noop, setOutcome: noop, setPlugin: noop }))).toEqual(["copy-target", "|", "activity-filter"]);
  });
  it("checks the filters in use and sets them", () => {
    const setOutcome = vi.fn();
    const setPlugin = vi.fn();
    const filter = submenu(activityRowEntries({ target: "t" }, filters, { copy: noop, setOutcome, setPlugin }), "activity-filter").items;
    expect(ids(filter)).toEqual(["outcome-all", "outcome-refused", "outcome-failed", "outcome-revoked", "|", "plugin-all", "plugin-git", "plugin-web"]);
    expect(filter.filter((e): e is MenuAction => e !== SEPARATOR && !isSubmenu(e) && e.checked === true).map((e) => e.id)).toEqual(["outcome-refused", "plugin-git"]);
    expect(action(filter, "plugin-web").label).toBe("Web");
    action(filter, "outcome-failed").run();
    action(filter, "plugin-all").run();
    expect(setOutcome).toHaveBeenCalledWith("failed");
    expect(setPlugin).toHaveBeenCalledWith(null);
  });
});

describe("status items", () => {
  it("names the settings page", () => {
    expect(action(statusEntries({ kind: "plugin", name: "Git" }, noop), "status-settings").label).toBe("Git settings");
    expect(action(statusEntries({ kind: "workspace" }, noop), "status-settings").label).toBe("Workspace settings");
    expect(action(statusEntries({ kind: "notifications" }, noop), "status-settings").label).toBe("Notification settings");
  });
  it("reloads a failed plugin, greyed while it reloads, then its settings", () => {
    const entries = failedPluginEntries("Git", { reload: noop, busy: true, settings: noop });
    expect(ids(entries)).toEqual(["reload-plugin", "|", "status-settings"]);
    expect(action(entries, "reload-plugin").disabled).toBe(true);
  });
});

describe("railEntries", () => {
  it("hides the shown pane, without Collapse (Hide does it)", () => {
    expect(ids(railEntries({ label: "Activity", shown: true, open: true }, { toggle: noop, collapse: noop }))).toEqual(["rail-hide"]);
  });
  it("shows another, and collapses the side while it is open", () => {
    const collapse = vi.fn();
    const entries = railEntries({ label: "Activity", shown: false, open: true }, { toggle: noop, collapse });
    expect(ids(entries)).toEqual(["rail-show", "|", "rail-collapse"]);
    expect(action(entries, "rail-show").label).toBe("Show Activity");
    action(entries, "rail-collapse").run();
    expect(collapse).toHaveBeenCalledOnce();
  });
  it("only shows while the side is collapsed", () => {
    expect(ids(railEntries({ label: "Conversations", shown: false, open: false }, { toggle: noop, collapse: noop }))).toEqual(["rail-show"]);
  });
});
