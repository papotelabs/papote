import { describe, expect, it } from "vitest";
import { keepConversation } from "../src/state/routes";

describe("keepConversation", () => {
  it("keeps c, and wt within the workspace the page holds", () => {
    expect(keepConversation("/w/dev/git", "?c=c_1&wt=fix-x", "/w/dev/files")).toBe("/w/dev/git?c=c_1&wt=fix-x");
    expect(keepConversation("/w/dev/git?wt=y", "?wt=fix-x", "/w/dev/files")).toBe("/w/dev/git?wt=y");
  });

  it("drops wt for another workspace, Home or another workspace's Settings, c as before", () => {
    expect(keepConversation("/w/other/git", "?c=c_1&wt=fix-x", "/w/dev/files")).toBe("/w/other/git?c=c_1");
    expect(keepConversation("/", "?wt=fix-x", "/w/dev/files")).toBe("/");
    expect(keepConversation("/settings/general?ws=other", "?wt=fix-x", "/w/dev/files")).toBe("/settings/general?ws=other");
  });
});
