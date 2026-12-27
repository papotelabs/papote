// @vitest-environment jsdom
// Removing a plugin (state/plugins.ts) reaches the editor's document store through
// state/pluginRemoval.ts once the store is loaded; with no listener it does nothing.

import { afterEach, describe, expect, it, vi } from "vitest";
import type { Call } from "../src/editor/document";
import { closeDocument, docKey, findDocument, openDocument } from "../src/editor/session";
import { connection } from "../src/state/client";
import { onPluginRemoved, pluginRemoved } from "../src/state/pluginRemoval";
import { removePlugin } from "../src/state/plugins";

const call: Call = () => Promise.resolve({ version: "v1", size: 1, lines: 1, eol: "\n", encoding: "utf-8", mode: "buffer", text: "a" });

afterEach(() => {
  vi.restoreAllMocks();
  closeDocument(docKey("w", "files", "a"));
  closeDocument(docKey("w", "other", "a"));
});

describe("removePlugin", () => {
  it("closes the removed plugin's documents, and only its", async () => {
    const request = vi.spyOn(connection, "request").mockResolvedValue(undefined);
    openDocument(docKey("w", "files", "a"), "a.rs", "ed", call);
    openDocument(docKey("w", "other", "a"), "a.rs", "ed", call);
    await removePlugin("w", "files");
    expect(request).toHaveBeenCalledWith("plugin.remove", { workspace: "w", plugin: "files" });
    expect(findDocument(docKey("w", "files", "a"))).toBeUndefined();
    expect(findDocument(docKey("w", "other", "a"))).toBeDefined();
  });
});

describe("pluginRemoved", () => {
  it("tells each listener the workspace and plugin, until it stops", () => {
    const seen = vi.fn();
    const stop = onPluginRemoved(seen);
    pluginRemoved("w", "p");
    expect(seen).toHaveBeenCalledWith("w", "p");
    stop();
    pluginRemoved("w", "p");
    expect(seen).toHaveBeenCalledTimes(1);
  });
});
