// A view's link to a page of its own workspace, `papote:<route>` (state/workspaceLink.ts), and
// the scheme kept from plugins (state/linkText.ts).

import { describe, expect, it } from "vitest";
import { linkScheme, splitLinks } from "../src/state/linkText";
import { isWorkspaceLink, workspaceLinkRoute } from "../src/state/workspaceLink";

describe("a workspace link", () => {
  it("opens a Settings page about the view's workspace", () => {
    expect(workspaceLinkRoute("papote:settings/plugins/runner", "dev")).toBe("/settings/plugins/runner?ws=dev");
    expect(workspaceLinkRoute("papote:settings", "dev")).toBe("/settings?ws=dev");
    expect(workspaceLinkRoute("papote:settings/marketplace/runner?q=runs", "dev")).toBe("/settings/marketplace/runner?q=runs&ws=dev");
  });

  it("replaces a ws the link wrote, so a view cannot reach another workspace's settings", () => {
    expect(workspaceLinkRoute("papote:settings/plugins/runner?ws=other&ws=more", "dev")).toBe("/settings/plugins/runner?ws=dev");
  });

  it("opens a page of the workspace, with its query and fragment", () => {
    expect(workspaceLinkRoute("papote:files/.papote/dashboard", "dev")).toBe("/w/dev/files/.papote/dashboard");
    expect(workspaceLinkRoute("papote:files/src/main.rs?line=4#top", "dev")).toBe("/w/dev/files/src/main.rs?line=4#top");
    expect(workspaceLinkRoute("papote:", "dev")).toBe("/w/dev");
    expect(workspaceLinkRoute("PAPOTE:dashboard", "dev")).toBe("/w/dev/dashboard");
    expect(workspaceLinkRoute("papote:files/a%20b", "my ws")).toBe("/w/my%20ws/files/a%20b");
  });

  it("refuses a route that could leave the workspace or the app", () => {
    for (const bad of [
      "papote:/settings", "papote://host", "papote:files/../../settings", "papote:..", "papote:files/%2e%2E/x",
      "papote:files/.", "papote:files\\x", "papote:files//x", "papote:files/", "papote:files/a\u0000b", "papote:files/a\tb",
    ]) {
      expect(workspaceLinkRoute(bad, "dev"), bad).toBeNull();
    }
  });

  it("is nothing outside a workspace, and nothing for another scheme or a plain route", () => {
    expect(workspaceLinkRoute("papote:settings", null)).toBeNull();
    expect(workspaceLinkRoute("papote:settings", "")).toBeNull();
    expect(workspaceLinkRoute("file:src/main.rs", "dev")).toBeNull();
    expect(workspaceLinkRoute("/settings/plugins/runner", "dev")).toBeNull();
    expect(workspaceLinkRoute("papotex:settings", "dev")).toBeNull();
    expect([isWorkspaceLink("Papote:x"), isWorkspaceLink("papot:x")]).toEqual([true, false]);
  });

  it("is never a plugin's link, in a view or in a message", () => {
    expect(linkScheme("papote:settings/plugins/runner")).toBeNull();
    expect(splitLinks("see [[papote:settings]]")).toEqual([{ t: "text", value: "see [[papote:settings]]" }]);
  });
});
