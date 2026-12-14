// `workspaceLink`: a `ui-link` href to a page of the view's own workspace, its segments encoded.

import { describe, expect, it } from "vitest";
import { PLUGIN_SETTINGS_SEGMENT, WORKSPACE_LINK_SCHEME, workspaceLink } from "../src/links";
import * as view from "../src/view/index";

describe("workspaceLink", () => {
  it("writes papote: and the segments, each percent-encoded", () => {
    expect(workspaceLink(["settings", "plugins", PLUGIN_SETTINGS_SEGMENT, "runner"])).toBe("papote:settings/plugins/plugin/runner");
    // The earlier form, which the shell still leads to the same page, is still written as given.
    expect(workspaceLink(["settings", "plugins", "runner"])).toBe("papote:settings/plugins/runner");
    expect(workspaceLink(["files", ".papote", "dashboard"])).toBe("papote:files/.papote/dashboard");
    expect(workspaceLink(["files", "a b/c#d?e"])).toBe("papote:files/a%20b%2Fc%23d%3Fe");
    expect(workspaceLink([])).toBe("papote:");
  });

  it("adds a query when one is given", () => {
    expect(workspaceLink(["settings", "marketplace", "runner"], { q: "runs & more" })).toBe("papote:settings/marketplace/runner?q=runs+%26+more");
    expect(workspaceLink(["files"], {})).toBe("papote:files");
  });

  it("is offered to views", () => {
    expect(view.workspaceLink).toBe(workspaceLink);
    expect(WORKSPACE_LINK_SCHEME).toBe("papote");
  });
});
