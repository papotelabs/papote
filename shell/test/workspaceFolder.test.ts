// Settings › This workspace › Folder: what Save and Clear send through `settings.set`, and the
// server's refusal kept as it said it.

import type { SettingsPatch } from "@bindings/SettingsPatch";
import { describe, expect, it } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { messageOf } from "../src/state/client";
import {
  clearButton,
  folderFieldText,
  folderPatch,
  pendingAfterSave,
  saveFolder,
  shownFolder,
} from "../src/state/workspaceFolder";

function recorder() {
  const sent: { workspace: string; patch: SettingsPatch }[] = [];
  const request = (workspace: string, patch: SettingsPatch) => {
    sent.push({ workspace, patch });
    return Promise.resolve(null);
  };
  return { sent, request };
}

describe("folderPatch", () => {
  it("sends a typed path, trimmed", () => {
    expect(folderPatch("  C:\\work\\dev ", null)).toEqual({ ok: true, patch: { folder: "C:\\work\\dev" } });
  });

  it("sends nothing when untouched or the same as saved", () => {
    expect(folderPatch(null, "C:\\a")).toEqual({ ok: true, patch: null });
    expect(folderPatch("C:\\a", "C:\\a")).toEqual({ ok: true, patch: null });
  });

  it("refuses a blank path", () => {
    expect(folderPatch("   ", null)).toEqual({ ok: false, error: "Enter the folder's full path." });
    expect(folderPatch("", "C:\\a")).toEqual({
      ok: false,
      error: "Enter the folder's full path, or use Clear to remove it.",
    });
  });

  it("refuses an untouched empty field when no folder is saved", () => {
    expect(folderPatch(null, null)).toEqual({ ok: false, error: "Enter the folder's full path." });
  });
});

describe("saveFolder", () => {
  it("sets the folder once", async () => {
    const r = recorder();
    const out = await saveFolder("dev", "C:\\work", null, false, r.request);
    expect(out).toEqual({ kind: "saved", folder: "C:\\work" });
    expect(r.sent).toEqual([{ workspace: "dev", patch: { folder: "C:\\work" } }]);
  });

  it("clears with null, and only when one is set", async () => {
    const r = recorder();
    expect(await saveFolder("dev", "ignored", "C:\\work", true, r.request)).toEqual({ kind: "saved", folder: null });
    expect(r.sent).toEqual([{ workspace: "dev", patch: { folder: null } }]);
    expect(await saveFolder("dev", null, null, true, r.request)).toEqual({ kind: "unchanged" });
    expect(r.sent).toHaveLength(1);
  });

  it("sends nothing for a blank path", async () => {
    const r = recorder();
    expect((await saveFolder("dev", "", null, false, r.request)).kind).toBe("invalid");
    expect(r.sent).toHaveLength(0);
  });

  it("says the field is empty, not unchanged, when nothing is typed or saved", async () => {
    const r = recorder();
    expect(await saveFolder("dev", null, null, false, r.request)).toEqual({
      kind: "invalid",
      error: "Enter the folder's full path.",
    });
    expect(r.sent).toHaveLength(0);
  });

  it("keeps the server's refusal as it said it", async () => {
    const refusal = new RpcFailure({ code: codes.invalidParams, message: "the folder C:\\nope does not exist" });
    const out = await saveFolder("dev", "C:\\nope", null, false, () => Promise.reject(refusal));
    expect(out.kind).toBe("failed");
    if (out.kind === "failed") expect(messageOf(out.error)).toBe("the folder C:\\nope does not exist");
  });
});

describe("saveFolder clearing, refused", () => {
  it("sends the clear once and keeps the refusal, saving nothing", async () => {
    const sent: SettingsPatch[] = [];
    const refusal = new RpcFailure({ code: codes.invalidParams, message: "the workspace is gone" });
    const out = await saveFolder("dev", null, "C:\\work", true, (_ws, patch) => {
      sent.push(patch);
      return Promise.reject(refusal);
    });
    expect(sent).toEqual([{ folder: null }]);
    expect(out.kind).toBe("failed");
    if (out.kind === "failed") expect(messageOf(out.error)).toBe("the workspace is gone");
  });
});

describe("Current folder and Clear after a save", () => {
  it("shows None and hides Clear after Clear, before the patch lands", () => {
    const pending = pendingAfterSave(null, "C:\\old");
    expect(shownFolder(pending, "C:\\old")).toBeNull();
    expect(clearButton(pending, "C:\\old")).toBe("hidden");
  });

  it("shows the folder just saved, Clear disabled, before the patch lands", () => {
    const pending = pendingAfterSave("C:\\new", "C:\\old");
    expect(shownFolder(pending, "C:\\old")).toBe("C:\\new");
    expect(clearButton(pending, "C:\\old")).toBe("disabled");
    // First folder ever: Clear appears, disabled, until the snapshot has it.
    expect(clearButton(pendingAfterSave("C:\\new", null), null)).toBe("disabled");
  });

  it("shows the snapshot once the patch lands", () => {
    expect(shownFolder(undefined, "C:\\new")).toBe("C:\\new");
    expect(clearButton(undefined, "C:\\new")).toBe("enabled");
    expect(shownFolder(undefined, null)).toBeNull();
    expect(clearButton(undefined, null)).toBe("hidden");
  });
});

describe("the field after a save", () => {
  it("shows the folder just saved until the snapshot has it", () => {
    const pending = pendingAfterSave("C:\\new", "C:\\old");
    expect(pending).toBe("C:\\new");
    expect(folderFieldText(null, pending, "C:\\old")).toBe("C:\\new");
  });

  it("shows an empty field after Clear until the snapshot has it", () => {
    const pending = pendingAfterSave(null, "C:\\old");
    expect(pending).toBe("");
    expect(folderFieldText(null, pending, "C:\\old")).toBe("");
  });

  it("shows the snapshot when its patch came before the answer", () => {
    expect(pendingAfterSave("C:\\new", "C:\\new")).toBeUndefined();
    expect(pendingAfterSave(null, null)).toBeUndefined();
  });

  it("puts what is typed before anything else", () => {
    expect(folderFieldText("C:\\typing", "C:\\new", "C:\\old")).toBe("C:\\typing");
    expect(folderFieldText(null, undefined, "C:\\old")).toBe("C:\\old");
    expect(folderFieldText(null, undefined, null)).toBe("");
  });
});
