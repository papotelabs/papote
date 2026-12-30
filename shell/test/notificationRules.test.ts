// What a bell entry does when it arrives: toast, sound, desktop notification, or nothing.

import type { NotificationParams } from "@bindings/NotificationParams";
import { describe, expect, it } from "vitest";
import { DEFAULT_PREFS, parsePrefs, type NotificationPrefs } from "../src/state/notificationPrefs";
import { cutText, quietNotice, reactionTo, type Moment, seenToDismiss, toastAfterDesktop } from "../src/state/notificationRules";

const NOW = new Date(2026, 10, 20, 14, 0).getTime();
const away: Moment = { now: NOW, front: false, onScreen: null };
const front: Moment = { now: NOW, front: true, onScreen: null };

function n(more: Partial<NotificationParams> = {}): NotificationParams {
  return { id: "n_1", kind: "needs-you", title: "Plan", at: NOW, read: false, workspace: "dev", conversation: "c_1", ...more };
}

function prefs(change: (p: NotificationPrefs) => void = () => undefined): NotificationPrefs {
  const p = parsePrefs(undefined);
  change(p);
  return p;
}

describe("toastAfterDesktop", () => {
  it("no toast once the system showed the desktop notification: it would greet the person on return", () => {
    expect(toastAfterDesktop({ toast: true }, true)).toBe(false);
  });

  it("the toast when no desktop notification was shown, or none was asked", () => {
    expect(toastAfterDesktop({ toast: true }, false)).toBe(true);
    expect(toastAfterDesktop({ toast: false }, false)).toBe(false);
  });
});

