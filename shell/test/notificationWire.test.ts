// The bell's server notifications: `notification`, `notifications.read`, `notifications.dismissed` and `notifications.settled`, parsed defensively
// and routed to their own handlers.

import { describe, expect, it, vi } from "vitest";
import { Connection } from "../src/api/connection";
import { parseIncoming } from "../src/api/incomingWire";
import { FakeSocket, settle } from "./fakes";

const frame = (method: string, params: unknown) => JSON.stringify({ jsonrpc: "2.0", method, params });

const ENTRY = {
  id: "n_01JD",
  workspace: "dev",
  conversation: "c_01",
  card: "k_01",
  kind: "notify",
  title: "dev is still on the old build",
  body: "Restart the dev run.",
  action: { label: "Restart the run", command: "runner.restart" },
  at: 1_763_640_000_000,
  read: false,
};

const UPDATED = { plugin: "files", name: "Files", from: "1.2.0", to: "1.2.1", source: "papote", change: "patch", security: false };

describe("parseIncoming: plugin-updated", () => {
  const entry = { id: "n_02", kind: "plugin-updated", title: "Files updated to 1.2.1 (patch)", at: 1_763_640_000_000, read: false, pluginUpdated: UPDATED };

  it("reads the kind and the update Undo needs", () => {
    expect(parseIncoming(frame("notification", entry))).toEqual({ kind: "notification", notification: entry });
  });

  it("leaves out an update that does not read, keeping the entry", () => {
    for (const bad of [{ ...UPDATED, plugin: "" }, { ...UPDATED, change: "huge" }, { ...UPDATED, to: 2 }, "x"]) {
      const parsed = parseIncoming(frame("notification", { ...entry, pluginUpdated: bad }));
      expect(parsed).toMatchObject({ kind: "notification" });
      expect(parsed?.kind === "notification" && parsed.notification.pluginUpdated).toBeFalsy();
    }
  });
});

describe("parseIncoming: notification", () => {
  it("reads a whole entry", () => {
    expect(parseIncoming(frame("notification", ENTRY))).toEqual({ kind: "notification", notification: ENTRY });
  });

  it("drops an entry without its id, kind, title, time or read flag", () => {
    for (const drop of ["id", "kind", "title", "at", "read"]) {
      const bad = Object.fromEntries(Object.entries(ENTRY).filter(([k]) => k !== drop));
      expect(parseIncoming(frame("notification", bad))).toBeNull();
    }
    expect(parseIncoming(frame("notification", { ...ENTRY, kind: "toast" }))).toBeNull();
    expect(parseIncoming(frame("notification", { ...ENTRY, at: "now" }))).toBeNull();
    expect(parseIncoming(frame("notification", null))).toBeNull();
  });

  it("leaves out optional fields that do not read, and an action with both or neither target", () => {
    const n = parseIncoming(
      frame("notification", { ...ENTRY, workspace: 3, body: "", action: { label: "x", link: "/a", command: "a.b" }, refused: { plugin: "git" } }),
    );
    expect(n).toEqual({
      kind: "notification",
      notification: { id: ENTRY.id, conversation: "c_01", card: "k_01", kind: "notify", title: ENTRY.title, at: ENTRY.at, read: false },
    });
  });

  it("reads a notice's refusal", () => {
    const notice = { id: "n_2", workspace: "dev", kind: "notice", title: "git was refused", at: 1, read: true, refused: { plugin: "git", resource: "program", target: "git" } };
    expect(parseIncoming(frame("notification", notice))).toEqual({ kind: "notification", notification: notice });
  });
});

describe("parseIncoming: a settled needs-you", () => {
  const NEED = { id: "n_02", workspace: "dev", conversation: "c_01", card: "k_02", kind: "needs-you", title: "Saturday list", body: "replace the oat milk?", at: 1, read: false };
  const settledOfFrame = (settled: unknown) => {
    const n = parseIncoming(frame("notification", { ...NEED, settled }));
    return n?.kind === "notification" ? n.notification.settled : null;
  };

  it("reads how its card settled, with or without the person's words", () => {
    const settled = { status: "answered", at: 5, summary: "Yes, soy milk" };
    expect(settledOfFrame(settled)).toEqual(settled);
    expect(settledOfFrame({ status: "expired", at: 5, summary: 3 })).toEqual({ status: "expired", at: 5 });
  });

  it("leaves out a settled that does not read: pending, unknown, without its time", () => {
    for (const settled of [{ status: "pending", at: 5 }, { status: "done", at: 5 }, { status: "declined" }, "answered"]) {
      expect(settledOfFrame(settled)).toBeUndefined();
    }
  });
});

