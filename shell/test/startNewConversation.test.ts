// The work area's "Ask the Assistant" and the `conversation.new` command (state/layout.ts
// startNewConversation): the open conversation closes, the panel opens from collapsed or as it
// was, another right pane closes, the New conversation form shows, and its message box is asked
// for the focus on each press, so a press while all that already holds still does something.

import { describe, expect, it, vi } from "vitest";

const nav = vi.hoisted(() => ({ calls: [] as string[], rightPane: null as string | null }));
vi.mock("../src/state/router", () => ({
  navigate: (href: string) => { nav.calls.push(href); },
  rightPaneParam: () => nav.rightPane,
  withRightPane: (pane: string | null) => `right:${pane ?? "none"}`,
  withConversation: (id: string | null) => `c:${id ?? "none"}`,
  framedWorkspace: () => null,
}));

const layout = await import("../src/state/layout");

describe("startNewConversation", () => {
  it("opens a collapsed panel on the New conversation form, the conversation closed", () => {
    nav.calls = [];
    layout.setCollapsed(true);
    layout.setStartingNew(false);
    layout.setPhoneConvo(false);
    layout.startNewConversation();
    expect(nav.calls).toEqual(["c:none"]);
    expect(layout.collapsed()).toBe(false);
    expect(layout.startingNew()).toBe(true);
    expect(layout.phoneConvo()).toBe(true);
  });

  it("closes another right pane", () => {
    nav.calls = [];
    nav.rightPane = "activity";
    layout.startNewConversation();
    expect(nav.calls).toEqual(["c:none", "right:none"]);
    nav.rightPane = null;
  });

  it("asks for the message box's focus again when the form is already open", () => {
    layout.setCollapsed(false);
    layout.setStartingNew(true);
    const before = layout.startFocus();
    layout.startNewConversation();
    expect(layout.startFocus()).toBe(before + 1);
  });
});
