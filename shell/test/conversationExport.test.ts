// Export conversation: the file's text, the call then the save, the failure words, the download.

import { describe, expect, it, vi } from "vitest";
import type { ConversationExportResult } from "@bindings/ConversationExportResult";
import type { ConversationExport } from "@bindings/ConversationExport";
import { RpcFailure, codes } from "../src/api/rpc";
import { exportConversationTo, exportFailure, exportText, saveAsDownload } from "../src/state/conversationExport";

const explain = (e: unknown) => `explained: ${e instanceof Error ? e.message : String(e)}`;
// Only its JSON is read here, so a small stand-in of the document's shape is enough.
const document = { format: "papote-conversation", version: 1, title: "Fix the bug" } as unknown as ConversationExport;
const result: ConversationExportResult = { document, suggestedFileName: "fix-the-bug.papote-conversation.json" };

describe("exportText", () => {
  it("is the document as JSON two spaces deep, ending in a newline", () => {
    expect(exportText(result)).toBe(`${JSON.stringify(document, null, 2)}\n`);
    expect(exportText(result)).toContain('\n  "format": "papote-conversation"');
  });
});

describe("exportConversationTo", () => {
  it("fetches the conversation, then saves its text under the server's file name", async () => {
    const fetch = vi.fn(() => Promise.resolve(result));
    const save = vi.fn();
    const outcome = await exportConversationTo("c_1", { fetch, save, explain });
    expect(fetch).toHaveBeenCalledWith("c_1");
    expect(save).toHaveBeenCalledWith(exportText(result), "fix-the-bug.papote-conversation.json");
    expect(outcome).toEqual({ kind: "saved", fileName: "fix-the-bug.papote-conversation.json" });
  });
  it("saves nothing when the call fails, and says why", async () => {
    const save = vi.fn();
    const fetch = () => Promise.reject(new RpcFailure({ code: codes.notFound, message: "unknown conversation", data: undefined }));
    expect(await exportConversationTo("c_x", { fetch, save, explain })).toEqual({ kind: "failed", error: "This conversation no longer exists." });
    expect(save).not.toHaveBeenCalled();
  });
  it("says a failed save too", async () => {
    const save = () => { throw new Error("no room"); };
    const outcome = await exportConversationTo("c_1", { fetch: () => Promise.resolve(result), save, explain });
    expect(outcome).toEqual({ kind: "failed", error: "explained: no room" });
  });
});

describe("exportFailure", () => {
  it("leaves other failures to the shell's words", () => {
    expect(exportFailure(new RpcFailure({ code: codes.invalidParams, message: "bad", data: undefined }), explain)).toBe("explained: bad");
  });
});

describe("saveAsDownload", () => {
  it("clicks a hidden download link named after the file, then takes it away", () => {
    const clicked: { href: string; download: string }[] = [];
    const link = {
      href: "", download: "", hidden: false,
      click() { clicked.push({ href: this.href, download: this.download }); },
      remove: vi.fn(),
    };
    const doc = { createElement: vi.fn(() => link), body: { append: vi.fn() } } as unknown as Document;
    const create = vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:x");
    const revoke = vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => undefined);
    vi.useFakeTimers();
    try {
      saveAsDownload("{}\n", "a.papote-conversation.json", doc);
      expect(clicked).toEqual([{ href: "blob:x", download: "a.papote-conversation.json" }]);
      expect(link.hidden).toBe(true);
      expect(link.remove).toHaveBeenCalled();
      vi.runAllTimers();
      expect(revoke).toHaveBeenCalledWith("blob:x");
    } finally {
      vi.useRealTimers();
      create.mockRestore();
      revoke.mockRestore();
    }
  });
});
