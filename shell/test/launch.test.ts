import { describe, expect, it } from "vitest";
import { Connection } from "../src/api/connection";
import { launchFailureText } from "../src/api/launch";
import { settle } from "./fakes";

describe("launchFailureText", () => {
  it("shows the app's own words: a rejected string, as Tauri's Err(String) gives", () => {
    expect(launchFailureText("Only Papote's main window may ask for the backend."))
      .toBe("Only Papote's main window may ask for the backend.");
    expect(launchFailureText("papote-server exited with code 3")).toBe("papote-server exited with code 3.");
  });

  it("takes an Error's message, keeps markup as plain text, and flattens line breaks", () => {
    expect(launchFailureText(new Error("could not start\n  <b>papote-server</b>")))
      .toBe("could not start <b>papote-server</b>.");
  });

  it("falls back to a generic sentence for nothing readable", () => {
    const generic = "The backend's address could not be read.";
    expect(launchFailureText(undefined)).toBe(generic);
    expect(launchFailureText({ code: 3 })).toBe(generic);
    expect(launchFailureText("   ")).toBe(generic);
  });

  it("cuts a very long text", () => {
    const text = launchFailureText("x".repeat(1000));
    expect(text.length).toBeLessThanOrEqual(300);
    expect(text.endsWith("…")).toBe(true);
  });
});

describe("Connection on a launch failure", () => {
  it("retries and shows why in its status", async () => {
    const timers: (() => void)[] = [];
    const connection = new Connection({
      // Tauri rejects an invoke with the command's Err(String) itself, not an Error.
      // eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors
      getLaunch: () => Promise.reject("The backend is restarting; try again in a moment."),
      openSocket: () => { throw new Error("must not open"); },
      setTimer: (fn) => timers.push(fn),
      clearTimer: () => undefined,
    });
    connection.start();
    await settle();
    expect(connection.status()).toEqual({
      kind: "reconnecting",
      attempt: 1,
      reason: "The backend is restarting; try again in a moment.",
    });
    expect(timers).toHaveLength(1);
    connection.stop();
  });
});
