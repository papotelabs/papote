import { describe, expect, it } from "vitest";
import { keepConversationAcross, keepConversationWithin, keepTab, keepWorktree } from "../src/state/routes";

const here = (pathname: string, search = "") => ({ pathname, search });

describe("the open conversation stays open between pages framed on the same workspace", () => {
  it("keeps it from a tab to Settings framed on the workspace, and back", () => {
    expect(keepConversationAcross("/settings/papote/general?ws=dev", here("/w/dev/files", "?c=c_1"))).toBe("/settings/papote/general?ws=dev&c=c_1");
    expect(keepConversationAcross("/settings/plugins/git?ws=dev", here("/settings/papote/general", "?ws=dev&c=c_1"))).toBe("/settings/plugins/git?ws=dev&c=c_1");
    expect(keepConversationAcross("/w/dev/files", here("/settings/papote/general", "?ws=dev&c=c_1"))).toBe("/w/dev/files?c=c_1");
  });

  it("keeps it on a Settings address of the earlier flat list too, which is on its way to a Settings page", () => {
    expect(keepConversationAcross("/settings/general?ws=dev", here("/w/dev/files", "?c=c_1"))).toBe("/settings/general?ws=dev&c=c_1");
    expect(keepConversationAcross("/settings/mcp/linear?ws=dev", here("/w/dev/files", "?c=c_1"))).toBe("/settings/mcp/linear?ws=dev&c=c_1");
    expect(keepConversationAcross("/settings/agents?ws=other", here("/w/dev/files", "?c=c_1"))).toBe("/settings/agents?ws=other");
  });

  it("keeps the link's other parameters and fragment", () => {
    expect(keepConversationAcross("/settings/plugins/marketplace?ws=dev&q=a%20b#x", here("/w/dev", "?c=c_1"))).toBe("/settings/plugins/marketplace?ws=dev&q=a%20b&c=c_1#x");
  });

  it("closes it for another workspace, Home, or a Settings page of none", () => {
    expect(keepConversationAcross("/settings/general?ws=other", here("/w/dev/files", "?c=c_1"))).toBe("/settings/general?ws=other");
    expect(keepConversationAcross("/w/other/files", here("/w/dev/files", "?c=c_1"))).toBe("/w/other/files");
    expect(keepConversationAcross("/settings/general", here("/w/dev/files", "?c=c_1"))).toBe("/settings/general");
    expect(keepConversationAcross("/", here("/w/dev/files", "?c=c_1"))).toBe("/");
  });

  it("leaves a link with its own c, the same path, or no open conversation as it is", () => {
    expect(keepConversationAcross("/w/dev/git?c=c_2", here("/w/dev/files", "?c=c_1"))).toBe("/w/dev/git?c=c_2");
    expect(keepConversationAcross("/w/dev/files", here("/w/dev/files", "?c=c_1"))).toBe("/w/dev/files");
    expect(keepConversationAcross("/settings/general?ws=dev", here("/w/dev/files"))).toBe("/settings/general?ws=dev");
  });
});

describe("a notification's link keeps the tab shown", () => {
  it("opens the conversation on the tab and path shown, in the workspace on screen", () => {
    expect(keepTab("/w/dev?c=c_new", here("/w/dev/files/src/main.rs", "?c=c_old&pane=files%3Atree"))).toBe(
      "/w/dev/files/src/main.rs?c=c_new&pane=files%3Atree",
    );
  });

  it("closes the Activity pane for a conversation, and opens it for a notice", () => {
    expect(keepTab("/w/dev?c=c_new", here("/w/dev/files", "?rpane=activity&plugin=git"))).toBe("/w/dev/files?c=c_new");
    expect(keepTab("/w/dev?rpane=activity", here("/w/dev/files", "?c=c_old"))).toBe("/w/dev/files?rpane=activity");
  });

  it("takes the link's end action, so a card's button opens the end dialog from the tab shown, and drops one the link lacks", () => {
    expect(keepTab("/w/dev?c=c_1&end=push", here("/w/dev/git", "?c=c_1"))).toBe("/w/dev/git?c=c_1&end=push");
    expect(keepTab("/w/dev?c=c_1&end=push", here("/settings/plugins/git", "?ws=dev&c=c_1"), "dev")).toBe("/settings/plugins/git?ws=dev&c=c_1&end=push");
    expect(keepTab("/w/dev?c=c_2", here("/w/dev/git", "?c=c_1&end=merge"))).toBe("/w/dev/git?c=c_2");
  });

  it("keeps the link's fragment", () => {
    expect(keepTab("/w/dev?c=c_new#m_1", here("/w/dev/files"))).toBe("/w/dev/files?c=c_new#m_1");
  });

  it("opens in place on a Settings page framed on the workspace, when asked", () => {
    expect(keepTab("/w/dev?c=c_new", here("/settings/marketplace/git", "?ws=dev"), "dev")).toBe("/settings/marketplace/git?ws=dev&c=c_new");
    expect(keepTab("/w/dev?c=c_new", here("/settings/marketplace/git", "?ws=dev"))).toBe("/w/dev?c=c_new");
    expect(keepTab("/w/dev?c=c_new", here("/settings/marketplace/git", "?ws=other"), "other")).toBe("/w/dev?c=c_new");
  });

  it("leaves a link to another workspace, Home or a tab of its own as it is", () => {
    expect(keepTab("/w/other?c=c_new", here("/w/dev/files"))).toBe("/w/other?c=c_new");
    expect(keepTab("/?c=c_new", here("/w/dev/files"))).toBe("/?c=c_new");
    expect(keepTab("/w/dev/git?c=c_new", here("/w/dev/files"))).toBe("/w/dev/git?c=c_new");
    expect(keepTab("/w/dev?c=c_new", here("/settings/general"))).toBe("/w/dev?c=c_new");
  });
});

