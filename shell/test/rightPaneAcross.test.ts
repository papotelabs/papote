// The right bar's pane (`rpane`, with Activity's `plugin`) is the frame's, as the open conversation
// is (state/routes.ts `keepConversationWithin`): a move to another tab or page of the same
// workspace leaves it open; a link that names a right pane, another workspace or Home does not.

import { describe, expect, it } from "vitest";
import { keepConversationAcross, keepConversationWithin } from "../src/state/routes";

const here = (pathname: string, search = "") => ({ pathname, search });

describe("the right pane across pages of a workspace", () => {
  it("stays open on a move to another tab or a Settings page framed on the workspace", () => {
    expect(keepConversationAcross("/w/dev/git", here("/w/dev/files", "?rpane=git:history"))).toBe("/w/dev/git?rpane=git%3Ahistory");
    expect(keepConversationAcross("/w/dev/git", here("/w/dev/files", "?c=c_1&rpane=activity&plugin=git"))).toBe("/w/dev/git?c=c_1&rpane=activity&plugin=git");
    expect(keepConversationAcross("/settings/general?ws=dev", here("/w/dev/files", "?rpane=activity"))).toBe("/settings/general?ws=dev&rpane=activity");
    expect(keepConversationWithin("/w/dev/files/a.rs", here("/w/dev/files", "?rpane=git:history"), false)).toBe("/w/dev/files/a.rs?rpane=git%3Ahistory");
  });

  it("gives way to a right pane the link names, with its own filter or none", () => {
    expect(keepConversationAcross("/w/dev/git?rpane=git:history", here("/w/dev/files", "?rpane=activity&plugin=git"))).toBe("/w/dev/git?rpane=git:history");
    expect(keepConversationAcross("/w/dev/git?rpane=activity&plugin=files", here("/w/dev/files", "?rpane=activity&plugin=git"))).toBe("/w/dev/git?rpane=activity&plugin=files");
  });

  it("closes on a move to another workspace or Home, and on the same path (closing it)", () => {
    expect(keepConversationAcross("/w/other/files", here("/w/dev/files", "?rpane=activity"))).toBe("/w/other/files");
    expect(keepConversationAcross("/", here("/w/dev/files", "?rpane=activity"))).toBe("/");
    expect(keepConversationAcross("/w/dev/files", here("/w/dev/files", "?rpane=activity"))).toBe("/w/dev/files");
  });
});
