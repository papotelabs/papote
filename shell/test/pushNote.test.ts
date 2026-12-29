// What a push shows (src/push/note.ts) and the click message it carries (src/push/message.ts):
// the payload checked, the words and place made by the shell's own functions, and always a
// notification, a plain one for what does not read.

import { describe, expect, it } from "vitest";
import { PUSH_CLICK, pushClick, pushClickOf, safeHref } from "../src/push/message";
import { GENERIC_TAG, TEST_TAG, genericNote, noteOf, payloadOfEvent, readPayload } from "../src/push/note";
import { desktopText } from "../src/state/bellLinks";

const ENTRY = "n_01JD3X9A2K0000000000000000";

describe("a push's payload", () => {
  it("reads version 1, leaving out a field of the wrong shape", () => {
    expect(readPayload({ v: 1, id: ENTRY, kind: "needs-you", workspace: "dev", conversation: "c_5", title: "Plan", body: "Which?", workspaceName: "Dev", extra: 1 })).toEqual({
      v: 1, id: ENTRY, kind: "needs-you", workspace: "dev", conversation: "c_5", title: "Plan", body: "Which?", workspaceName: "Dev",
    });
    expect(readPayload({ v: 1, id: "x", kind: "party", workspace: "Not A Slug", conversation: "nope", title: 3, test: "yes" })).toEqual({ v: 1 });
    expect(readPayload({ v: 1, test: true })).toEqual({ v: 1, test: true });
    expect(readPayload({ v: 1, title: "x".repeat(5000) })).toEqual({ v: 1 });
  });

  it("is none for another version, or what is not an object", () => {
    expect(readPayload({ v: 2, id: ENTRY })).toBeNull();
    expect(readPayload([1])).toBeNull();
    expect(readPayload("v1")).toBeNull();
    expect(readPayload(null)).toBeNull();
  });

  it("is none when the push carries nothing, or no JSON", () => {
    expect(payloadOfEvent(null)).toBeNull();
    expect(payloadOfEvent(undefined)).toBeNull();
    expect(payloadOfEvent({ json: () => { throw new SyntaxError("not JSON"); } })).toBeNull();
    expect(payloadOfEvent({ json: () => ({ v: 1, test: true }) })).toEqual({ v: 1, test: true });
  });
});

describe("what a push shows", () => {
  it("says what the page's own notification says, tagged with the entry's id", () => {
    const note = noteOf({ v: 1, id: ENTRY, kind: "needs-you", workspace: "dev", conversation: "c_5", title: "Plan", body: "Which colour?", workspaceName: "Dev" });
    const own = desktopText({ id: ENTRY, kind: "needs-you", workspace: "dev", conversation: "c_5", title: "Plan", body: "Which colour?", read: false, at: 0 }, true, "Dev");
    expect(note).toEqual({ title: own.title, body: own.body, tag: ENTRY, click: { type: PUSH_CLICK, id: ENTRY, href: "/w/dev?c=c_5" } });
  });

  it("without the text, only the workspace and the kind", () => {
    const note = noteOf({ v: 1, id: ENTRY, kind: "turn-finished", workspace: "dev", workspaceName: "Dev", conversation: "c_5" });
    expect(note.title).toBe("Dev: a turn finished");
    expect(note.body).toBeNull();
    // No name either: the slug.
    expect(noteOf({ v: 1, id: ENTRY, kind: "notice", workspace: "dev" }).title).toBe("dev: a plugin's notice");
    expect(noteOf({ v: 1, id: ENTRY, kind: "notice" }).title).toBe("Papote: a plugin's notice");
  });

  it("leads where the bell's entry leads: a plugin's link, a show: link, Activity", () => {
    const link = (l: string) => noteOf({ v: 1, id: ENTRY, kind: "notify", workspace: "dev", title: "Deploy", link: l }).click.href;
    expect(link("/w/dev/files?x=1")).toBe("/w/dev/files?x=1");
    expect(link("show:/settings/papote/notifications#dnd")).toBe("show:/settings/papote/notifications#dnd");
    // A link Papote does not open: the workspace's Activity, as the bell does.
    expect(link("https://elsewhere.example/")).toBe("/w/dev?rpane=activity");
    expect(link("javascript:alert(1)")).toBe("/w/dev?rpane=activity");
    expect(link("//elsewhere.example/x")).toBe("/w/dev?rpane=activity");
    expect(noteOf({ v: 1, id: ENTRY, kind: "notice" }).click.href).toBe("/");
    expect(noteOf({ v: 1, id: ENTRY, kind: "notice", conversation: "c_9" }).click.href).toBe("/?c=c_9");
  });

  it("a test leads to Settings › Notifications and names no entry", () => {
    expect(noteOf({ v: 1, test: true })).toEqual({
      title: "Papote: test notification", body: "Notifications reach this device.", tag: TEST_TAG,
      click: { type: PUSH_CLICK, id: null, href: "/settings/papote/notifications" },
    });
  });

  it("is a plain Papote one for what does not read, or names no entry", () => {
    expect(noteOf(null)).toEqual(genericNote());
    expect(noteOf({ v: 1, kind: "notify" })).toEqual(genericNote());
    expect(genericNote()).toMatchObject({ title: "Papote", tag: GENERIC_TAG, click: { id: null, href: "/" } });
  });
});

describe("the click message", () => {
  it("lets only a place in Papote through", () => {
    for (const ok of ["/", "/w/dev?c=c_1", "show:/settings/papote/notifications#x"]) expect(safeHref(ok), ok).toBe(ok);
    for (const bad of ["//evil.example", "/\\evil.example", "https://evil.example/", "javascript:alert(1)", "/w/%2e%2e/x", "/w/a\tb", "", "w/dev", 3, null]) {
      expect(safeHref(bad), String(bad)).toBeNull();
    }
    expect(pushClick("bogus", "//evil.example")).toEqual({ type: PUSH_CLICK, id: null, href: "/" });
  });

  it("reads only its own shape", () => {
    expect(pushClickOf({ type: PUSH_CLICK, id: ENTRY, href: "/w/dev" })).toEqual({ type: PUSH_CLICK, id: ENTRY, href: "/w/dev" });
    expect(pushClickOf({ type: PUSH_CLICK, id: null, href: "/" })).toEqual({ type: PUSH_CLICK, id: null, href: "/" });
    expect(pushClickOf({ type: "other", id: null, href: "/" })).toBeNull();
    expect(pushClickOf({ type: PUSH_CLICK, id: "n_<script>", href: "/" })).toBeNull();
    expect(pushClickOf({ type: PUSH_CLICK, id: null, href: "javascript:x" })).toBeNull();
    expect(pushClickOf([PUSH_CLICK])).toBeNull();
    expect(pushClickOf(null)).toBeNull();
  });
});