describe("the viewed worktree follows across the workspace's pages", () => {
  it("keeps wt, with c, from a tab to another tab and to Settings framed on the workspace", () => {
    expect(keepConversationAcross("/w/dev/git", here("/w/dev/files", "?c=c_1&wt=fix-x"))).toBe("/w/dev/git?c=c_1&wt=fix-x");
    expect(keepConversationAcross("/w/dev/git", here("/w/dev/files", "?wt=fix-x"))).toBe("/w/dev/git?wt=fix-x");
    expect(keepConversationAcross("/settings/general?ws=dev", here("/w/dev/files", "?wt=fix-x"))).toBe("/settings/general?ws=dev&wt=fix-x");
  });

  it("lets the target set or drop it, and leaves a same-path link alone", () => {
    expect(keepConversationAcross("/w/dev/git?wt=other", here("/w/dev/files", "?wt=fix-x"))).toBe("/w/dev/git?wt=other");
    expect(keepConversationAcross("/w/dev/git", here("/w/dev/files", "?wt=fix-x"), false)).toBe("/w/dev/git");
    expect(keepConversationAcross("/w/dev/files", here("/w/dev/files", "?wt=fix-x"))).toBe("/w/dev/files");
  });

  it("never carries it to another workspace, Home or another workspace's Settings", () => {
    const from = here("/w/dev/files", "?c=c_1&wt=fix-x");
    expect(keepConversationAcross("/w/other/files", from)).toBe("/w/other/files");
    expect(keepConversationAcross("/", from)).toBe("/");
    expect(keepConversationAcross("/settings/general?ws=other", from)).toBe("/settings/general?ws=other");
    expect(keepWorktree("/w/other/git", from)).toBe("/w/other/git");
    expect(keepWorktree("/", from)).toBe("/");
  });

  it("keepWorktree adds wt within the workspace only when the route sets none", () => {
    const from = here("/w/dev/files", "?wt=fix-x");
    expect(keepWorktree("/w/dev/git?c=c_2", from)).toBe("/w/dev/git?c=c_2&wt=fix-x");
    expect(keepWorktree("/w/dev/git?wt=y", from)).toBe("/w/dev/git?wt=y");
    expect(keepWorktree("/w/dev/git", here("/w/dev/files", "?c=c_1"))).toBe("/w/dev/git");
  });

  it("keepTab keeps wt of the tab shown when a bare workspace link names a conversation", () => {
    expect(keepTab("/w/dev?c=c_2", here("/w/dev/git", "?wt=fix-x"))).toBe("/w/dev/git?wt=fix-x&c=c_2");
  });
});

describe("a view's route keeps the conversation and the worktree on the path shown too", () => {
  const from = here("/w/dev/git/changes/a.rs", "?side=unstaged&c=c_1&wt=fix-x");

  it("keeps c and wt on the same path, where keepConversationAcross leaves the link alone", () => {
    expect(keepConversationAcross("/w/dev/git/changes/a.rs?side=staged", from)).toBe("/w/dev/git/changes/a.rs?side=staged");
    expect(keepConversationWithin("/w/dev/git/changes/a.rs?side=staged", from)).toBe("/w/dev/git/changes/a.rs?side=staged&c=c_1&wt=fix-x");
    expect(keepConversationWithin("/w/dev/git/changes/a.rs#L3", from)).toBe("/w/dev/git/changes/a.rs?c=c_1&wt=fix-x#L3");
    expect(keepConversationWithin("/settings/plugins/git?ws=dev", here("/settings/plugins/git", "?ws=dev&c=c_1&wt=fix-x"))).toBe("/settings/plugins/git?ws=dev&c=c_1&wt=fix-x");
  });

  it("answers as keepConversationAcross does on another path", () => {
    expect(keepConversationWithin("/w/dev/files", from)).toBe(keepConversationAcross("/w/dev/files", from));
    expect(keepConversationWithin("/settings/general?ws=dev", from)).toBe("/settings/general?ws=dev&c=c_1&wt=fix-x");
  });

  it("lets the route set either, and leaves wt out when told", () => {
    expect(keepConversationWithin("/w/dev/git/changes/a.rs?wt=other&c=c_2", from)).toBe("/w/dev/git/changes/a.rs?wt=other&c=c_2");
    expect(keepConversationWithin("/w/dev/git/changes/a.rs?wt=other", from)).toBe("/w/dev/git/changes/a.rs?wt=other&c=c_1");
    expect(keepConversationWithin("/w/dev/git/changes/a.rs", from, false)).toBe("/w/dev/git/changes/a.rs?c=c_1");
    expect(keepConversationWithin("/w/dev/git", here("/w/dev/git"))).toBe("/w/dev/git");
  });

  it("carries neither to another workspace, Home or another workspace's Settings", () => {
    expect(keepConversationWithin("/w/other/git/changes/a.rs", from)).toBe("/w/other/git/changes/a.rs");
    expect(keepConversationWithin("/", from)).toBe("/");
    expect(keepConversationWithin("/settings/general?ws=other", from)).toBe("/settings/general?ws=other");
    expect(keepConversationWithin("/settings/general", from)).toBe("/settings/general");
  });
});
