// A plugin's tile (ui/settings/PluginLogo.tsx): the logo image, else its mark (pluginMark.test.ts),
// else its declared icon, else the puzzle (ui/lib/pluginIcons.tsx), and every first-party icon name resolves in the shell's set.

import { describe, expect, it } from "vitest";
import { iconFor } from "../src/ui/lib/Icon";
import { DEFAULT_PLUGIN_ICON, pluginIconName } from "../src/ui/lib/pluginIcons";

const FIRST_PARTY_ICONS = [
  "folder", "git-branch", "globe", "sparkles", "layout-dashboard", "workflow", "container", "pen-tool",
  "cog", "file-code", "book-open", "shield", "camera", "dices", "dice-5",
];

describe("the first-party plugin icons", () => {
  it.each(FIRST_PARTY_ICONS)("%s is drawn, not the placeholder", (name) => {
    expect(iconFor(name)).not.toBe(iconFor("no-such-icon"));
  });

  it("the default puzzle is drawn too", () => {
    expect(iconFor(DEFAULT_PLUGIN_ICON)).not.toBe(iconFor("no-such-icon"));
  });
});

describe("pluginIconName", () => {
  it("is the declared Lucide name", () => {
    expect(pluginIconName("workflow")).toBe("workflow");
  });

  it("is the puzzle when no icon is declared (a remote Marketplace entry)", () => {
    expect(pluginIconName(undefined)).toBe("puzzle");
    expect(pluginIconName(null)).toBe("puzzle");
    expect(pluginIconName("  ")).toBe("puzzle");
  });

  it("is the puzzle for a plugin-relative .svg path", () => {
    expect(pluginIconName("assets/icon.svg")).toBe("puzzle");
    expect(pluginIconName("icon.SVG")).toBe("puzzle");
  });
});

describe("the Monitor plugin's icons (plugins/monitor/plugin.json: the plugin, its tab, status items and panels)", () => {
  it.each(["activity", "cpu", "memory-stick", "hard-drive", "triangle-alert"])("%s is drawn, not the placeholder", (name) => {
    expect(iconFor(name)).not.toBe(iconFor("no-such-icon"));
  });
});

describe("the state icons (a run's state: running, succeeded, failed, stopped)", () => {
  it.each(["loader", "circle-check", "circle-x", "circle-stop"])("%s is drawn, not the placeholder", (name) => {
    expect(iconFor(name)).not.toBe(iconFor("no-such-icon"));
  });
});