describe("parseIncoming: notifications.read", () => {
  it("reads its ids and counts, dropping ids that are not text", () => {
    expect(parseIncoming(frame("notifications.read", { ids: ["n_1", 4, "n_2"], unread: 3, needsYou: 1 }))).toEqual({
      kind: "notifications-read",
      read: { ids: ["n_1", "n_2"], unread: 3, needsYou: 1 },
    });
    expect(parseIncoming(frame("notifications.read", { ids: "n_1", unread: 3, needsYou: 0 }))).toBeNull();
    expect(parseIncoming(frame("notifications.read", { ids: ["n_1"], unread: 3 }))).toBeNull();
    expect(parseIncoming(frame("notifications.read", { ids: [], unread: -2, needsYou: -1 }))).toEqual({
      kind: "notifications-read",
      read: { ids: [], unread: 0, needsYou: 0 },
    });
  });
});

describe("parseIncoming: notifications.dismissed", () => {
  it("reads the ids removed and the counts after, as notifications.read", () => {
    expect(parseIncoming(frame("notifications.dismissed", { ids: ["n_1", null, "n_2"], unread: 2, needsYou: 1 }))).toEqual({
      kind: "notifications-dismissed",
      dismissed: { ids: ["n_1", "n_2"], unread: 2, needsYou: 1 },
    });
    expect(parseIncoming(frame("notifications.dismissed", { ids: ["n_1"], needsYou: 0 }))).toBeNull();
  });
});

describe("parseIncoming: notifications.settled", () => {
  const SETTLED = { ids: ["n_1", 7, "n_2"], settled: { status: "declined", at: 9, summary: "not now" }, needsYou: 2 };

  it("reads its text ids, what they carry and the count", () => {
    expect(parseIncoming(frame("notifications.settled", SETTLED))).toEqual({
      kind: "notifications-settled",
      settled: { ids: ["n_1", "n_2"], settled: { status: "declined", at: 9, summary: "not now" }, needsYou: 2 },
    });
  });

  it("drops one without a text id, a settled that reads, or its count", () => {
    expect(parseIncoming(frame("notifications.settled", { ...SETTLED, ids: [3] }))).toBeNull();
    expect(parseIncoming(frame("notifications.settled", { ...SETTLED, settled: { status: "pending", at: 9 } }))).toBeNull();
    expect(parseIncoming(frame("notifications.settled", { ...SETTLED, needsYou: "2" }))).toBeNull();
  });
});

describe("Connection: onNotification, onNotificationsRead, onNotificationsDismissed and onNotificationsSettled", () => {
  it("routes each to its own handlers only", async () => {
    const sockets: FakeSocket[] = [];
    const connection = new Connection({
      getLaunch: () => Promise.resolve({ url: "ws://127.0.0.1:4100", token: "ab".repeat(32) }),
      openSocket: (url, protocols) => {
        const s = new FakeSocket(url, protocols);
        sockets.push(s);
        return s;
      },
      setTimer: () => undefined,
      clearTimer: () => undefined,
    });
    const onNotification = vi.fn();
    const onRead = vi.fn();
    const onDismissed = vi.fn();
    const onSettled = vi.fn();
    const onNotice = vi.fn();
    connection.onNotification(onNotification);
    connection.onNotificationsRead(onRead);
    connection.onNotificationsDismissed(onDismissed);
    connection.onNotificationsSettled(onSettled);
    connection.onNotice(onNotice);
    connection.start();
    await settle();
    const socket = sockets[0];
    if (!socket) throw new Error("no socket");
    socket.open();
    await settle();
    socket.reply(socket.lastRequest().id, { api: 1, server: "0.1.0" });
    await settle();
    socket.notify(ENTRY, "notification");
    socket.notify({ ids: ["n_01JD"], unread: 0, needsYou: 0 }, "notifications.read");
    socket.notify({ ids: ["n_01JE"], unread: 0, needsYou: 0 }, "notifications.dismissed");
    const settled = { ids: ["n_01JD"], settled: { status: "answered", at: 2 }, needsYou: 0 };
    socket.notify(settled, "notifications.settled");
    expect(onNotification.mock.calls).toEqual([[ENTRY]]);
    expect(onRead.mock.calls).toEqual([[{ ids: ["n_01JD"], unread: 0, needsYou: 0 }]]);
    expect(onDismissed.mock.calls).toEqual([[{ ids: ["n_01JE"], unread: 0, needsYou: 0 }]]);
    expect(onSettled.mock.calls).toEqual([[settled]]);
    expect(onNotice).not.toHaveBeenCalled();
  });
});