describe("reactionTo", () => {
  it("away from Papote: toast, sound and desktop, by the defaults", () => {
    // By default every toast hides after `toastSeconds` (8 s).
    expect(reactionTo(n(), DEFAULT_PREFS, away)).toEqual({ toast: true, toastMs: 8000, sound: "knock", desktop: true, dismiss: false });
    expect(reactionTo(n({ kind: "turn-finished" }), DEFAULT_PREFS, away)).toMatchObject({ toastMs: 8000, sound: "pop" });
    expect(reactionTo(n({ kind: "notice" }), DEFAULT_PREFS, away)).toEqual({ toast: true, toastMs: 8000, sound: null, desktop: false, dismiss: false });
  });

  it("a refusal notice raises nothing, whatever the kind's switches; a missing program or a locked store still reacts", () => {
    const refused: NonNullable<NotificationParams["refused"]> = { plugin: "codex", resource: "program", target: "codex" };
    const loud = prefs((p) => { p.kinds.notice = { ...p.kinds.notice, toast: true, sound: true, desktop: true }; });
    const NONE = { toast: false, toastMs: null, sound: null, desktop: false, dismiss: false };
    expect(quietNotice({ kind: "notice", refused })).toBe(true);
    expect(reactionTo(n({ kind: "notice", conversation: undefined, refused }), loud, away)).toEqual(NONE);
    expect(reactionTo(n({ kind: "notice", conversation: undefined, refused }), DEFAULT_PREFS, front)).toEqual(NONE);
    const missing = n({ kind: "notice", conversation: undefined, refused, programMissing: { plugin: "codex", program: "codex", reason: "codex is not found" } });
    expect(quietNotice(missing)).toBe(false);
    expect(reactionTo(missing, DEFAULT_PREFS, away).toast).toBe(true);
    expect(reactionTo(n({ kind: "notice", conversation: undefined, refused, secretStoreLocked: true }), DEFAULT_PREFS, away).toast).toBe(true);
    // Only a notice: another kind carrying the field is left to its rules.
    expect(quietNotice({ kind: "notify", refused })).toBe(false);
  });

  it("in front: the toast alone, unless sounds play always", () => {
    expect(reactionTo(n(), DEFAULT_PREFS, front)).toMatchObject({ toast: true, sound: null, desktop: false });
    expect(reactionTo(n(), prefs((p) => { p.soundOnlyAway = false; }), front).sound).toBe("knock");
  });

  it("nothing for an entry already read; only marked read for the conversation on screen", () => {
    expect(reactionTo(n({ read: true }), DEFAULT_PREFS, away)).toMatchObject({ toast: false, sound: null, desktop: false, dismiss: false });
    expect(reactionTo(n(), DEFAULT_PREFS, { ...front, onScreen: "c_1" })).toEqual({ toast: false, toastMs: null, sound: null, desktop: false, dismiss: true });
  });

  it("the open conversation while Papote is not in front: as any other entry, and not marked read", () => {
    const open: Moment = { ...away, onScreen: "c_1" };
    expect(reactionTo(n(), DEFAULT_PREFS, open)).toEqual(reactionTo(n(), DEFAULT_PREFS, away));
    expect(reactionTo(n(), DEFAULT_PREFS, open)).toEqual({ toast: true, toastMs: 8000, sound: "knock", desktop: true, dismiss: false });
    // The prefs still decide: a quiet workspace stays quiet, and nothing is marked read.
    expect(reactionTo(n(), prefs((p) => { p.workspaces.dev = "bell-only"; }), open)).toMatchObject({ toast: false, sound: null, desktop: false, dismiss: false });
  });

  it("follows each workspace's level", () => {
    const bellOnly = prefs((p) => { p.workspaces.dev = "bell-only"; });
    expect(reactionTo(n(), bellOnly, away).toast).toBe(false);
    const needs = prefs((p) => { p.workspaces.dev = "needs-me"; });
    expect(reactionTo(n(), needs, away).toast).toBe(true);
    expect(reactionTo(n({ kind: "notify" }), needs, away).toast).toBe(false);
    // Outside any workspace: everything.
    const outside = n();
    delete outside.workspace;
    expect(reactionTo(outside, bellOnly, away).toast).toBe(true);
  });

  it("Do not disturb silences everything; needs you through keeps its toast and sound", () => {
    const quiet = prefs((p) => { p.dndUntil = NOW + 1000; });
    expect(reactionTo(n(), quiet, away)).toMatchObject({ toast: false, sound: null, desktop: false });
    const through = prefs((p) => { p.dndUntil = NOW + 1000; p.needsYouThrough = true; });
    expect(reactionTo(n(), through, away)).toMatchObject({ toast: true, sound: "knock", desktop: false });
    expect(reactionTo(n({ kind: "notify" }), through, away).toast).toBe(false);
    // Expired: as if off.
    expect(reactionTo(n(), prefs((p) => { p.dndUntil = NOW - 1; }), away).toast).toBe(true);
  });

  it("follows the per-kind switches and the toast duration", () => {
    const p = prefs((x) => { x.kinds["needs-you"] = { toast: false, sound: false, soundName: "bell", desktop: false }; x.toastDuration = "all-10s"; x.toastSeconds = 15; });
    expect(reactionTo(n(), p, away)).toMatchObject({ toast: false, sound: null, desktop: false });
    expect(reactionTo(n({ kind: "notify" }), p, away).toastMs).toBe(15000);
    const turnOnly = prefs((x) => { x.toastDuration = "turn-6s"; x.toastSeconds = 4; });
    expect(reactionTo(n({ kind: "turn-finished" }), turnOnly, away).toastMs).toBe(4000);
    expect(reactionTo(n({ kind: "notify" }), turnOnly, away).toastMs).toBeNull();
    expect(reactionTo(n({ kind: "turn-finished" }), prefs((x) => { x.toastDuration = "stay"; }), away).toastMs).toBeNull();
  });
});

describe("cutText", () => {
  it("keeps one line and cuts with an ellipsis", () => {
    expect(cutText("a\n b  c", 10)).toBe("a b c");
    expect(cutText("x".repeat(150), 140)).toHaveLength(140);
    expect(cutText("x".repeat(150), 140).endsWith("…")).toBe(true);
  });
});

describe("seenToDismiss", () => {
  const e = (id: string, over: Partial<NotificationParams> = {}): NotificationParams => ({ id, kind: "turn-finished", title: "t", at: 0, read: false, conversation: "c_1", ...over });
  const entries = [e("n_3"), e("n_2", { read: true }), e("n_1"), e("n_0", { conversation: "c_2" }), e("n_9", { conversation: undefined })];

  it("removes every entry about the conversation on screen, read or not, the folded earlier ones too", () => {
    expect(seenToDismiss(entries, "c_1", new Set())).toEqual(["n_3", "n_2", "n_1"]);
    expect(seenToDismiss(entries, "c_2", new Set())).toEqual(["n_0"]);
  });
  it("removes nothing with no conversation on screen (none open, or Papote not in front)", () => {
    expect(seenToDismiss(entries, null, new Set())).toEqual([]);
  });
  it("does not ask again for what it asked while the conversation stays on screen", () => {
    expect(seenToDismiss(entries, "c_1", new Set(["n_3"]))).toEqual(["n_2", "n_1"]);
  });
});
