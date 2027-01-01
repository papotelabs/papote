// @vitest-environment jsdom
// The frame's drafts kept across a reload: the header search's (state/paletteDraft.ts), the New
// workspace dialog's (state/newWorkspaceFlowDraft.ts) and the workspace Rename dialog's
// (ui/workspace/renameDraft.ts). Each "page" is a fresh load of the modules, as a reload is.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const DRAFT_MS = 300;

beforeEach(() => {
  localStorage.clear();
  sessionStorage.clear();
  vi.useFakeTimers();
});
afterEach(() => {
  vi.useRealTimers();
  localStorage.clear();
});

async function page() {
  vi.resetModules();
  const palette = await import("../src/state/paletteDraft");
  const flow = await import("../src/state/newWorkspaceFlowDraft");
  const rename = await import("../src/ui/workspace/renameDraft");
  const secret = await import("../src/state/secretConversation");
  return { ...palette, ...flow, ...rename, markSecret: secret.markSecret };
}

const TICKS = { dashboard: true, files: true, git: true, terminal: true };

describe("the header search's draft", () => {
  it("comes back over the same workspace, and not over another", async () => {
    const first = await page();
    first.keepPaletteDraft({ text: "deploy", kind: "files", row: "file:a.ts" }, "/w/alpha/files");
    vi.advanceTimersByTime(DRAFT_MS);
    const other = await page();
    expect(other.readPaletteDraft("/w/beta")).toBeNull();
    // Read over another workspace, it is gone for good.
    const again = await page();
    expect(again.readPaletteDraft("/w/alpha")).toBeNull();
  });

  it("is kept as typed and removed at once when closed", async () => {
    const first = await page();
    first.keepPaletteDraft({ text: "deploy", kind: null, row: null }, "/w/alpha/files");
    vi.advanceTimersByTime(DRAFT_MS);
    const second = await page();
    expect(second.readPaletteDraft("/w/alpha?c=x")).toEqual({ text: "deploy", kind: null, row: null });
    second.keepPaletteDraft(null, "/w/alpha");
    const third = await page();
    expect(third.readPaletteDraft("/w/alpha")).toBeNull();
  });

  it("keeps nothing empty, nothing over a secret conversation, and no over-long key", async () => {
    const first = await page();
    first.keepPaletteDraft({ text: "", kind: null, row: null }, "/");
    vi.advanceTimersByTime(DRAFT_MS);
    expect((await page()).readPaletteDraft("/")).toBeNull();
    const second = await page();
    second.markSecret("c_secret");
    second.keepPaletteDraft({ text: "hidden", kind: null, row: null }, "/?c=c_secret");
    vi.advanceTimersByTime(DRAFT_MS);
    const all = Array.from({ length: localStorage.length }, (_, i) => localStorage.getItem(localStorage.key(i) ?? "") ?? "");
    expect(all.join("\n")).not.toContain("hidden");
    const third = await page();
    third.keepPaletteDraft({ text: "x", kind: "k".repeat(600), row: "r" }, "/");
    vi.advanceTimersByTime(DRAFT_MS);
    expect((await page()).readPaletteDraft("/")).toEqual({ text: "x", kind: null, row: "r" });
  });
});

describe("the New workspace dialog's draft", () => {
  it("opens again from where it was left, with the form as typed", async () => {
    const first = await page();
    first.openNewWorkspace("home");
    first.keepNewWorkspaceDraft("home", { name: "Notes", folder: "C:\\notes", ticks: { ...TICKS, git: false } }, TICKS);
    vi.advanceTimersByTime(DRAFT_MS);
    const second = await page();
    expect(second.newWorkspaceOpen("home")).toBe(true);
    expect(second.newWorkspaceOpen("topbar")).toBe(false);
    expect(second.newWorkspaceDraft("home")).toEqual({ name: "Notes", folder: "C:\\notes", ticks: { ...TICKS, git: false } });
    expect(second.newWorkspaceDraft("topbar")).toBeNull();
  });

  it("is removed when cancelled, when sent, and when nothing is typed", async () => {
    const first = await page();
    first.openNewWorkspace("topbar");
    first.keepNewWorkspaceDraft("topbar", { name: "A", folder: "", ticks: TICKS }, TICKS);
    first.closeNewWorkspace();
    expect((await page()).newWorkspaceOpen("topbar")).toBe(false);
    const second = await page();
    second.openNewWorkspace("topbar");
    second.keepNewWorkspaceDraft("topbar", { name: "A", folder: "", ticks: TICKS }, TICKS);
    vi.advanceTimersByTime(DRAFT_MS);
    second.keepNewWorkspaceDraft("topbar", null, TICKS);
    expect((await page()).newWorkspaceDraft("topbar")).toBeNull();
    const third = await page();
    third.openNewWorkspace("home");
    third.keepNewWorkspaceDraft("home", { name: "", folder: "", ticks: TICKS }, TICKS);
    vi.advanceTimersByTime(DRAFT_MS);
    expect((await page()).newWorkspaceOpen("home")).toBe(false);
  });

  it("ignores a form of a dialog not open, and opening elsewhere drops the other's draft", async () => {
    const first = await page();
    first.keepNewWorkspaceDraft("home", { name: "A", folder: "", ticks: TICKS }, TICKS);
    vi.advanceTimersByTime(DRAFT_MS);
    expect((await page()).newWorkspaceDraft("home")).toBeNull();
    const second = await page();
    second.openNewWorkspace("home");
    second.keepNewWorkspaceDraft("home", { name: "A", folder: "", ticks: TICKS }, TICKS);
    vi.advanceTimersByTime(DRAFT_MS);
    const third = await page();
    third.openNewWorkspace("topbar");
    expect(third.newWorkspaceDraft("home")).toBeNull();
  });

  it("reads a broken draft as none", async () => {
    localStorage.setItem("papote.ui.frame.newWorkspace.draft", JSON.stringify({ opener: "home", name: "A", folder: "", ticks: { git: true } }));
    const first = await page();
    expect(first.newWorkspaceOpen("home")).toBe(false);
  });
});

describe("the Rename dialog's draft", () => {
  it("is kept for its menu, and goes when the name is back or it is cleared", async () => {
    const first = await page();
    first.keepRenameDraft("ws-card-menu", "alpha", "Alpha 2", "Alpha");
    vi.advanceTimersByTime(DRAFT_MS);
    const second = await page();
    expect(second.renameDraftOf("ws-card-menu")).toEqual({ menu: "ws-card-menu", slug: "alpha", text: "Alpha 2" });
    expect(second.renameDraftOf("ws-switcher-menu")).toBeNull();
    expect(second.renameDraftOf(undefined)).toBeNull();
    second.clearRenameDraft("ws-switcher-menu");
    expect(second.renameDraftOf("ws-card-menu")).not.toBeNull();
    second.keepRenameDraft("ws-card-menu", "alpha", "Alpha", "Alpha");
    expect((await page()).renameDraftOf("ws-card-menu")).toBeNull();
  });

  it("keeps nothing without a menu", async () => {
    const first = await page();
    first.keepRenameDraft(undefined, "alpha", "B", "Alpha");
    vi.advanceTimersByTime(DRAFT_MS);
    expect(localStorage.length).toBe(0);
  });
});
