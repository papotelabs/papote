// Settings › This workspace › Messages: the wait for another conversation's answer, checked as
// `settings.set` will (1 to 240 minutes, default 10) and saved once, only when it changed.

import type { SettingsPatch } from "@bindings/SettingsPatch";
import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";
import { describe, expect, it } from "vitest";
import { MESSAGE_FIELDS, checkMessages, isMessageDefault, saveMessages } from "../src/state/messageSettings";
import { mss } from "../src/ui/settings/messageSettingsStrings";

const saved = { messageWaitMinutes: 10 } as WorkspaceSettings;

function recorder() {
  const sent: { workspace: string; patch: SettingsPatch }[] = [];
  const request = (workspace: string, patch: SettingsPatch) => {
    sent.push({ workspace, patch });
    return Promise.resolve(null);
  };
  return { sent, request };
}

describe("the Messages field", () => {
  it("has the server's bounds and default", () => {
    expect(MESSAGE_FIELDS.map((f) => [f.key, f.min, f.max, f.default])).toEqual([["messageWaitMinutes", 1, 240, 10]]);
  });
  it("has a label and a hint in the catalogue", () => {
    expect(mss("messageWaitMinutes.label")).not.toBe("");
    // In plain words: no tool name.
    expect(mss("messageWaitMinutes.hint")).toContain("waits for its answer");
    expect(mss("messageWaitMinutes.hint")).not.toContain("send_message");
  });
  it("knows its default as typed", () => {
    const f = MESSAGE_FIELDS[0];
    if (!f) throw new Error("no field");
    expect(isMessageDefault(f, " 10 ")).toBe(true);
    expect(isMessageDefault(f, "11")).toBe(false);
  });
});

describe("checkMessages", () => {
  it("sends nothing for no draft or the saved value", () => {
    expect(checkMessages({}, saved)).toEqual({ ok: true, patch: {} });
    expect(checkMessages({ messageWaitMinutes: "10" }, saved)).toEqual({ ok: true, patch: {} });
  });
  it("takes the bounds", () => {
    expect(checkMessages({ messageWaitMinutes: "1" }, saved)).toEqual({ ok: true, patch: { messageWaitMinutes: 1 } });
    expect(checkMessages({ messageWaitMinutes: "240" }, saved)).toEqual({ ok: true, patch: { messageWaitMinutes: 240 } });
  });
  it("refuses a value outside them, with the unit", () => {
    const low = checkMessages({ messageWaitMinutes: "0" }, saved);
    const high = checkMessages({ messageWaitMinutes: "241" }, saved);
    expect(low.ok || high.ok).toBe(false);
    if (low.ok || high.ok) return;
    expect(low.errors.messageWaitMinutes).toContain("1 minute");
    expect(high.errors.messageWaitMinutes).toContain("240 minutes");
  });
  it("refuses what is not a whole number, and an empty field", () => {
    for (const text of ["", "1.5", "1e2", "-3", "abc"]) {
      expect(checkMessages({ messageWaitMinutes: text }, saved).ok).toBe(false);
    }
  });
});

describe("saveMessages", () => {
  it("sends one settings.set with the change", async () => {
    const { sent, request } = recorder();
    expect(await saveMessages("dev", { messageWaitMinutes: "30" }, saved, request)).toEqual({ kind: "saved", patch: { messageWaitMinutes: 30 } });
    expect(sent).toEqual([{ workspace: "dev", patch: { messageWaitMinutes: 30 } }]);
  });
  it("sends nothing for an invalid draft", async () => {
    const { sent, request } = recorder();
    expect((await saveMessages("dev", { messageWaitMinutes: "0" }, saved, request)).kind).toBe("invalid");
    expect(sent).toEqual([]);
  });
});
