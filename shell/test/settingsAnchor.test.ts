import { describe, expect, it } from "vitest";
import { DETECT_ANCHOR, anchorSelector, grantProgramAnchor, programAnchor, settingAnchor } from "../src/state/settingsAnchor";
import { workspaceLinkRoute } from "../src/state/workspaceLink";

const escape = (s: string) => s.replace(/["\\]/g, "\\$&");

describe("settings anchors", () => {
  it("names the parts a link can point at", () => {
    expect(settingAnchor("command")).toBe("setting-command");
    expect(grantProgramAnchor("docker")).toBe("grant-program-docker");
    expect(programAnchor("docker")).toBe("program-docker");
    expect(DETECT_ANCHOR).toBe("detect-programs");
  });

  it("finds an anchor by data-anchor or id, and nothing for no fragment", () => {
    expect(anchorSelector("setting-command", escape)).toBe('[data-anchor="setting-command"], [id="setting-command"]');
    expect(anchorSelector('a"b', escape)).toBe('[data-anchor="a\\"b"], [id="a\\"b"]');
    expect(anchorSelector("", escape)).toBeNull();
  });

  it("keeps a workspace link's fragment on a Settings route", () => {
    expect(workspaceLinkRoute("papote:settings/plugins/docker#setting-command", "dev")).toBe("/settings/plugins/docker?ws=dev#setting-command");
    expect(workspaceLinkRoute("papote:settings/marketplace/docker#detect-programs", "dev")).toBe("/settings/marketplace/docker?ws=dev#detect-programs");
  });
});
