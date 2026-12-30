// @vitest-environment jsdom
// A plugin view's `navigate { route }` that stays in the workspace shown keeps the open
// conversation (`c`) and the viewed worktree (`wt`), the path already shown included: a
// double-click in the Git tab's Changes sends the same route twice, and the second one used to
// lead back to the main checkout and close the conversation. Through both ways in: a pane's or a
// status item's view (ui/plugins/viewHelpers.ts) and a tab's (ui/plugins/PluginTabPage.tsx),
// over the real router.

import type { PluginView } from "@bindings/PluginView";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { NavigateMessage } from "../src/plugins/protocol";

type Send = (m: NavigateMessage) => void;
const drawn = vi.hoisted((): { onNavigate: Send | undefined } => ({ onNavigate: undefined }));
// The view itself does not run: only what the tab's page does with its `navigate` is looked at.
vi.mock("../src/ui/plugins/RemoteView", () => ({
  RemoteView: (props: { onNavigate: Send }) => {
    drawn.onNavigate = props.onNavigate;
    return null;
  },
}));

import { navigate } from "../src/state/router";
import { PluginTabPage } from "../src/ui/plugins/PluginTabPage";
import { goToRoute } from "../src/ui/plugins/viewHelpers";

const C = "c_01MASTBNA2GPMHTYTM20232YF8";
const START = `/w/dev/git?wt=fix-x&c=${C}`;
const FILE = "/w/dev/git/changes/src/a.rs";

/** The address shown: its path and its parameters, in no order. */
function shown(): { path: string; query: Record<string, string> } {
  return { path: window.location.pathname, query: Object.fromEntries(new URLSearchParams(window.location.search)) };
}

/** The Git tab's `navigate`, as its page follows it. */
const fromTab: Send = (m) => {
  if (!drawn.onNavigate) throw new Error("the tab's view was not drawn");
  drawn.onNavigate(m);
};

let dispose: (() => void) | undefined;
beforeEach(() => {
  navigate(START, { exact: true });
  const host = document.createElement("div");
  document.body.append(host);
  const plugin = { id: "git", name: "Git", state: "running", error: null } as PluginView;
  dispose = render(() => createComponent(PluginTabPage, {
    workspace: "dev", workspaceName: "Dev", entry: { plugin, tab: { id: "git", title: "Git", view: "views/git.js" }, segment: "git" }, path: [], query: {},
  }), host);
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  drawn.onNavigate = undefined;
  document.body.innerHTML = "";
});

describe.each<[string, Send]>([
  ["a pane's or a status item's view", goToRoute],
  ["a tab's view", fromTab],
])("a route within the workspace shown, from %s", (_name, send) => {
  it("keeps the worktree and the conversation when the same route comes twice, and adds no history entry the second time", () => {
    send({ t: "navigate", route: `${FILE}?side=unstaged` });
    const once = { path: FILE, query: { side: "unstaged", wt: "fix-x", c: C } };
    expect(shown()).toEqual(once);
    const address = window.location.href;
    const entries = window.history.length;
    send({ t: "navigate", route: `${FILE}?side=unstaged` });
    expect(shown()).toEqual(once);
    expect(window.location.href).toBe(address);
    expect(window.history.length).toBe(entries);
  });

  it("keeps them on the same path with another query", () => {
    send({ t: "navigate", route: `${FILE}?side=unstaged` });
    send({ t: "navigate", route: `${FILE}?side=staged` });
    expect(shown()).toEqual({ path: FILE, query: { side: "staged", wt: "fix-x", c: C } });
    send({ t: "navigate", route: `${FILE}?side=staged&view=blame` });
    expect(shown()).toEqual({ path: FILE, query: { side: "staged", view: "blame", wt: "fix-x", c: C } });
    send({ t: "navigate", route: "/w/dev/git#top" });
    expect(shown()).toEqual({ path: "/w/dev/git", query: { wt: "fix-x", c: C } });
    expect(window.location.hash).toBe("#top");
  });

  it("reaches the main checkout for `worktree: null`, the conversation kept", () => {
    send({ t: "navigate", route: "/w/dev/git", worktree: null });
    expect(shown()).toEqual({ path: "/w/dev/git", query: { c: C } });
  });

  it("lets the view's own worktree, and a route's own wt and c, win", () => {
    send({ t: "navigate", route: "/w/dev/git", worktree: "other" });
    expect(shown()).toEqual({ path: "/w/dev/git", query: { wt: "other", c: C } });
    send({ t: "navigate", route: "/w/dev/git?wt=third&c=c_2" });
    expect(shown()).toEqual({ path: "/w/dev/git", query: { wt: "third", c: "c_2" } });
  });

  it("carries neither to another workspace, Home or a Settings page of another workspace", () => {
    send({ t: "navigate", route: "/w/other/git" });
    expect(shown()).toEqual({ path: "/w/other/git", query: {} });
    navigate(START, { exact: true });
    send({ t: "navigate", route: "/" });
    expect(shown()).toEqual({ path: "/", query: {} });
    navigate(START, { exact: true });
    send({ t: "navigate", route: "/settings/plugins/git?ws=other" });
    expect(shown()).toEqual({ path: "/settings/plugins/git", query: { ws: "other" } });
  });

  it("keeps `replace`: the address moves and no history entry is added", () => {
    const entries = window.history.length;
    send({ t: "navigate", route: `${FILE}?side=unstaged`, replace: true });
    expect(shown()).toEqual({ path: FILE, query: { side: "unstaged", wt: "fix-x", c: C } });
    expect(window.history.length).toBe(entries);
    send({ t: "navigate", route: `${FILE}?side=staged` });
    expect(window.history.length).toBe(entries + 1);
  });

  it("moves `wt` alone as before, the rest of the address kept", () => {
    send({ t: "navigate", worktree: "other" });
    expect(shown()).toEqual({ path: "/w/dev/git", query: { wt: "other", c: C } });
    send({ t: "navigate", worktree: null });
    expect(shown()).toEqual({ path: "/w/dev/git", query: { c: C } });
  });
});

describe("a move by `path` or `query`", () => {
  it("is a tab's, and keeps the shell's parameters as before", () => {
    fromTab({ t: "navigate", path: ["log"], query: { rev: "main" } });
    expect(shown()).toEqual({ path: "/w/dev/git/log", query: { rev: "main", wt: "fix-x", c: C } });
    fromTab({ t: "navigate", query: {}, worktree: null });
    expect(shown()).toEqual({ path: "/w/dev/git", query: { c: C } });
  });

  it("is ignored from a pane's or a status item's view", () => {
    goToRoute({ t: "navigate", path: ["log"] });
    expect(shown()).toEqual({ path: "/w/dev/git", query: { wt: "fix-x", c: C } });
  });
});
