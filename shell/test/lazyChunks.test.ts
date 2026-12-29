// @vitest-environment jsdom
// Settings and the code editor are loaded when first used, not with the first screen.

import { describe, expect, it } from "vitest";
import appSource from "../src/ui/App.tsx?raw";
import remoteNodesSource from "../src/ui/plugins/RemoteNodes.tsx?raw";
import remoteLogNodeSource from "../src/ui/plugins/RemoteLogNode.tsx?raw";

/**
 * Whether `source` imports `from` statically: a `from "<from>"` in a statement (no `;` before it)
 * that starts with `import` at the start of a line.
 */
function staticImport(source: string, from: string): boolean {
  // The specifier holds no line break: a comment's `from "x` reaches no quote of the next line.
  return [...source.matchAll(/from\s+["']([^"'\n\r\u2028\u2029]*)["']/g)].some((m) => {
    if (m[1] !== from) return false;
    const start = source.lastIndexOf(";", m.index) + 1;
    // A line break before the statement's text, so its first line counts only when it starts the source.
    const statement = (start === 0 ? "\n" : "") + source.slice(start, m.index);
    return /[\n\r\u2028\u2029]import\s/.test(statement);
  });
}

describe("lazy chunks", () => {
  it("finds a static import, after a comment that opens a quote too", () => {
    const eager = 'import { SettingsView } from "./settings/SettingsView";\n';
    expect(staticImport(eager, "./settings/SettingsView")).toBe(true);
    expect(staticImport(`// loaded from "cache\n${eager}`, "./settings/SettingsView")).toBe(true);
    expect(staticImport(`// loaded from 'cache\r\n${eager}`, "./settings/SettingsView")).toBe(true);
    expect(staticImport('const View = lazy(() => import("./settings/SettingsView"));\n', "./settings/SettingsView")).toBe(false);
  });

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

  it("the log node does not import the log widget statically", () => {
    expect(staticImport(remoteNodesSource, "../../log/RemoteLog")).toBe(false);
    expect(staticImport(remoteLogNodeSource, "../../log/RemoteLog")).toBe(false);
    expect(remoteLogNodeSource).toContain('import("../../log/RemoteLog")');
  });

  it("the modules load with the names the lazy components pick", async () => {
    const [settings, editor, diff, log] = await Promise.all([
      import("../src/ui/settings/SettingsView"),
      import("../src/editor/CodeEditor"),
      import("../src/editor/DiffView"),
      import("../src/log/RemoteLog"),
    ]);
    expect(typeof settings.SettingsView).toBe("function");
    expect(typeof editor.CodeEditor).toBe("function");
    expect(typeof diff.DiffView).toBe("function");
    expect(typeof log.RemoteLog).toBe("function");
    // The first import transforms the whole Settings area and the editor: a ceiling, not a wait.
  }, 60_000);
});
