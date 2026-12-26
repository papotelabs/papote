// What the New conversation form reads of its staged images and files (ui/dock/stagedFiles.ts
// `stagedReads`): the blobs Start uploads, and why they cannot go where the form starts now.

import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";
import type { FileAdmit } from "../src/state/draftFiles";
import { stagedReads } from "../src/ui/dock/stagedFiles";

describe("stagedReads", () => {
  it("gives the blobs of the list", () => {
    const a = new Blob(["a"]);
    const b = new Blob(["b"]);
    const { blobs } = stagedReads(() => [{ blob: a }, { blob: b }], () => ({ ok: true }));
    expect(blobs()).toEqual([a, b]);
  });

  it("refuses nothing when the list is empty, whatever the form says", () => {
    const { refused } = stagedReads(() => [], () => ({ ok: false, reason: "No." }));
    expect(refused()).toBeNull();
  });

  it("says why the list cannot go, asking the form each time", () => {
    createRoot((end) => {
      const [admit, setAdmit] = createSignal<FileAdmit>({ ok: true });
      const { refused } = stagedReads(() => [{ blob: new Blob(["a"]) }], admit);
      expect(refused()).toBeNull();
      setAdmit({ ok: false, reason: "Only in a workspace." });
      expect(refused()).toBe("Only in a workspace.");
      end();
    });
  });
});
