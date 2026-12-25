// @vitest-environment jsdom
// The bytes of a file a `file` card shows: its slices joined (state/shownFile.ts), refused when
// the server's answer is wrong, and saved through a download.

import type { AttachmentGetFileResult } from "@bindings/AttachmentGetFileResult";
import { afterEach, describe, expect, it, vi } from "vitest";
import { bytesOfBase64, fetchFileBytes, saveBytesAsDownload } from "../src/state/shownFile";

const b64 = (text: string) => btoa(text);
const slice = (over: Partial<AttachmentGetFileResult>): AttachmentGetFileResult => ({ name: "n.txt", size: 6, offset: 0, data: b64("abc"), complete: false, ...over });

describe("bytesOfBase64", () => {
  it("decodes base64 and refuses text that is none", () => {
    expect(Array.from(bytesOfBase64(b64("hi")) ?? [])).toEqual([104, 105]);
    expect(bytesOfBase64("%%%")).toBeNull();
  });
});

describe("fetchFileBytes", () => {
  it("asks again from where the last slice ended until one is complete", async () => {
    const asked: unknown[] = [];
    const answers = [slice({}), slice({ offset: 3, data: b64("def"), complete: true })];
    const bytes = await fetchFileBytes((p) => { asked.push(p); return Promise.resolve(answers.shift() as AttachmentGetFileResult); }, "c", "a");
    expect(new TextDecoder().decode(bytes)).toBe("abcdef");
    expect(asked).toEqual([{ conversation: "c", attachment: "a" }, { conversation: "c", attachment: "a", offset: 3 }]);
  });

  it("rejects an answer that does not read, moves backwards, does not decode or never ends", async () => {
    await expect(fetchFileBytes(() => Promise.resolve({} as AttachmentGetFileResult), "c", "a")).rejects.toThrow(/did not read/);
    await expect(fetchFileBytes(() => Promise.resolve(slice({ offset: 9 })), "c", "a")).rejects.toThrow(/did not read/);
    await expect(fetchFileBytes(() => Promise.resolve(slice({ data: "%%%" })), "c", "a")).rejects.toThrow(/decode/);
    await expect(fetchFileBytes(() => Promise.resolve(slice({ data: "" })), "c", "a")).rejects.toThrow(/did not end/);
  });

  it("lets the request's own failure through", async () => {
    await expect(fetchFileBytes(() => Promise.reject(new Error("gone")), "c", "a")).rejects.toThrow("gone");
  });
});

describe("saveBytesAsDownload", () => {
  afterEach(() => { vi.restoreAllMocks(); vi.useRealTimers(); });

  it("clicks a download link named for the file, then frees the URL", () => {
    vi.useFakeTimers();
    const create = vi.fn(() => "blob:x");
    const revoke = vi.fn();
    vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: create, revokeObjectURL: revoke }));
    let clicked: { download: string; href: string } | null = null;
    vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) { clicked = { download: this.download, href: this.href }; });
    saveBytesAsDownload(new Uint8Array([1]), "r.pdf", "application/pdf");
    expect(clicked).toEqual({ download: "r.pdf", href: "blob:x" });
    expect(document.querySelector("a")).toBeNull();
    vi.runAllTimers();
    expect(revoke).toHaveBeenCalledWith("blob:x");
  });
});
