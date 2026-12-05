import { describe, expect, it } from "vitest";
import { keepTab } from "../src/state/routes";

const here = (pathname: string, search = "") => ({ pathname, search });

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
