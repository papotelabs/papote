// @vitest-environment jsdom
// Settings and the code editor are loaded when first used, not with the first screen.

import { describe, expect, it } from "vitest";
import appSource from "../src/ui/App.tsx?raw";
import remoteNodesSource from "../src/ui/plugins/RemoteNodes.tsx?raw";

const staticImport = (source: string, from: string) => new RegExp(`^import\\s[^;]*from\\s+["']${from}["']`, "m").test(source);

describe("lazy chunks", () => {
  it("App does not import SettingsView statically", () => {
    expect(staticImport(appSource, "./settings/SettingsView")).toBe(false);
    expect(appSource).toContain('import("./settings/SettingsView")');
  });

  it("RemoteNodes does not import the editor statically", () => {
    expect(staticImport(remoteNodesSource, "../../editor/CodeEditor")).toBe(false);
    expect(staticImport(remoteNodesSource, "../../editor/DiffView")).toBe(false);
    expect(remoteNodesSource).toContain('import("../../editor/CodeEditor")');
    expect(remoteNodesSource).toContain('import("../../editor/DiffView")');
  });

  it("the modules load with the names the lazy components pick", async () => {
    const [settings, editor, diff] = await Promise.all([
      import("../src/ui/settings/SettingsView"),
      import("../src/editor/CodeEditor"),
      import("../src/editor/DiffView"),
    ]);
    expect(typeof settings.SettingsView).toBe("function");
    expect(typeof editor.CodeEditor).toBe("function");
    expect(typeof diff.DiffView).toBe("function");
    // The first import transforms the whole Settings area and the editor: a ceiling, not a wait.
  }, 60_000);
});
