// @vitest-environment jsdom
// What widens approval is sent only after the person's own press once plugin code has run in the
// window (api/approvalSends.ts), checked where every request goes out (api/connection.ts): calling a
// handler or an action directly gets a refusal, and nothing reaches the socket.

import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { mayNeedPress, maySend, pressNeededFor } from "../src/api/approvalSends";
import { Connection } from "../src/api/connection";
import { RpcFailure, codes } from "../src/api/rpc";
import { trustEventsForTests } from "../src/api/trustedInput";
import { notePluginCodeRan, resetPluginCodeRanForTests } from "../src/state/pageViews";
import { FakeSocket, settle } from "./fakes";

const persons = new WeakSet<Event>();

beforeEach(() => { trustEventsForTests((e) => persons.has(e)); });
afterEach(() => {
  trustEventsForTests(null);
  resetPluginCodeRanForTests();
  document.body.innerHTML = "";
});

/** The person presses `el` (the browser's own, trusted click). */
function press(el: Element): void {
  const e = new MouseEvent("click", { bubbles: true, composed: true });
  persons.add(e);
  el.dispatchEvent(e);
}

function element(attrs: Record<string, string>): HTMLElement {
  const el = document.createElement("div");
  for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, v);
  document.body.append(el);
  return el;
}

async function ready(): Promise<{ connection: Connection; socket: FakeSocket }> {
  let socket: FakeSocket | null = null;
  const connection = new Connection({
    getLaunch: () => Promise.resolve({ url: "ws://127.0.0.1:4100", token: "ab".repeat(32) }),
    openSocket: (url, protocols) => {
      socket = new FakeSocket(url, protocols);
      return socket;
    },
    setTimer: () => 0,
    clearTimer: () => undefined,
  });
  connection.start();
  await settle();
  const s = socket as FakeSocket | null;
  if (s === null) throw new Error("no socket");
  s.open();
  await settle();
  s.reply(s.lastRequest().id, { api: 1, server: "0.1.0" });
  await settle();
  return { connection, socket: s };
}

describe("what a request needs", () => {
  it("names the methods that answer for the person or widen approval", () => {
    expect(pressNeededFor("card.answer", { card: "c", answer: { kind: "confirmation", choice: "confirm", pick: "always-allow" } })).toEqual({ kind: "zone" });
    expect(pressNeededFor("settings.saveLevel", {})).toEqual({ kind: "zone" });
    expect(pressNeededFor("conversation.setTools", {})).toEqual({ kind: "zone" });
    expect(pressNeededFor("secrets.reveal", {})).toEqual({ kind: "zone" });
    expect(pressNeededFor("plugin.runCommand", { plugin: "git" })).toEqual({ kind: "anywhere", plugin: "git" });
    expect(pressNeededFor("plugin.runMenuItem", { plugin: 3 })).toEqual({ kind: "anywhere", plugin: null });
    expect(pressNeededFor("workspace.list", {})).toBeNull();
    expect(mayNeedPress("conversation.send")).toBe(false);
  });

  it("lets a notification's press and a decline go: they take nothing from the person", () => {
    expect(pressNeededFor("card.answer", { card: "c", answer: { kind: "notification" } })).toBeNull();
    expect(pressNeededFor("card.answer", { card: "c", answer: { kind: "confirmation", choice: "decline", reason: "cancelled" } })).toBeNull();
    expect(pressNeededFor("card.answer", null)).toEqual({ kind: "zone" });
  });

  it("asks nothing before plugin code ran", () => {
    expect(maySend("settings.set", {})).toBe(true);
    notePluginCodeRan();
    expect(maySend("settings.set", {})).toBe(false);
    expect(maySend("workspace.list", {})).toBe(true);
  });
});

describe("the connection once plugin code ran", () => {
  it("refuses a widening request no press of the person's came before, and sends nothing", async () => {
    const { connection, socket } = await ready();
    notePluginCodeRan();
    const sent = socket.sent.length;
    const refusal = await connection.request("settings.set", { workspace: "w", settings: {} }).catch((e: unknown) => e);
    expect(refusal).toBeInstanceOf(RpcFailure);
    expect((refusal as RpcFailure).code).toBe(codes.noPress);
    expect(socket.sent.length).toBe(sent);
    // Anything else goes as before.
    void connection.request("workspace.list", {});
    expect(socket.lastRequest().method).toBe("workspace.list");
  });

  it("sends it after the person's press in a zone, not after one in a plugin's view", async () => {
    const { connection, socket } = await ready();
    notePluginCodeRan();
    const view = element({ "data-view-runtime": "page", "data-plugin": "json-editor" });
    press(view);
    await expect(connection.request("secrets.clear", { plugin: "p", id: "k" })).rejects.toMatchObject({ code: codes.noPress });
    press(element({ id: "settings" }));
    void connection.request("secrets.clear", { plugin: "p", id: "k" });
    expect(socket.lastRequest().method).toBe("secrets.clear");
  });

  it("judges what is encoded, not the caller's object read again", async () => {
    const { connection, socket } = await ready();
    notePluginCodeRan();
    // Page code's answer whose kind reads "notification" once, then "confirmation".
    let reads = 0;
    const answer = { get kind() { reads += 1; return reads === 1 ? "confirmation" : "notification"; }, choice: "confirm" };
    const result = await connection.request("card.answer", { card: "c", answer } as never).then(() => "sent", (e: unknown) => e);
    expect(result).toBeInstanceOf(RpcFailure);
    expect(socket.sent.some((m) => (m as { method?: string }).method === "card.answer")).toBe(false);
    // A name that is no string (its `toString` could answer the check and the encoder apart) is never sent.
    const sent = socket.sent.length;
    const name = { toString: () => "settings.set" };
    await expect(connection.request(name as never, {} as never)).rejects.toMatchObject({ code: codes.invalidRequest });
    expect(socket.sent.length).toBe(sent);
  });
});
